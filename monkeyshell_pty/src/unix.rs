use std::ffi::{CString, OsString};
use std::fs::File;
use std::io::{self, Read, Write};
use std::os::unix::net::UnixStream;
use std::os::fd::{AsFd, AsRawFd};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::process::ExitStatusExt;
use std::path::{Path, PathBuf};
use std::process::ExitStatus;

use nix::fcntl::{FcntlArg, FdFlag, OFlag, fcntl};
use nix::pty::{ForkptyResult, Winsize, forkpty};
use nix::sys::signal::{SigHandler, Signal, kill, signal};
use nix::unistd::{Pid, chdir, tcgetpgrp};

use crate::child_env::child_env_map;
use crate::hostproto::{ClientFrame, FrameBuffer, HostFrame, PROTOCOL_VERSION};
use crate::{SpawnSpec, find_executable, resolve_shell, shell_spec};

pub type WatchFd = std::os::fd::RawFd;

const REMOTE_BACKLOG_LIMIT: usize = 1024 * 1024;
const REMOTE_INPUT_CHUNK: usize = 64 * 1024;

struct Remote {
    frames: FrameBuffer,
    output: Vec<u8>,
    output_pos: usize,
    backlog: Vec<u8>,
    fg_pgid: Option<i32>,
    raw_status: Option<i32>,
    closed: bool,
    detached: bool,
}

pub struct Pty {
    master: File,
    child_pid: Pid,
    exited: bool,
    remote: Option<Remote>,
}

impl Remote {
    fn absorb(&mut self) -> io::Result<()> {
        loop {
            match self.frames.next_host() {
                Ok(Some(HostFrame::Output(bytes))) => {
                    if self.output_pos == self.output.len() {
                        self.output.clear();
                        self.output_pos = 0;
                    }
                    self.output.extend_from_slice(&bytes);
                }
                Ok(Some(HostFrame::Status { fg_pgid })) => self.fg_pgid = fg_pgid,
                Ok(Some(HostFrame::Exited { raw_status })) => self.raw_status = Some(raw_status),
                Ok(Some(HostFrame::Hello { .. })) => {}
                Ok(None) => return Ok(()),
                Err(_) => {
                    self.closed = true;
                    return Err(io::Error::from(io::ErrorKind::InvalidData));
                }
            }
        }
    }

    fn flush(&mut self, socket: &mut File) {
        while !self.backlog.is_empty() {
            match socket.write(&self.backlog) {
                Ok(0) => break,
                Ok(n) => {
                    self.backlog.drain(..n);
                }
                Err(err) if err.kind() == io::ErrorKind::WouldBlock => break,
                Err(err) if err.kind() == io::ErrorKind::Interrupted => {}
                Err(_) => {
                    self.closed = true;
                    self.backlog.clear();
                    break;
                }
            }
        }
    }
}

