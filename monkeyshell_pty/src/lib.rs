use std::ffi::OsString;
use std::path::{Path, PathBuf};

#[cfg(unix)]
mod unix;
#[cfg(unix)]
mod watch;
#[cfg(unix)]
pub use unix::{Pty, WatchFd};
#[cfg(unix)]
pub use watch::PtyWatch;

#[cfg(not(unix))]
mod unsupported;
#[cfg(not(unix))]
pub use unsupported::{Pty, PtyWatch, WatchFd};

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
