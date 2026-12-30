use std::ffi::OsString;
use std::path::{Path, PathBuf};

mod child_env;
pub mod hostproto;
#[cfg(any(windows, test))]
mod channel;

#[cfg(unix)]
mod unix;
#[cfg(unix)]
mod watch;
#[cfg(unix)]
pub use unix::{Pty, WatchFd};
#[cfg(unix)]
pub use watch::PtyWatch;

#[cfg(windows)]
mod job;
#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use windows::{Pty, PtyWatch, WatchFd};

#[cfg(not(any(unix, windows)))]
mod unsupported;
#[cfg(not(any(unix, windows)))]
pub use unsupported::{Pty, PtyWatch, WatchFd};

pub use monkeyshell_platform::shell::ShellCommandError;

pub use monkeyshell_platform::shell::FALLBACK_SHELL;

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
    if cfg!(windows) {
        return monkeyshell_platform::shell::windows_default_shell(configured, env_shell, &|name| {
            monkeyshell_platform::shell::find_on_path(name)
        });
    }
    [Some(configured), env_shell]
        .into_iter()
        .flatten()
        .map(str::trim)
        .find(|candidate| !candidate.is_empty() && !candidate.contains('\0'))
        .unwrap_or(FALLBACK_SHELL)
        .to_string()
}

pub fn shell_spec(shell: &str, login: bool, command: &str) -> SpawnSpec {
    try_shell_spec(shell, login, command)
        .unwrap_or_else(|_| SpawnSpec::new(shell, monkeyshell_platform::shell::interactive_argv(shell)))
}

pub fn try_shell_spec(shell: &str, login: bool, command: &str) -> Result<SpawnSpec, ShellCommandError> {
    if cfg!(windows) {
        windows_shell_spec(shell, command, &|| {
            ["pwsh.exe", "powershell.exe"]
                .iter()
                .find_map(|name| monkeyshell_platform::shell::find_on_path(name))
                .map(|path| path.to_string_lossy().into_owned())
        })
    } else {
        Ok(posix_shell_spec(shell, login, command))
    }
}

fn windows_shell_spec(
    shell: &str,
    command: &str,
    find_powershell: &dyn Fn() -> Option<String>,
) -> Result<SpawnSpec, ShellCommandError> {
    use monkeyshell_platform::shell::{ShellKind, interactive_argv, shell_kind, windows_shell_command};
    if command.trim().is_empty() {
        return Ok(SpawnSpec::new(shell, interactive_argv(shell)));
    }
    let fallback = (shell_kind(shell) == ShellKind::Cmd).then(find_powershell).flatten();
    let argv = windows_shell_command(shell, command, fallback.as_deref())?;
    Ok(SpawnSpec::new(argv[0].clone(), argv))
}

fn posix_shell_spec(shell: &str, login: bool, command: &str) -> SpawnSpec {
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
    if let Some(rest) = trimmed.strip_prefix("~/").or_else(|| trimmed.strip_prefix("~\\")) {
        return home.map(|home| home.join(rest));
    }
    Some(PathBuf::from(trimmed))
}

