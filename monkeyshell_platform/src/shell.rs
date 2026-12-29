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

use std::ffi::OsString;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShellKind {
    Posix,
    Pwsh,
    WindowsPowerShell,
    Cmd,
    Wsl,
}

fn last_component(program: &str) -> &str {
    program.rsplit(['/', '\\']).next().unwrap_or(program)
}

pub fn shell_kind(program: &str) -> ShellKind {
    let name = last_component(program.trim().trim_matches('"')).to_ascii_lowercase();
    let stem = name.strip_suffix(".exe").unwrap_or(&name);
    match stem {
        "pwsh" | "pwsh-preview" => ShellKind::Pwsh,
        "powershell" => ShellKind::WindowsPowerShell,
        "cmd" => ShellKind::Cmd,
        "wsl" => ShellKind::Wsl,
        _ => ShellKind::Posix,
    }
}

impl ShellKind {
    pub fn is_powershell(self) -> bool {
        matches!(self, ShellKind::Pwsh | ShellKind::WindowsPowerShell)
    }
}

pub const WINDOWS_DEFAULT_SHELLS: [&str; 2] = ["pwsh.exe", "powershell.exe"];
pub const WINDOWS_FALLBACK_SHELL: &str = "cmd.exe";
pub const DEFAULT_PATHEXT: &str = ".COM;.EXE;.BAT;.CMD";

fn usable(candidate: &str) -> Option<&str> {
    let trimmed = candidate.trim();
    (!trimmed.is_empty() && !trimmed.contains('\0')).then_some(trimmed)
}

pub fn windows_default_shell(configured: &str, env_shell: Option<&str>, find: &dyn Fn(&str) -> Option<PathBuf>) -> String {
    if let Some(explicit) = usable(configured) {
        return explicit.to_string();
    }
    for candidate in WINDOWS_DEFAULT_SHELLS {
        if let Some(found) = find(candidate) {
            return found.to_string_lossy().into_owned();
        }
    }
    env_shell.and_then(usable).unwrap_or(WINDOWS_FALLBACK_SHELL).to_string()
}

pub fn resolve_with_pathext(
    program: &str,
    path_var: Option<&str>,
    pathext: Option<&str>,
    exists: &dyn Fn(&Path) -> bool,
) -> Option<PathBuf> {
    let program = program.trim().trim_matches('"');
    if program.is_empty() || program.contains('\0') {
        return None;
    }
    let extensions: Vec<String> = pathext
        .filter(|value| !value.trim().is_empty())
        .unwrap_or(DEFAULT_PATHEXT)
        .split(';')
        .map(str::trim)
        .filter(|ext| ext.starts_with('.') && ext.len() > 1)
        .map(str::to_ascii_lowercase)
        .collect();
    let has_extension = Path::new(last_component(program)).extension().is_some();
    let expand = |base: PathBuf| -> Option<PathBuf> {
        if has_extension && exists(&base) {
            return Some(base);
        }
        for ext in &extensions {
            let mut candidate = base.clone().into_os_string();
            candidate.push(ext);
            let candidate = PathBuf::from(candidate);
            if exists(&candidate) {
                return Some(candidate);
            }
        }
        (!has_extension && exists(&base)).then_some(base)
    };
    if program.contains(['/', '\\']) {
        return expand(PathBuf::from(program));
    }
    split_search_path(path_var?).into_iter().find_map(|dir| expand(join_search_dir(&dir, program)))
}

fn split_search_path(value: &str) -> Vec<String> {
    value
        .split(';')
        .map(|entry| entry.trim().trim_matches('"'))
        .filter(|entry| !entry.is_empty())
        .map(str::to_string)
        .collect()
}

fn join_search_dir(dir: &str, name: &str) -> PathBuf {
    if dir.ends_with(['/', '\\']) {
        PathBuf::from(format!("{dir}{name}"))
    } else {
        PathBuf::from(format!("{dir}\\{name}"))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ShellCommandError {
    Empty,
    NulByte,
    CmdCannotQuote,
}

impl std::fmt::Display for ShellCommandError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ShellCommandError::Empty => f.write_str("the command is empty"),
            ShellCommandError::NulByte => f.write_str("the command contains a NUL byte"),
            ShellCommandError::CmdCannotQuote => {
                f.write_str("this command cannot be passed to cmd.exe safely; use PowerShell")
            }
        }
    }
}

impl std::error::Error for ShellCommandError {}

fn cmd_can_carry(text: &str) -> bool {
    let has_blank = text.contains([' ', '\t', '\n', '\x0b']);
    !text.contains('"') && !(has_blank && text.ends_with('\\'))
}

