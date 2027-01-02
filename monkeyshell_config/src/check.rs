use std::path::Path;

use toml::de::{DeTable, DeValue};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Severity {
    Warning,
    Error,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Problem {
    Unreadable { error: String },
    Syntax { detail: String },
    InvalidColor { value: String },
    UnknownKey,
    UnknownAction,
    InvalidCombo { value: String },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Diagnostic {
    pub severity: Severity,
    pub problem: Problem,
    pub key: Option<String>,
    pub line: Option<usize>,
}

pub fn check_file(path: &Path) -> Vec<Diagnostic> {
    match std::fs::read_to_string(path) {
        Ok(text) => check_text(&text),
        Err(err) => vec![Diagnostic {
            severity: Severity::Error,
            problem: Problem::Unreadable { error: err.to_string() },
            key: None,
            line: None,
        }],
    }
}

enum Kind {
    Leaf,
    Open,
    Table(&'static [(&'static str, Kind)]),
    Array(&'static [(&'static str, Kind)]),
}

const FONT: &[(&str, Kind)] = &[("ligatures", Kind::Leaf)];
const COLORS: &[(&str, Kind)] = &[
    ("background", Kind::Leaf),
    ("foreground", Kind::Leaf),
    ("background_opacity", Kind::Leaf),
    ("selection_background", Kind::Leaf),
    ("divider_color", Kind::Leaf),
    ("focus_border_color", Kind::Leaf),
    ("palette", Kind::Leaf),
    ("bold_is_bright", Kind::Leaf),
    ("allow_bold", Kind::Leaf),
    ("inactive_pane_dim", Kind::Leaf),
    ("title_active_color", Kind::Leaf),
    ("title_inactive_color", Kind::Leaf),
    ("title_broadcast_color", Kind::Leaf),
];
const FEATURES: &[(&str, Kind)] = &[
    ("agent_status_indicator", Kind::Leaf),
    ("external_input_flash", Kind::Leaf),
    ("bell_flash", Kind::Leaf),
    ("agent_notifications", Kind::Leaf),
    ("agent_notify_done", Kind::Leaf),
    ("agent_notify_blocked", Kind::Leaf),
    ("agent_notify_error", Kind::Leaf),
    ("clickable_urls", Kind::Leaf),
    ("control_socket", Kind::Leaf),
    ("pane_titlebar", Kind::Leaf),
    ("pane_branch", Kind::Leaf),
    ("long_command_notifications", Kind::Leaf),
    ("long_command_seconds", Kind::Leaf),
    ("config_hot_reload", Kind::Leaf),
];
const OVERRIDES: &[(&str, Kind)] =
    &[("binary", Kind::Leaf), ("model", Kind::Leaf), ("extra_args", Kind::Leaf)];
