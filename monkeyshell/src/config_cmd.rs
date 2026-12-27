use std::io::Write;
use std::path::{Path, PathBuf};

use monkeyshell_config::{Config, Diagnostic, Problem, Severity};
use monkeyshell_ui::i18n::{Lang, tr_args_in, tr_in};

use crate::cli::ConfigCommand;

pub(crate) fn run(command: ConfigCommand, default_path: &Path) -> i32 {
    let ConfigCommand::Check { path } = command;
    let explicit = path.is_some();
    let path: PathBuf = path.unwrap_or_else(|| default_path.to_path_buf());
    let (config, _) = Config::load_with_issue(&path);
    let lang = monkeyshell_ui::i18n::system_language(config.ui.language);
    let stdout = std::io::stdout();
    check(&path, explicit, lang, &mut stdout.lock())
}

pub(crate) fn check(path: &Path, explicit: bool, lang: Lang, out: &mut dyn Write) -> i32 {
    let shown = path.display().to_string();
    if !explicit && !path.exists() {
        let _ = writeln!(out, "{}", tr_args_in(lang, "config_check.missing_default", &[("path", &shown)]));
        return 0;
    }
    let diagnostics = monkeyshell_config::check_file(path);
    for diagnostic in &diagnostics {
        let _ = writeln!(out, "{}", format_line(lang, &shown, diagnostic));
    }
    let errors = diagnostics.iter().filter(|d| d.severity == Severity::Error).count();
    let warnings = diagnostics.len() - errors;
    if diagnostics.is_empty() {
        let _ = writeln!(out, "{}", tr_args_in(lang, "config_check.ok", &[("path", &shown)]));
    } else {
        let _ = writeln!(
            out,
            "{}",
            tr_args_in(
                lang,
                "config_check.summary",
                &[("errors", &errors.to_string()), ("warnings", &warnings.to_string())]
            )
        );
    }
    monkeyshell_config::check_exit_code(&diagnostics)
}

pub(crate) fn describe(lang: Lang, diagnostic: &Diagnostic) -> String {
    let key = diagnostic.key.as_deref().unwrap_or("");
    match &diagnostic.problem {
        Problem::Unreadable { error } => tr_args_in(lang, "config_check.unreadable", &[("error", error)]),
        Problem::Syntax { detail } => tr_args_in(lang, "config_check.syntax", &[("detail", detail)]),
        Problem::InvalidColor { value } => {
            tr_args_in(lang, "config_check.invalid_color", &[("key", key), ("value", value)])
        }
        Problem::UnknownKey => tr_args_in(lang, "config_check.unknown_key", &[("key", key)]),
        Problem::UnknownAction => tr_args_in(lang, "config_check.unknown_action", &[("key", key)]),
        Problem::InvalidCombo { value } => {
            tr_args_in(lang, "config_check.invalid_combo", &[("key", key), ("value", value)])
        }
    }
}

fn format_line(lang: Lang, shown: &str, diagnostic: &Diagnostic) -> String {
    let label = match diagnostic.severity {
        Severity::Error => tr_in(lang, "config_check.label_error"),
        Severity::Warning => tr_in(lang, "config_check.label_warning"),
    };
    let place = match diagnostic.line {
        Some(line) => format!("{shown}:{line}"),
        None => shown.to_string(),
    };
    format!("{place}: {label}: {}", describe(lang, diagnostic))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::TestDir;

    fn run_check(text: Option<&str>, explicit: bool, lang: Lang) -> (i32, String) {
        let dir = TestDir::new("config_cmd");
        let path = dir.config_path();
        if let Some(text) = text {
            std::fs::write(&path, text).unwrap();
        }
        let mut out = Vec::new();
        let code = check(&path, explicit, lang, &mut out);
        let text = String::from_utf8(out).unwrap().replace(&path.display().to_string(), "FILE");
        (code, text)
    }

    #[test]
    fn a_clean_file_exits_zero() {
        let (code, text) = run_check(Some("font_size = 14\n"), false, Lang::En);
        assert_eq!(code, 0);
        assert_eq!(text, "FILE: no problems found\n");
    }

    #[test]
    fn warnings_exit_one_and_show_key_and_line() {
        let (code, text) = run_check(Some("font_size = 14\n[terminal]\nscrollbak = 1\n"), false, Lang::En);
        assert_eq!(code, 1);
        assert!(text.contains("FILE:3: warning: unknown key terminal.scrollbak"), "{text}");
        assert!(text.contains("errors: 0, warnings: 1"), "{text}");
    }

    #[test]
    fn errors_exit_two_and_follow_the_requested_language() {
        let (code, text) = run_check(Some("[colors]\nbackground = \"azul\"\n"), false, Lang::Es);
        assert_eq!(code, 2);
        assert!(text.contains("FILE:2: error: colors.background"), "{text}");
        assert!(text.contains("errores: 1, avisos: 0"), "{text}");
    }

    #[test]
    fn a_syntax_error_reports_its_line() {
        let (code, text) = run_check(Some("a = 1\nb = [\n"), false, Lang::En);
        assert_eq!(code, 2);
        assert!(text.contains("FILE:"), "{text}");
    }

    #[test]
    fn a_missing_default_file_is_fine_but_a_missing_explicit_path_is_an_error() {
        let (code, text) = run_check(None, false, Lang::En);
        assert_eq!(code, 0);
        assert!(text.contains("no config file yet"), "{text}");
        let (code, text) = run_check(None, true, Lang::En);
        assert_eq!(code, 2);
        assert!(text.contains("could not read"), "{text}");
    }

    #[test]
    fn checking_never_modifies_the_file() {
        let dir = TestDir::new("config_cmd_readonly");
        let path = dir.config_path();
        std::fs::write(&path, "zzz = 1\n[colors\n").unwrap();
        let before = std::fs::read(&path).unwrap();
        let mut out = Vec::new();
        check(&path, true, Lang::En, &mut out);
        assert_eq!(std::fs::read(&path).unwrap(), before);
        assert!(!dir.path().join("monkeyshell.toml.broken").exists());
    }

    #[test]
    fn every_problem_has_a_message_in_both_languages() {
        for lang in Lang::ALL {
            for problem in [
                Problem::Unreadable { error: "e".into() },
                Problem::Syntax { detail: "d".into() },
                Problem::InvalidColor { value: "v".into() },
                Problem::UnknownKey,
                Problem::UnknownAction,
                Problem::InvalidCombo { value: "v".into() },
            ] {
                let diagnostic =
                    Diagnostic { severity: Severity::Warning, problem, key: Some("k.x".into()), line: Some(1) };
                let text = describe(lang, &diagnostic);
                assert!(!text.contains("config_check."), "{lang:?}: {text}");
            }
        }
    }
}