const BASE64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

pub fn base64_utf16le(text: &str) -> String {
    let bytes: Vec<u8> = text.encode_utf16().flat_map(u16::to_le_bytes).collect();
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = chunk.get(1).copied().unwrap_or(0) as u32;
        let b2 = chunk.get(2).copied().unwrap_or(0) as u32;
        let triple = (b0 << 16) | (b1 << 8) | b2;
        out.push(BASE64[(triple >> 18) as usize & 63] as char);
        out.push(BASE64[(triple >> 12) as usize & 63] as char);
        out.push(if chunk.len() > 1 { BASE64[(triple >> 6) as usize & 63] as char } else { '=' });
        out.push(if chunk.len() > 2 { BASE64[triple as usize & 63] as char } else { '=' });
    }
    out
}

pub fn windows_shell_command(
    shell: &str,
    text: &str,
    powershell_fallback: Option<&str>,
) -> Result<Vec<OsString>, ShellCommandError> {
    if text.trim().is_empty() {
        return Err(ShellCommandError::Empty);
    }
    if text.contains('\0') {
        return Err(ShellCommandError::NulByte);
    }
    let kind = shell_kind(shell);
    let powershell = |program: &str| {
        vec![
            OsString::from(program),
            OsString::from("-NoLogo"),
            OsString::from("-NoProfile"),
            OsString::from("-EncodedCommand"),
            OsString::from(base64_utf16le(text)),
        ]
    };
    match kind {
        ShellKind::Pwsh | ShellKind::WindowsPowerShell => Ok(powershell(shell)),
        ShellKind::Cmd => {
            if cmd_can_carry(text) {
                Ok(vec![
                    OsString::from(shell),
                    OsString::from("/d"),
                    OsString::from("/s"),
                    OsString::from("/c"),
                    OsString::from(text),
                ])
            } else if let Some(fallback) = powershell_fallback {
                Ok(powershell(fallback))
            } else {
                Err(ShellCommandError::CmdCannotQuote)
            }
        }
        ShellKind::Wsl => Ok(vec![
            OsString::from(shell),
            OsString::from("--exec"),
            OsString::from("sh"),
            OsString::from("-c"),
            OsString::from(text),
        ]),
        ShellKind::Posix => Ok(vec![OsString::from(shell), OsString::from("-c"), OsString::from(text)]),
    }
}

pub const POWERSHELL_INTEGRATION: &str = include_str!("../../shell-integration/powershell-integration.ps1");

pub fn interactive_argv(shell: &str) -> Vec<OsString> {
    if shell_kind(shell).is_powershell() {
        vec![
            OsString::from(shell),
            OsString::from("-NoLogo"),
            OsString::from("-NoExit"),
            OsString::from("-EncodedCommand"),
            OsString::from(base64_utf16le(POWERSHELL_INTEGRATION)),
        ]
    } else {
        vec![OsString::from(shell)]
    }
}

pub fn login_shell_ignored_on_this_os() -> bool {
    cfg!(windows)
}

