use std::collections::BTreeMap;
use std::ffi::{CString, OsString};
use std::fs::File;
use std::io::{self, Read, Write};
use std::os::fd::{AsFd, AsRawFd};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::process::ExitStatusExt;
use std::path::{Path, PathBuf};
use std::process::ExitStatus;

use nix::fcntl::{FcntlArg, FdFlag, OFlag, fcntl};
use nix::pty::{ForkptyResult, Winsize, forkpty};
use nix::sys::signal::{SigHandler, Signal, kill, signal};
use nix::unistd::{Pid, chdir, execvpe, pipe2, tcgetpgrp};

mod watch;
pub use watch::PtyWatch;

pub struct Pty {
    master: File,
    child_pid: Pid,
    exited: bool,
}

impl Drop for Pty {
    fn drop(&mut self) {
        if self.exited {
            return;
        }
        let pid = self.child_pid;
        let _ = kill(pid, Signal::SIGHUP);
        let mut status: libc::c_int = 0;
        let reaped = unsafe { libc::waitpid(pid.as_raw(), &mut status, libc::WNOHANG) };
        if reaped == 0 {
            std::thread::spawn(move || {
                let mut status: libc::c_int = 0;
                unsafe {
                    libc::waitpid(pid.as_raw(), &mut status, 0);
                }
            });
        }
    }
}

pub const FALLBACK_SHELL: &str = "/bin/sh";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpawnSpec {
    pub program: OsString,
    pub argv: Vec<OsString>,
    pub cwd: Option<PathBuf>,
    pub env: Vec<(OsString, OsString)>,
}

impl SpawnSpec {
    pub fn new(program: impl Into<OsString>, argv: Vec<OsString>) -> SpawnSpec {
        SpawnSpec { program: program.into(), argv, cwd: None, env: Vec::new() }
    }

    pub fn with_cwd(mut self, cwd: Option<PathBuf>) -> SpawnSpec {
        self.cwd = cwd;
        self
    }

    pub fn with_env(mut self, env: Vec<(OsString, OsString)>) -> SpawnSpec {
        self.env = env;
        self
    }
}

pub fn resolve_shell(configured: &str, env_shell: Option<&str>) -> String {
    [Some(configured), env_shell]
        .into_iter()
        .flatten()
        .map(str::trim)
        .find(|candidate| !candidate.is_empty() && !candidate.contains('\0'))
        .unwrap_or(FALLBACK_SHELL)
        .to_string()
}

pub fn shell_spec(shell: &str, login: bool, command: &str) -> SpawnSpec {
    let base = Path::new(shell)
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| shell.to_string());
    let argv0 = if login { format!("-{base}") } else { shell.to_string() };
    let mut argv = vec![OsString::from(argv0)];
    if !command.trim().is_empty() {
        argv.push(OsString::from("-c"));
        argv.push(OsString::from(command));
    }
    SpawnSpec::new(shell, argv)
}

pub fn expand_working_directory(configured: &str, home: Option<&Path>) -> Option<PathBuf> {
    let trimmed = configured.trim();
    if trimmed.is_empty() {
        return None;
    }
    if trimmed == "~" {
        return home.map(Path::to_path_buf);
    }
    if let Some(rest) = trimmed.strip_prefix("~/") {
        return home.map(|home| home.join(rest));
    }
    Some(PathBuf::from(trimmed))
}

pub fn find_executable(program: &OsString, path_var: Option<&OsString>) -> Option<PathBuf> {
    let is_runnable = |path: &Path| {
        use std::os::unix::fs::PermissionsExt;
        path.metadata().is_ok_and(|meta| meta.is_file() && meta.permissions().mode() & 0o111 != 0)
    };
    if program.as_bytes().contains(&b'/') {
        let path = PathBuf::from(program);
        return is_runnable(&path).then_some(path);
    }
    if program.is_empty() {
        return None;
    }
    std::env::split_paths(path_var?)
        .map(|dir| dir.join(program))
        .find(|candidate| is_runnable(candidate))
}

