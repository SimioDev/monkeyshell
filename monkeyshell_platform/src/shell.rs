#[cfg(windows)]
pub const FALLBACK_SHELL: &str = "cmd.exe";
#[cfg(not(windows))]
pub const FALLBACK_SHELL: &str = "/bin/sh";

#[cfg(windows)]
const SHELL_VAR: &str = "COMSPEC";
#[cfg(not(windows))]
const SHELL_VAR: &str = "SHELL";

pub fn env_shell() -> Option<String> {
    std::env::var(SHELL_VAR).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_fallback_shell_is_never_empty() {
        assert!(!FALLBACK_SHELL.is_empty());
    }

    #[test]
    fn env_shell_reads_the_platform_variable() {
        assert_eq!(env_shell(), std::env::var(SHELL_VAR).ok());
    }
}