pub fn find_on_path(program: &str) -> Option<PathBuf> {
    let path_var = std::env::var("PATH").ok();
    let pathext = std::env::var("PATHEXT").ok();
    resolve_with_pathext(program, path_var.as_deref(), pathext.as_deref(), &|path| path.is_file())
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

    fn fake_fs(files: &'static [&'static str]) -> impl Fn(&Path) -> bool {
        move |path| files.iter().any(|file| Path::new(file) == path)
    }

    #[test]
    fn shell_kind_reads_the_file_name_with_either_separator_and_any_case() {
        assert_eq!(shell_kind("pwsh.exe"), ShellKind::Pwsh);
        assert_eq!(shell_kind("C:\\Program Files\\PowerShell\\7\\PWSH.EXE"), ShellKind::Pwsh);
        assert_eq!(shell_kind("C:/Windows/System32/WindowsPowerShell/v1.0/powershell.exe"), ShellKind::WindowsPowerShell);
        assert_eq!(shell_kind("\"C:\\Windows\\System32\\cmd.exe\""), ShellKind::Cmd);
        assert_eq!(shell_kind("cmd"), ShellKind::Cmd);
        assert_eq!(shell_kind("wsl.exe"), ShellKind::Wsl);
        assert_eq!(shell_kind("/bin/zsh"), ShellKind::Posix);
        assert_eq!(shell_kind("C:\\Program Files\\Git\\bin\\bash.exe"), ShellKind::Posix);
        assert_eq!(shell_kind(""), ShellKind::Posix);
    }

    #[test]
    fn the_windows_default_shell_follows_the_documented_order() {
        let both = |name: &str| Some(PathBuf::from(format!("C:\\bin\\{name}")));
        assert_eq!(windows_default_shell("", Some("C:\\Windows\\cmd.exe"), &both), "C:\\bin\\pwsh.exe");
        let only_legacy = |name: &str| (name == "powershell.exe").then(|| PathBuf::from("C:\\ps\\powershell.exe"));
        assert_eq!(windows_default_shell("  ", None, &only_legacy), "C:\\ps\\powershell.exe");
        let none = |_: &str| None;
        assert_eq!(windows_default_shell("", Some("D:\\sys\\cmd.exe"), &none), "D:\\sys\\cmd.exe");
        assert_eq!(windows_default_shell("", None, &none), "cmd.exe");
        assert_eq!(windows_default_shell("", Some("   "), &none), "cmd.exe");
    }

    #[test]
    fn an_explicit_shell_wins_over_detection_and_wsl_is_only_ever_explicit() {
        let all = |name: &str| Some(PathBuf::from(name));
        assert_eq!(windows_default_shell(" wsl.exe ", None, &all), "wsl.exe");
        assert!(!WINDOWS_DEFAULT_SHELLS.contains(&"wsl.exe"));
        assert_eq!(windows_default_shell("nu.exe", None, &all), "nu.exe");
        assert_eq!(windows_default_shell("bad\0shell", None, &|_| None), "cmd.exe");
    }

    #[test]
    fn pathext_resolution_tries_each_extension_in_order() {
        let fs = fake_fs(&["C:\\a\\tool.cmd", "C:\\b\\tool.exe", "C:\\b\\tool.bat"]);
        let path = Some("C:\\a;C:\\b");
        let resolved = resolve_with_pathext("tool", path, Some(".EXE;.CMD"), &fs);
        assert_eq!(resolved, Some(PathBuf::from("C:\\a\\tool.cmd")));
        let only_b = resolve_with_pathext("tool", Some("C:\\b"), Some(".COM;.EXE;.BAT"), &fs);
        assert_eq!(only_b, Some(PathBuf::from("C:\\b\\tool.exe")));
    }

    #[test]
    fn pathext_resolution_respects_an_explicit_extension_and_quoted_entries() {
        let fs = fake_fs(&["C:\\Program Files\\x\\app.exe"]);
        let found = resolve_with_pathext("app.exe", Some("\"C:\\Program Files\\x\\\";C:\\other"), None, &fs);
        assert_eq!(found, Some(PathBuf::from("C:\\Program Files\\x\\app.exe")));
        assert_eq!(resolve_with_pathext("app.com", Some("C:\\other"), None, &fs), None);
    }

    #[test]
    fn pathext_resolution_handles_garbage_without_panicking() {
        let nothing = |_: &Path| false;
        assert_eq!(resolve_with_pathext("", Some("C:\\a"), None, &nothing), None);
        assert_eq!(resolve_with_pathext("x\0y", Some("C:\\a"), None, &nothing), None);
        assert_eq!(resolve_with_pathext("x", None, Some(";;.;"), &nothing), None);
        assert_eq!(resolve_with_pathext("x", Some(";;\"\";"), Some("é;.é"), &nothing), None);
    }

    #[test]
    fn a_path_with_a_directory_is_resolved_without_searching_the_path_variable() {
        let fs = fake_fs(&["C:\\tools\\run.exe"]);
        assert_eq!(
            resolve_with_pathext("C:\\tools\\run", None, None, &fs),
            Some(PathBuf::from("C:\\tools\\run.exe"))
        );
        assert_eq!(resolve_with_pathext("C:\\tools\\nope", None, None, &fs), None);
    }

    #[test]
    fn base64_of_utf16_matches_known_powershell_encodings() {
        assert_eq!(base64_utf16le("ls"), "bABzAA==");
        assert_eq!(base64_utf16le("a"), "YQA=");
        assert_eq!(base64_utf16le("abc"), "YQBiAGMA");
        assert_eq!(base64_utf16le(""), "");
        assert_eq!(base64_utf16le("\u{1F600}"), "PdgA3g==");
    }

    #[test]
    fn powershell_commands_are_encoded_so_no_quoting_can_break_them() {
        let hostile = "echo \"a b\" & `whoami` | 'x' $(1+1) \\";
        for shell in ["pwsh.exe", "C:\\x\\powershell.exe"] {
            let argv = windows_shell_command(shell, hostile, None).unwrap();
            assert_eq!(argv[0], OsString::from(shell));
            assert_eq!(argv[1], OsString::from("-NoLogo"));
            assert_eq!(argv[2], OsString::from("-NoProfile"));
            assert_eq!(argv[3], OsString::from("-EncodedCommand"));
            assert_eq!(argv[4], OsString::from(base64_utf16le(hostile)));
            assert_eq!(argv.len(), 5);
        }
    }

    #[test]
    fn cmd_gets_the_text_verbatim_after_slash_s_slash_c() {
        let argv = windows_shell_command("cmd.exe", "echo hi & dir %PATH%", None).unwrap();
        let expected: Vec<OsString> = ["cmd.exe", "/d", "/s", "/c", "echo hi & dir %PATH%"].iter().map(OsString::from).collect();
        assert_eq!(argv, expected);
    }

    #[test]
    fn cmd_texts_it_cannot_carry_use_powershell_or_fail_clearly() {
        for hostile in ["echo \"x\"", "dir C:\\my dir\\", "say \"\" \\\""] {
            assert_eq!(
                windows_shell_command("cmd.exe", hostile, None),
                Err(ShellCommandError::CmdCannotQuote),
                "{hostile}"
            );
            let argv = windows_shell_command("cmd.exe", hostile, Some("pwsh.exe")).unwrap();
            assert_eq!(argv[0], OsString::from("pwsh.exe"));
            assert_eq!(argv[3], OsString::from("-EncodedCommand"));
        }
        assert!(windows_shell_command("cmd.exe", "dir C:\\x", None).is_ok());
        assert!(windows_shell_command("cmd.exe", "cd\\", None).is_ok());
    }

    #[test]
    fn empty_and_nul_commands_are_rejected_for_every_shell() {
        for shell in ["pwsh.exe", "cmd.exe", "wsl.exe", "/bin/sh"] {
            assert_eq!(windows_shell_command(shell, "  ", None), Err(ShellCommandError::Empty));
            assert_eq!(windows_shell_command(shell, "a\0b", None), Err(ShellCommandError::NulByte));
        }
    }

    #[test]
    fn wsl_runs_the_text_through_sh_inside_the_distribution() {
        let argv = windows_shell_command("wsl.exe", "ls -la", None).unwrap();
        let expected: Vec<OsString> = ["wsl.exe", "--exec", "sh", "-c", "ls -la"].iter().map(OsString::from).collect();
        assert_eq!(argv, expected);
    }

    #[test]
    fn posix_shells_keep_the_dash_c_form() {
        let argv = windows_shell_command("C:\\git\\bash.exe", "echo hi", None).unwrap();
        assert_eq!(argv[1], OsString::from("-c"));
    }

    #[test]
    fn powershell_starts_with_the_integration_loaded_after_the_profile() {
        let argv = interactive_argv("C:\\x\\pwsh.exe");
        let flags: Vec<String> = argv.iter().map(|arg| arg.to_string_lossy().into_owned()).collect();
        assert_eq!(&flags[1..4], ["-NoLogo", "-NoExit", "-EncodedCommand"]);
        assert!(!flags.iter().any(|flag| flag.eq_ignore_ascii_case("-NoProfile")));
        assert_eq!(flags[4], base64_utf16le(POWERSHELL_INTEGRATION));
        assert_eq!(interactive_argv("cmd.exe"), vec![OsString::from("cmd.exe")]);
        assert_eq!(interactive_argv("wsl.exe"), vec![OsString::from("wsl.exe")]);
    }

    #[test]
    fn the_powershell_script_emits_every_mark_and_the_directory_url() {
        for needle in ["]133;A", "]133;B", "]133;C", "]133;D;", "]7;", "AbsoluteUri", "PSConsoleHostReadLine", "global:prompt"] {
            assert!(POWERSHELL_INTEGRATION.contains(needle), "{needle}");
        }
    }

    #[test]
    fn the_powershell_script_never_touches_the_user_profile_or_files() {
        let lowered = POWERSHELL_INTEGRATION.to_ascii_lowercase();
        for forbidden in ["$profile", "set-content", "out-file", "add-content", "new-item", "remove-item"] {
            assert!(!lowered.contains(forbidden), "{forbidden}");
        }
        assert!(POWERSHELL_INTEGRATION.is_ascii());
    }

    #[test]
    fn login_shell_is_only_ignored_on_windows() {
        assert_eq!(login_shell_ignored_on_this_os(), cfg!(windows));
    }
}