impl Drop for Pty {
    fn drop(&mut self) {
        if let Some(remote) = self.remote.as_mut() {
            if !remote.detached && !remote.closed && remote.raw_status.is_none() {
                remote.backlog.extend_from_slice(&ClientFrame::Kill.encode());
                remote.flush(&mut self.master);
            }
            return;
        }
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

        let (exec_status_read, exec_status_write) = cloexec_pipe()?;

        match unsafe { forkpty(&winsize, None) }.map_err(io::Error::from)? {
            ForkptyResult::Child => {
                unsafe {
                    let _ = signal(Signal::SIGPIPE, SigHandler::SigDfl);
                }
                if let Some(dir) = cwd_cstring.as_deref() {
                    let _ = chdir(dir);
                }
                let errno = exec_program(&program, &args, &child_envp);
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
                    remote: None,
                })
            }
        }
    }

    pub fn attach(path: &Path, rows: u16, cols: u16) -> io::Result<Pty> {
        let stream = UnixStream::connect(path)?;
        if !monkeyshell_platform::ipc::peer_is_same_user(&stream, monkeyshell_platform::ipc::current_uid()) {
            return Err(io::Error::new(io::ErrorKind::PermissionDenied, "the session host belongs to another user"));
        }
        let timeout = Some(std::time::Duration::from_secs(3));
        stream.set_read_timeout(timeout)?;
        stream.set_write_timeout(timeout)?;
        let mut stream = stream;
        stream.write_all(&ClientFrame::Hello { version: PROTOCOL_VERSION, rows, cols }.encode())?;
        let mut frames = FrameBuffer::default();
        let mut scratch = [0u8; 4096];
        let (pid, version) = loop {
            match frames.next_host() {
                Ok(Some(HostFrame::Hello { version, pid, .. })) => break (pid, version),
                Ok(Some(_)) => continue,
                Ok(None) => {}
                Err(_) => return Err(io::Error::new(io::ErrorKind::InvalidData, "the session host sent an invalid frame")),
            }
            match stream.read(&mut scratch) {
                Ok(0) => return Err(io::Error::new(io::ErrorKind::UnexpectedEof, "the session host closed the connection")),
                Ok(n) => frames.push(&scratch[..n]),
                Err(err) if err.kind() == io::ErrorKind::Interrupted => {}
                Err(err) => return Err(err),
            }
        };
        if version != PROTOCOL_VERSION {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "the session host speaks another protocol version"));
        }
        stream.set_read_timeout(None)?;
        stream.set_write_timeout(None)?;
        stream.set_nonblocking(true)?;
        let mut remote = Remote {
            frames,
            output: Vec::new(),
            output_pos: 0,
            backlog: Vec::new(),
            fg_pgid: None,
            raw_status: None,
            closed: false,
            detached: false,
        };
        remote.absorb()?;
        Ok(Pty {
            master: File::from(std::os::fd::OwnedFd::from(stream)),
            child_pid: Pid::from_raw(pid as i32),
            exited: false,
            remote: Some(remote),
        })
    }

    pub fn detach(&mut self) {
        if let Some(remote) = self.remote.as_mut() {
            remote.detached = true;
        }
    }

    pub fn is_remote(&self) -> bool {
        self.remote.is_some()
    }

    pub fn raw_fd(&self) -> WatchFd {
        self.master.as_raw_fd()
    }

    pub fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let Some(remote) = self.remote.as_mut() else {
            return self.master.read(buf);
        };
        remote.flush(&mut self.master);
        loop {
            if remote.output_pos < remote.output.len() {
                let available = &remote.output[remote.output_pos..];
                let n = available.len().min(buf.len());
                buf[..n].copy_from_slice(&available[..n]);
                remote.output_pos += n;
                return Ok(n);
            }
            if remote.closed || remote.raw_status.is_some() {
                return Err(io::Error::from_raw_os_error(libc::EIO));
            }
            let mut scratch = [0u8; 65536];
            match self.master.read(&mut scratch) {
                Ok(0) => {
                    remote.closed = true;
                }
                Ok(n) => {
                    remote.frames.push(&scratch[..n]);
                    remote.absorb()?;
                }
                Err(err) if err.kind() == io::ErrorKind::WouldBlock => {
                    return Err(err);
                }
                Err(err) if err.kind() == io::ErrorKind::Interrupted => {}
                Err(err) => {
                    remote.closed = true;
                    return Err(err);
                }
            }
        }
    }

    /// Writes as much of `bytes` as the kernel will currently accept without
    /// blocking (the master fd is `O_NONBLOCK`). Returns the number of bytes
    /// actually written, which can be less than `bytes.len()` — or `0` — if
    /// the pty's buffer is full (the child isn't reading fast enough, e.g. a
    /// shell line-editor processing a very large paste); that is reported as
    /// `Ok(0)`, not an error, since it isn't one. Callers that need every
    /// byte delivered must retry with the remainder on a later call.
    pub fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        if let Some(remote) = self.remote.as_mut() {
            if remote.closed {
                return Err(io::Error::from(io::ErrorKind::BrokenPipe));
            }
            remote.flush(&mut self.master);
            if remote.backlog.len() >= REMOTE_BACKLOG_LIMIT {
                return Ok(0);
            }
            let accepted = bytes.len().min(REMOTE_INPUT_CHUNK);
            remote.backlog.extend_from_slice(&ClientFrame::Input(bytes[..accepted].to_vec()).encode());
            remote.flush(&mut self.master);
            return Ok(accepted);
        }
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
        if let Some(remote) = self.remote.as_ref() {
            return remote.fg_pgid;
        }
        tcgetpgrp(&self.master).ok().map(|group| group.as_raw())
    }

    pub fn resize(&mut self, rows: u16, cols: u16) {
        if let Some(remote) = self.remote.as_mut() {
            remote.backlog.extend_from_slice(&ClientFrame::Resize { rows, cols }.encode());
            remote.flush(&mut self.master);
            return;
        }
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
        if let Some(remote) = self.remote.as_mut() {
            let raw = match (remote.raw_status, remote.closed) {
                (Some(raw), _) => raw,
                (None, true) => libc::SIGHUP,
                (None, false) => return None,
            };
            self.exited = true;
            return Some(ExitStatus::from_raw(raw));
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

#[cfg(target_os = "linux")]
fn cloexec_pipe() -> io::Result<(std::os::fd::OwnedFd, std::os::fd::OwnedFd)> {
    nix::unistd::pipe2(OFlag::O_CLOEXEC).map_err(io::Error::from)
}

#[cfg(not(target_os = "linux"))]
fn cloexec_pipe() -> io::Result<(std::os::fd::OwnedFd, std::os::fd::OwnedFd)> {
    let (read, write) = nix::unistd::pipe().map_err(io::Error::from)?;
    set_cloexec(&read)?;
    set_cloexec(&write)?;
    Ok((read, write))
}

#[cfg(target_os = "linux")]
fn exec_program(program: &CString, args: &[CString], envp: &[CString]) -> i32 {
    nix::unistd::execvpe(program, args, envp).err().map_or(libc::ENOEXEC, |e| e as i32)
}

#[cfg(not(target_os = "linux"))]
fn exec_program(program: &CString, args: &[CString], envp: &[CString]) -> i32 {
    nix::unistd::execve(program, args, envp).err().map_or(libc::ENOEXEC, |e| e as i32)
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

fn build_child_envp(extra: &[(OsString, OsString)]) -> Vec<CString> {
    child_env_map(std::env::vars_os(), extra, false)
        .into_iter()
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
    use crate::child_env::env_keys_to_scrub_from;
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
}