impl Pty {
    pub fn spawn(rows: u16, cols: u16) -> io::Result<Pty> {
        Pty::spawn_in_dir(rows, cols, None)
    }

    pub fn spawn_in_dir(rows: u16, cols: u16, cwd: Option<&Path>) -> io::Result<Pty> {
        let shell = resolve_shell("", std::env::var("SHELL").ok().as_deref());
        let spec = shell_spec(&shell, false, "").with_cwd(cwd.map(Path::to_path_buf));
        Pty::spawn_spec(rows, cols, &spec)
    }

    pub fn spawn_spec(rows: u16, cols: u16, spec: &SpawnSpec) -> io::Result<Pty> {
        let path_var = std::env::var_os("PATH");
        let resolved = find_executable(&spec.program, path_var.as_ref()).ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::NotFound,
                format!("{} was not found or is not executable", spec.program.to_string_lossy()),
            )
        })?;
        let program = CString::new(resolved.as_os_str().as_bytes().to_vec())
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidInput, e))?;
        let args = spec
            .argv
            .iter()
            .map(|arg| CString::new(arg.as_bytes().to_vec()))
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidInput, e))?;
        let winsize = Winsize {
            ws_row: rows,
            ws_col: cols,
            ws_xpixel: 0,
            ws_ypixel: 0,
        };
        let child_envp = build_child_envp(&spec.env);
        let cwd_cstring = resolve_spawn_cwd(spec.cwd.as_deref());

        let (exec_status_read, exec_status_write) = pipe2(OFlag::O_CLOEXEC).map_err(io::Error::from)?;

        match unsafe { forkpty(&winsize, None) }.map_err(io::Error::from)? {
            ForkptyResult::Child => {
                unsafe {
                    let _ = signal(Signal::SIGPIPE, SigHandler::SigDfl);
                }
                if let Some(dir) = cwd_cstring.as_deref() {
                    let _ = chdir(dir);
                }
                let errno = execvpe(&program, &args, &child_envp).err().map_or(libc::ENOEXEC, |e| e as i32);
                let code = errno.to_ne_bytes();
                unsafe {
                    libc::write(exec_status_write.as_raw_fd(), code.as_ptr().cast(), code.len());
                    libc::_exit(127);
                }
            }
            ForkptyResult::Parent { child, master } => {
                drop(exec_status_write);
                if let Some(errno) = read_exec_failure(exec_status_read) {
                    let mut status: libc::c_int = 0;
                    unsafe {
                        libc::waitpid(child.as_raw(), &mut status, 0);
                    }
                    return Err(io::Error::from_raw_os_error(errno));
                }
                set_nonblocking(&master)?;
                set_cloexec(&master)?;
                Ok(Pty {
                    master: File::from(master),
                    child_pid: child,
                    exited: false,
                })
            }
        }
    }

    pub fn raw_fd(&self) -> std::os::fd::RawFd {
        self.master.as_raw_fd()
    }

    pub fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.master.read(buf)
    }

    /// Writes as much of `bytes` as the kernel will currently accept without
    /// blocking (the master fd is `O_NONBLOCK`). Returns the number of bytes
    /// actually written, which can be less than `bytes.len()` — or `0` — if
    /// the pty's buffer is full (the child isn't reading fast enough, e.g. a
    /// shell line-editor processing a very large paste); that is reported as
    /// `Ok(0)`, not an error, since it isn't one. Callers that need every
    /// byte delivered must retry with the remainder on a later call.
    pub fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        match self.master.write(bytes) {
            Ok(n) => Ok(n),
            Err(err) if err.kind() == io::ErrorKind::WouldBlock => Ok(0),
            Err(err) => Err(err),
        }
    }

    /// True when something other than the shell itself owns the terminal's
    /// foreground process group (a running command, ssh session, editor...).
    /// Any failure to find out reports false so callers never block a close
    /// on a question the OS could not answer.
    pub fn has_foreground_job(&self) -> bool {
        self.foreground_pgid().is_some_and(|group| group != self.child_pid.as_raw())
    }

    pub fn foreground_pgid(&self) -> Option<i32> {
        tcgetpgrp(&self.master).ok().map(|group| group.as_raw())
    }

    pub fn resize(&mut self, rows: u16, cols: u16) {
        let winsize = libc::winsize {
            ws_row: rows,
            ws_col: cols,
            ws_xpixel: 0,
            ws_ypixel: 0,
        };
        unsafe {
            libc::ioctl(self.master.as_raw_fd(), libc::TIOCSWINSZ, &winsize);
        }
        let _ = kill(self.child_pid, Signal::SIGWINCH);
    }

    pub fn pid(&self) -> u32 {
        self.child_pid.as_raw() as u32
    }

    pub fn try_wait(&mut self) -> Option<ExitStatus> {
        if self.exited {
            return None;
        }
        let mut status: libc::c_int = 0;
        let result = unsafe { libc::waitpid(self.child_pid.as_raw(), &mut status, libc::WNOHANG) };
        if result == self.child_pid.as_raw() {
            self.exited = true;
            Some(ExitStatus::from_raw(status))
        } else {
            None
        }
    }
}