const CUSTOM: &[(&str, Kind)] = &[
    ("command", Kind::Leaf),
    ("stdin", Kind::Leaf),
    ("parser", Kind::Leaf),
    ("text_pointer", Kind::Leaf),
];
const ASSISTANT: &[(&str, Kind)] = &[
    ("provider", Kind::Leaf),
    ("model", Kind::Leaf),
    ("show_usage", Kind::Leaf),
    ("enabled", Kind::Leaf),
    ("reply_language", Kind::Leaf),
    ("confirm_before_send", Kind::Leaf),
    ("acknowledge_tool_access", Kind::Leaf),
    ("claude", Kind::Table(OVERRIDES)),
    ("codex", Kind::Table(OVERRIDES)),
    ("gemini", Kind::Table(OVERRIDES)),
    ("antigravity", Kind::Table(OVERRIDES)),
    ("opencode", Kind::Table(OVERRIDES)),
    ("amp", Kind::Table(OVERRIDES)),
    ("custom", Kind::Table(CUSTOM)),
];
const AGENT_PROFILE: &[(&str, Kind)] = &[
    ("id", Kind::Leaf),
    ("label", Kind::Leaf),
    ("enabled", Kind::Leaf),
    ("processes", Kind::Leaf),
    ("cmdline_contains", Kind::Leaf),
    ("color", Kind::Leaf),
    ("icon", Kind::Leaf),
    ("launch", Kind::Leaf),
    ("initial_prompt", Kind::Leaf),
    ("title_working", Kind::Leaf),
    ("title_idle", Kind::Leaf),
    ("title_blocked", Kind::Leaf),
    ("approve_keys", Kind::Leaf),
    ("deny_keys", Kind::Leaf),
    ("confirm_keys", Kind::Leaf),
];
const AGENTS: &[(&str, Kind)] = &[
    ("detect", Kind::Leaf),
    ("heuristics", Kind::Leaf),
    ("heuristics_output", Kind::Leaf),
    ("launcher", Kind::Leaf),
    ("known", Kind::Array(AGENT_PROFILE)),
];
const TERMINAL: &[(&str, Kind)] = &[
    ("shell", Kind::Leaf),
    ("login_shell", Kind::Leaf),
    ("command", Kind::Leaf),
    ("working_directory", Kind::Leaf),
    ("scrollback_lines", Kind::Leaf),
    ("scroll_on_output", Kind::Leaf),
    ("scroll_on_keystroke", Kind::Leaf),
    ("exit_action", Kind::Leaf),
    ("bell", Kind::Leaf),
    ("copy_on_selection", Kind::Leaf),
    ("smart_copy", Kind::Leaf),
    ("disable_mouse_paste", Kind::Leaf),
    ("word_chars", Kind::Leaf),
    ("confirm_close_running", Kind::Leaf),
    ("focus", Kind::Leaf),
    ("ime", Kind::Leaf),
    ("paste_images", Kind::Leaf),
    ("scrollbar", Kind::Leaf),
];
const CURSOR: &[(&str, Kind)] = &[
    ("shape", Kind::Leaf),
    ("blink", Kind::Leaf),
    ("blink_interval_ms", Kind::Leaf),
    ("color", Kind::Leaf),
    ("unfocused", Kind::Leaf),
];
const UI: &[(&str, Kind)] = &[
    ("accent", Kind::Leaf),
    ("show_toolbar_icons", Kind::Leaf),
    ("toasts", Kind::Leaf),
    ("language", Kind::Leaf),
];
const UPDATES: &[(&str, Kind)] = &[("check", Kind::Leaf)];
const MCP: &[(&str, Kind)] = &[("enabled", Kind::Leaf), ("allow_remember", Kind::Leaf)];
const SESSION: &[(&str, Kind)] = &[("restore", Kind::Leaf)];
const ROOT: &[(&str, Kind)] = &[
    ("font_family", Kind::Leaf),
    ("font_size", Kind::Leaf),
    ("font", Kind::Table(FONT)),
    ("colors", Kind::Table(COLORS)),
    ("active_profile", Kind::Leaf),
    ("keybindings", Kind::Open),
    ("features", Kind::Table(FEATURES)),
    ("assistant", Kind::Table(ASSISTANT)),
    ("claude", Kind::Table(ASSISTANT)),
    ("agents", Kind::Table(AGENTS)),
    ("terminal", Kind::Table(TERMINAL)),
    ("cursor", Kind::Table(CURSOR)),
    ("ui", Kind::Table(UI)),
    ("completion", Kind::Open),
    ("mcp", Kind::Table(MCP)),
    ("updates", Kind::Table(UPDATES)),
    ("session", Kind::Table(SESSION)),
];

const FATAL_COLORS: &[&str] = &[
    "colors.background",
    "colors.foreground",
    "colors.selection_background",
    "colors.divider_color",
    "colors.focus_border_color",
];
const OPTIONAL_COLORS: &[&str] = &[
    "colors.title_active_color",
    "colors.title_inactive_color",
    "colors.title_broadcast_color",
    "cursor.color",
    "ui.accent",
];

fn line_of(text: &str, offset: usize) -> usize {
    let end = offset.min(text.len());
    text.as_bytes()[..end].iter().filter(|byte| **byte == b'\n').count() + 1
}

fn join(prefix: &str, key: &str) -> String {
    if prefix.is_empty() { key.to_string() } else { format!("{prefix}.{key}") }
}

fn walk(text: &str, table: &DeTable<'_>, schema: &[(&str, Kind)], prefix: &str, out: &mut Vec<Diagnostic>) {
    for (key, value) in table.iter() {
        let name: &str = key.get_ref().as_ref();
        let path = join(prefix, name);
        let line = Some(line_of(text, key.span().start));
        let Some((_, kind)) = schema.iter().find(|(known, _)| *known == name) else {
            out.push(Diagnostic { severity: Severity::Warning, problem: Problem::UnknownKey, key: Some(path), line });
            continue;
        };
        match (kind, value.get_ref()) {
            (Kind::Table(inner), DeValue::Table(sub)) => walk(text, sub, inner, &path, out),
            (Kind::Array(inner), DeValue::Array(items)) => {
                for item in items.iter() {
                    if let DeValue::Table(sub) = item.get_ref() {
                        walk(text, sub, inner, &path, out);
                    }
                }
            }
            _ => {}
        }
    }
}