pub fn find_executable(program: &OsString, path_var: Option<&OsString>) -> Option<PathBuf> {
    if cfg!(windows) {
        let path_var = path_var.map(|value| value.to_string_lossy().into_owned());
        let pathext = std::env::var("PATHEXT").ok();
        return monkeyshell_platform::shell::resolve_with_pathext(
            &program.to_string_lossy(),
            path_var.as_deref(),
            pathext.as_deref(),
            &|path| monkeyshell_platform::fs_private::is_executable(path),
        );
    }
    let is_runnable = |path: &Path| monkeyshell_platform::fs_private::is_executable(path);
    if has_path_separator(program) {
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

fn has_path_separator(program: &OsString) -> bool {
    let text = program.to_string_lossy();
    text.contains('/') || (cfg!(windows) && text.contains('\\'))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(unix)]
    #[test]
    fn resolve_shell_prefers_the_configured_then_env_then_bin_sh() {
        assert_eq!(resolve_shell("/bin/zsh", Some("/bin/bash")), "/bin/zsh");
        assert_eq!(resolve_shell("  ", Some("/bin/bash")), "/bin/bash");
        assert_eq!(resolve_shell("", None), "/bin/sh");
        assert_eq!(resolve_shell("", Some("")), "/bin/sh");
    }

    #[test]
    fn shell_spec_builds_plain_login_and_command_argv() {
        let plain = posix_shell_spec("/bin/zsh", false, "");
        assert_eq!(plain.argv, vec![OsString::from("/bin/zsh")]);
        let login = posix_shell_spec("/usr/bin/bash", true, "");
        assert_eq!(login.program, OsString::from("/usr/bin/bash"));
        assert_eq!(login.argv, vec![OsString::from("-bash")]);
        let command = posix_shell_spec("/bin/sh", false, "ls -la");
        assert_eq!(
            command.argv,
            vec![OsString::from("/bin/sh"), OsString::from("-c"), OsString::from("ls -la")]
        );
        let blank = posix_shell_spec("/bin/sh", false, "   ");
        assert_eq!(blank.argv.len(), 1);
    }

    #[test]
    fn the_public_shell_spec_follows_the_platform_form() {
        let spec = shell_spec("/bin/sh", false, "");
        assert_eq!(spec.program, OsString::from("/bin/sh"));
        assert_eq!(spec.argv[0], OsString::from("/bin/sh"));
        assert!(try_shell_spec("/bin/sh", false, "echo hi").is_ok());
    }

    #[test]
    fn windows_specs_launch_powershell_with_the_integration_and_commands_encoded() {
        let no_ps = || None;
        let plain = windows_shell_spec("pwsh.exe", "", &no_ps).unwrap();
        assert_eq!(plain.program, OsString::from("pwsh.exe"));
        assert_eq!(plain.argv[3], OsString::from("-EncodedCommand"));
        let command = windows_shell_spec("powershell.exe", "Get-ChildItem | Select -First 1", &no_ps).unwrap();
        assert_eq!(command.argv[3], OsString::from("-EncodedCommand"));
        assert_eq!(command.argv[2], OsString::from("-NoProfile"));
    }

    #[test]
    fn windows_cmd_specs_use_the_text_or_fall_back_to_powershell_for_hostile_text() {
        let no_ps = || None;
        let with_ps = || Some("C:\\ps\\pwsh.exe".to_string());
        let simple = windows_shell_spec("cmd.exe", "echo hi & dir", &no_ps).unwrap();
        assert_eq!(simple.argv.len(), 5);
        assert_eq!(simple.argv[4], OsString::from("echo hi & dir"));
        assert_eq!(windows_shell_spec("cmd.exe", "echo \"x\"", &no_ps).unwrap_err(), ShellCommandError::CmdCannotQuote);
        let rescued = windows_shell_spec("cmd.exe", "echo \"x\"", &with_ps).unwrap();
        assert_eq!(rescued.program, OsString::from("C:\\ps\\pwsh.exe"));
        assert_eq!(windows_shell_spec("cmd.exe", "  ", &no_ps).unwrap().argv, vec![OsString::from("cmd.exe")]);
    }

    #[test]
    fn windows_specs_reject_nul_bytes_for_every_shell() {
        let no_ps = || None;
        for shell in ["pwsh.exe", "cmd.exe", "wsl.exe"] {
            assert_eq!(windows_shell_spec(shell, "a\0b", &no_ps).unwrap_err(), ShellCommandError::NulByte);
        }
    }

    #[test]
    fn a_tilde_with_either_separator_expands_to_the_home_directory() {
        let home = PathBuf::from("home");
        assert_eq!(expand_working_directory("~/src", Some(&home)), Some(home.join("src")));
        assert_eq!(expand_working_directory("~\\src", Some(&home)), Some(home.join("src")));
    }

    #[cfg(unix)]
    #[test]
    fn expand_working_directory_handles_empty_tilde_and_plain_paths() {
        let home = PathBuf::from("/home/u");
        assert_eq!(expand_working_directory("", Some(&home)), None);
        assert_eq!(expand_working_directory(" ~ ", Some(&home)), Some(home.clone()));
        assert_eq!(expand_working_directory("~/src", Some(&home)), Some(PathBuf::from("/home/u/src")));
        assert_eq!(expand_working_directory("~/src", None), None);
        assert_eq!(expand_working_directory("/tmp", None), Some(PathBuf::from("/tmp")));
    }

    #[cfg(unix)]
    #[test]
    fn find_executable_checks_paths_and_the_path_variable() {
        assert!(find_executable(&OsString::from("/bin/sh"), None).is_some());
        assert!(find_executable(&OsString::from("/nope/sh"), None).is_none());
        assert!(find_executable(&OsString::from("sh"), Some(&OsString::from("/nonexistent:/bin:/usr/bin"))).is_some());
        assert!(find_executable(&OsString::from("sh"), None).is_none());
        assert!(find_executable(&OsString::new(), Some(&OsString::from("/bin"))).is_none());
    }
}