fn read_exec_failure(read_end: std::os::fd::OwnedFd) -> Option<i32> {
    let mut file = File::from(read_end);
    let mut bytes = [0u8; 4];
    let mut filled = 0;
    while filled < bytes.len() {
        match file.read(&mut bytes[filled..]) {
            Ok(0) => break,
            Ok(n) => filled += n,
            Err(err) if err.kind() == io::ErrorKind::Interrupted => {}
            Err(_) => break,
        }
    }
    (filled == bytes.len()).then(|| i32::from_ne_bytes(bytes))
}

fn resolve_spawn_cwd(cwd: Option<&Path>) -> Option<CString> {
    let requested = cwd?;
    let candidate = if requested.is_dir() {
        requested.to_path_buf()
    } else {
        let home = std::env::var_os("HOME").map(PathBuf::from)?;
        if !home.is_dir() {
            return None;
        }
        home
    };
    CString::new(candidate.as_os_str().as_bytes().to_vec()).ok()
}

const SCRUB_ENV_PREFIXES: [&str; 4] = ["TERMINATOR_", "KITTY_", "WEZTERM_", "ALACRITTY_"];
const SCRUB_ENV_EXACT: [&str; 5] = [
    "VTE_VERSION",
    "TERM_PROGRAM",
    "WINDOWID",
    "COLORFGBG",
    "MONKEYSHELL_UI_CONTROL",
];

fn should_scrub_env_key(key: &OsString) -> bool {
    let key = key.to_string_lossy();
    SCRUB_ENV_PREFIXES.iter().any(|prefix| key.starts_with(prefix))
        || SCRUB_ENV_EXACT.contains(&key.as_ref())
}

fn env_keys_to_scrub_from(vars: impl IntoIterator<Item = (OsString, OsString)>) -> Vec<OsString> {
    vars.into_iter()
        .map(|(key, _)| key)
        .filter(should_scrub_env_key)
        .collect()
}

fn build_child_envp(extra: &[(OsString, OsString)]) -> Vec<CString> {
    let scrub_keys = env_keys_to_scrub_from(std::env::vars_os());
    let mut env: BTreeMap<OsString, OsString> = std::env::vars_os()
        .filter(|(key, _)| !scrub_keys.contains(key))
        .collect();
    for (key, value) in extra {
        if !key.is_empty() && !key.as_bytes().contains(&b'=') {
            env.insert(key.clone(), value.clone());
        }
    }
    env.insert(OsString::from("TERM"), OsString::from("xterm-256color"));
    env.insert(OsString::from("COLORTERM"), OsString::from("truecolor"));
    env.insert(OsString::from("MONKEYSHELL"), OsString::from("1"));
    env.into_iter()
        .filter_map(|(key, value)| env_pair_to_cstring(&key, &value))
        .collect()
}