fn lookup<'a, 'i>(table: &'a DeTable<'i>, path: &str) -> Option<(usize, &'a DeValue<'i>)> {
    let mut parts = path.split('.');
    let mut current = table;
    let mut last = parts.next()?;
    for next in parts {
        let (_, value) = current.iter().find(|(key, _)| key.get_ref().as_ref() == last)?;
        let DeValue::Table(sub) = value.get_ref() else {
            return None;
        };
        current = sub;
        last = next;
    }
    let (key, value) = current.iter().find(|(key, _)| key.get_ref().as_ref() == last)?;
    Some((key.span().start, value.get_ref()))
}

fn check_colors(text: &str, table: &DeTable<'_>, out: &mut Vec<Diagnostic>) {
    let groups = [(FATAL_COLORS, Severity::Error), (OPTIONAL_COLORS, Severity::Warning)];
    for (paths, severity) in groups {
        for path in paths {
            let Some((offset, DeValue::String(value))) = lookup(table, path) else {
                continue;
            };
            if crate::parse_hex_color(value).is_err() {
                out.push(Diagnostic {
                    severity,
                    problem: Problem::InvalidColor { value: value.to_string() },
                    key: Some((*path).to_string()),
                    line: Some(line_of(text, offset)),
                });
            }
        }
    }
}

fn check_keybindings(text: &str, table: &DeTable<'_>, out: &mut Vec<Diagnostic>) {
    let Some((_, DeValue::Table(bindings))) = lookup(table, "keybindings") else {
        return;
    };
    for (key, value) in bindings.iter() {
        let name: &str = key.get_ref().as_ref();
        let path = format!("keybindings.{name}");
        let line = Some(line_of(text, key.span().start));
        if crate::KeyAction::from_config_key(name).is_none() {
            out.push(Diagnostic { severity: Severity::Warning, problem: Problem::UnknownAction, key: Some(path), line });
            continue;
        }
        let combo = match value.get_ref() {
            DeValue::String(combo) => combo.to_string(),
            _ => String::new(),
        };
        if crate::KeyCombo::parse(&combo).is_none() {
            out.push(Diagnostic {
                severity: Severity::Warning,
                problem: Problem::InvalidCombo { value: combo },
                key: Some(path),
                line,
            });
        }
    }
}

pub fn check_text(text: &str) -> Vec<Diagnostic> {
    let mut out = Vec::new();
    let table = match DeTable::parse(text) {
        Ok(table) => table,
        Err(err) => {
            out.push(Diagnostic {
                severity: Severity::Error,
                problem: Problem::Syntax { detail: err.message().to_string() },
                key: None,
                line: err.span().map(|span| line_of(text, span.start)),
            });
            return out;
        }
    };
    if let Err(err) = toml::from_str::<crate::RawConfig>(text) {
        out.push(Diagnostic {
            severity: Severity::Error,
            problem: Problem::Syntax { detail: err.message().to_string() },
            key: None,
            line: err.span().map(|span| line_of(text, span.start)),
        });
    }
    let root = table.get_ref();
    walk(text, root, ROOT, "", &mut out);
    check_colors(text, root, &mut out);
    check_keybindings(text, root, &mut out);
    out.sort_by_key(|diagnostic| diagnostic.line.unwrap_or(0));
    out
}

pub fn exit_code(diagnostics: &[Diagnostic]) -> i32 {
    if diagnostics.iter().any(|d| d.severity == Severity::Error) {
        2
    } else if diagnostics.is_empty() {
        0
    } else {
        1
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Config;

    fn problems(text: &str) -> Vec<(Severity, Problem, Option<String>, Option<usize>)> {
        check_text(text).into_iter().map(|d| (d.severity, d.problem, d.key, d.line)).collect()
    }

    #[test]
    fn a_saved_default_config_has_no_diagnostics() {
        let dir = std::env::temp_dir().join(format!("ms_check_default_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("monkeyshell.toml");
        Config::default().save(&path).unwrap();
        let found = check_file(&path);
        std::fs::remove_dir_all(&dir).ok();
        assert_eq!(found, Vec::new());
    }

    #[test]
    fn an_empty_file_is_fine() {
        assert!(check_text("").is_empty());
    }

    #[test]
    fn a_syntax_error_is_an_error_with_its_line() {
        let found = problems("font_size = 14\n\n[colors\nbackground = \"#000000\"\n");
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].0, Severity::Error);
        assert!(matches!(found[0].1, Problem::Syntax { .. }));
        assert_eq!(found[0].3, Some(3));
    }

    #[test]
    fn a_wrong_type_on_a_strict_key_is_an_error_with_its_line() {
        let found = problems("font_family = \"x\"\nfont_size = \"big\"\n");
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].0, Severity::Error);
        assert_eq!(found[0].3, Some(2));
    }

    #[test]
    fn a_bad_theme_color_is_an_error_naming_the_key_and_line() {
        let found = problems("[colors]\nforeground = \"#ffffff\"\nbackground = \"blue\"\n");
        assert_eq!(
            found,
            vec![(
                Severity::Error,
                Problem::InvalidColor { value: "blue".into() },
                Some("colors.background".into()),
                Some(3)
            )]
        );
    }

    #[test]
    fn a_bad_optional_color_is_only_a_warning() {
        let found = problems("[cursor]\ncolor = \"nope\"\n[ui]\naccent = \"#12\"\n");
        assert_eq!(found.len(), 2);
        assert!(found.iter().all(|f| f.0 == Severity::Warning && matches!(f.1, Problem::InvalidColor { .. })));
        assert_eq!(found[0].2.as_deref(), Some("cursor.color"));
        assert_eq!(found[1].2.as_deref(), Some("ui.accent"));
    }

    #[test]
    fn unknown_keys_are_warnings_with_the_full_path_and_line() {
        let found = problems("fonst_size = 3\n[terminal]\nscrollbak = 5\nime = true\n[nothing]\nx = 1\n");
        let keys: Vec<_> = found.iter().map(|f| (f.0, f.2.clone().unwrap(), f.3.unwrap())).collect();
        assert_eq!(
            keys,
            vec![
                (Severity::Warning, "fonst_size".to_string(), 1),
                (Severity::Warning, "terminal.scrollbak".to_string(), 3),
                (Severity::Warning, "nothing".to_string(), 5),
            ]
        );
        assert!(found.iter().all(|f| f.1 == Problem::UnknownKey));
    }

    #[test]
    fn known_nested_sections_and_the_legacy_claude_table_are_accepted() {
        let text = "[claude]\nmodel = \"x\"\n[assistant.codex]\nbinary = \"codex\"\n[assistant.custom]\ncommand = [\"a\"]\n[[agents.known]]\nid = \"z\"\n[features]\nconfig_hot_reload = false\n[terminal]\npaste_images = \"off\"\n";
        assert_eq!(problems(text), Vec::new());
    }

    #[test]
    fn the_session_table_is_known_and_its_typos_are_flagged() {
        assert_eq!(problems("[session]\nrestore = \"ask\"\n"), Vec::new());
        let found = problems("[session]\nrestor = \"ask\"\n");
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].2.as_deref(), Some("session.restor"));
    }

    #[test]
    fn keybindings_flag_unknown_actions_and_unparsable_combos() {
        let found = problems("[keybindings]\nnew_tab = \"ctrl+shift+t\"\nteleport = \"ctrl+t\"\nclose_pane = \"\"\n");
        assert_eq!(found.len(), 2);
        assert_eq!(found[0].1, Problem::UnknownAction);
        assert_eq!(found[0].2.as_deref(), Some("keybindings.teleport"));
        assert_eq!(found[0].3, Some(3));
        assert!(matches!(found[1].1, Problem::InvalidCombo { .. }));
        assert_eq!(found[1].2.as_deref(), Some("keybindings.close_pane"));
    }

    #[test]
    fn exit_codes_follow_the_worst_severity() {
        assert_eq!(exit_code(&check_text("")), 0);
        assert_eq!(exit_code(&check_text("zzz = 1")), 1);
        assert_eq!(exit_code(&check_text("zzz = 1\n[colors]\nbackground = \"x\"")), 2);
    }

    #[test]
    fn an_unreadable_path_is_an_error() {
        let found = check_file(Path::new("/definitely/not/here/monkeyshell.toml"));
        assert_eq!(exit_code(&found), 2);
        assert!(matches!(found[0].problem, Problem::Unreadable { .. }));
    }

    #[test]
    fn garbage_never_panics() {
        for text in ["\u{0}", "[[[", "a = ", "= 1", "[a]\n[a]", "k = '''", "\u{feff}[x]"] {
            let _ = check_text(text);
        }
    }
}