fn env_pair_to_cstring(key: &OsString, value: &OsString) -> Option<CString> {
    let mut bytes = key.as_bytes().to_vec();
    bytes.push(b'=');
    bytes.extend_from_slice(value.as_bytes());
    CString::new(bytes).ok()
}

fn set_nonblocking(fd: impl AsFd) -> io::Result<()> {
    let flags = fcntl(fd.as_fd(), FcntlArg::F_GETFL).map_err(io::Error::from)?;
    let mut oflags = OFlag::from_bits_truncate(flags);
    oflags.insert(OFlag::O_NONBLOCK);
    fcntl(fd.as_fd(), FcntlArg::F_SETFL(oflags)).map_err(io::Error::from)?;
    Ok(())
}

fn set_cloexec(fd: impl AsFd) -> io::Result<()> {
    let flags = fcntl(fd.as_fd(), FcntlArg::F_GETFD).map_err(io::Error::from)?;
    let mut fdflags = FdFlag::from_bits_truncate(flags);
    fdflags.insert(FdFlag::FD_CLOEXEC);
    fcntl(fd.as_fd(), FcntlArg::F_SETFD(fdflags)).map_err(io::Error::from)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::ffi::OsStringExt;

    #[test]
    fn env_keys_to_scrub_from_filters_by_prefix() {
        let vars = vec![
            (OsString::from("TERMINATOR_UUID"), OsString::from("1")),
            (OsString::from("KITTY_WINDOW_ID"), OsString::from("1")),
            (OsString::from("WEZTERM_PANE"), OsString::from("1")),
            (OsString::from("ALACRITTY_SOCKET"), OsString::from("1")),
            (OsString::from("TERM"), OsString::from("xterm")),
            (OsString::from("TERMINATOR_DBUS_NAME"), OsString::from("x")),
            (OsString::from("PATH"), OsString::from("/bin")),
        ];
        let keys = env_keys_to_scrub_from(vars);
        assert_eq!(
            keys,
            vec![
                OsString::from("TERMINATOR_UUID"),
                OsString::from("KITTY_WINDOW_ID"),
                OsString::from("WEZTERM_PANE"),
                OsString::from("ALACRITTY_SOCKET"),
                OsString::from("TERMINATOR_DBUS_NAME"),
            ]
        );
    }

    #[test]
    fn the_child_environment_marks_the_terminal_with_monkeyshell_1() {
        let envp = build_child_envp(&[(OsString::from("MONKEYSHELL"), OsString::from("0"))]);
        let marks: Vec<_> = envp.iter().filter(|pair| pair.as_bytes().starts_with(b"MONKEYSHELL=")).collect();
        assert_eq!(marks.len(), 1);
        assert_eq!(marks[0].as_bytes(), b"MONKEYSHELL=1");
    }

    #[test]
    fn env_keys_to_scrub_from_filters_exact_keys() {
        let vars = vec![
            (OsString::from("VTE_VERSION"), OsString::from("1")),
            (OsString::from("TERM_PROGRAM"), OsString::from("x")),
            (OsString::from("WINDOWID"), OsString::from("1")),
            (OsString::from("COLORFGBG"), OsString::from("1;0")),
            (OsString::from("MONKEYSHELL_UI_CONTROL"), OsString::from("1")),
            (OsString::from("PATH"), OsString::from("/bin")),
        ];
        let keys = env_keys_to_scrub_from(vars);
        assert_eq!(
            keys,
            vec![
                OsString::from("VTE_VERSION"),
                OsString::from("TERM_PROGRAM"),
                OsString::from("WINDOWID"),
                OsString::from("COLORFGBG"),
                OsString::from("MONKEYSHELL_UI_CONTROL"),
            ]
        );
    }

    #[test]
    fn env_keys_to_scrub_from_never_panics_on_non_utf8_keys() {
        let invalid_key = OsString::from_vec(vec![0xFF, 0xFE, b'_']);
        let vars = vec![
            (invalid_key.clone(), OsString::from("value")),
            (OsString::from("TERMINATOR_PROFILE"), OsString::from("1")),
        ];
        let keys = env_keys_to_scrub_from(vars);
        assert_eq!(keys, vec![OsString::from("TERMINATOR_PROFILE")]);
    }

    #[test]
    fn env_pair_to_cstring_builds_key_equals_value() {
        let result = env_pair_to_cstring(&OsString::from("TERM"), &OsString::from("xterm"));
        assert_eq!(result, CString::new("TERM=xterm").ok());
    }

    #[test]
    fn env_pair_to_cstring_drops_pairs_with_an_interior_nul_byte_instead_of_panicking() {
        let value_with_nul = OsString::from_vec(vec![b'a', 0x00, b'b']);
        let result = env_pair_to_cstring(&OsString::from("FOO"), &value_with_nul);
        assert_eq!(result, None);
    }

    #[test]
    fn spawned_pty_master_fd_has_cloexec_set() {
        let pty = Pty::spawn(24, 80).unwrap();
        let flags = fcntl(pty.master.as_fd(), FcntlArg::F_GETFD).unwrap();
        assert!(
            FdFlag::from_bits_truncate(flags).contains(FdFlag::FD_CLOEXEC),
            "a pane's pty master fd must not survive into another pane's exec'd shell"
        );
    }

    #[test]
    fn resolve_shell_prefers_the_configured_then_env_then_bin_sh() {
        assert_eq!(resolve_shell("/bin/zsh", Some("/bin/bash")), "/bin/zsh");
        assert_eq!(resolve_shell("  ", Some("/bin/bash")), "/bin/bash");
        assert_eq!(resolve_shell("", None), "/bin/sh");
        assert_eq!(resolve_shell("", Some("")), "/bin/sh");
    }

    #[test]
    fn shell_spec_builds_plain_login_and_command_argv() {
        let plain = shell_spec("/bin/zsh", false, "");
        assert_eq!(plain.argv, vec![OsString::from("/bin/zsh")]);
        let login = shell_spec("/usr/bin/bash", true, "");
        assert_eq!(login.program, OsString::from("/usr/bin/bash"));
        assert_eq!(login.argv, vec![OsString::from("-bash")]);
        let command = shell_spec("/bin/sh", false, "ls -la");
        assert_eq!(
            command.argv,
            vec![OsString::from("/bin/sh"), OsString::from("-c"), OsString::from("ls -la")]
        );
        let blank = shell_spec("/bin/sh", false, "   ");
        assert_eq!(blank.argv.len(), 1);
    }

    #[test]
    fn expand_working_directory_handles_empty_tilde_and_plain_paths() {
        let home = PathBuf::from("/home/u");
        assert_eq!(expand_working_directory("", Some(&home)), None);
        assert_eq!(expand_working_directory(" ~ ", Some(&home)), Some(home.clone()));
        assert_eq!(expand_working_directory("~/src", Some(&home)), Some(PathBuf::from("/home/u/src")));
        assert_eq!(expand_working_directory("~/src", None), None);
        assert_eq!(expand_working_directory("/tmp", None), Some(PathBuf::from("/tmp")));
    }

    #[test]
    fn find_executable_checks_paths_and_the_path_variable() {
        assert!(find_executable(&OsString::from("/bin/sh"), None).is_some());
        assert!(find_executable(&OsString::from("/nope/sh"), None).is_none());
        assert!(find_executable(&OsString::from("sh"), Some(&OsString::from("/nonexistent:/bin:/usr/bin"))).is_some());
        assert!(find_executable(&OsString::from("sh"), None).is_none());
        assert!(find_executable(&OsString::new(), Some(&OsString::from("/bin"))).is_none());
    }
}
