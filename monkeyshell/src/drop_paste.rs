use std::path::{Path, PathBuf};

use monkeyshell_ui::toast::ToastKind;
use monkeyshell_ui::tr;

use crate::app::App;
use crate::paste_payload;

const MAX_DROPPED_PATHS: usize = 256;

pub(crate) fn quote_path(path: &Path) -> Option<String> {
    let text = path.to_str()?;
    if text.is_empty() || text.chars().any(|c| c.is_control()) {
        return None;
    }
    let mut quoted = String::with_capacity(text.len() + 2);
    quoted.push('\'');
    for c in text.chars() {
        if c == '\'' {
            quoted.push_str("'\\''");
        } else {
            quoted.push(c);
        }
    }
    quoted.push('\'');
    Some(quoted)
}

pub(crate) fn drop_payload(bracketed: bool, paths: &[PathBuf]) -> Option<Vec<u8>> {
    if paths.is_empty() {
        return None;
    }
    let mut text = String::new();
    for path in paths.iter().take(MAX_DROPPED_PATHS) {
        text.push_str(&quote_path(path)?);
        text.push(' ');
    }
    Some(paste_payload(bracketed, &text))
}

impl App {
    pub(crate) fn queue_dropped_file(&mut self, path: PathBuf) {
        if self.drop_buffer.len() < MAX_DROPPED_PATHS {
            self.drop_buffer.push(path);
        }
    }

    pub(crate) fn flush_dropped_files(&mut self) {
        if self.drop_buffer.is_empty() {
            return;
        }
        let paths = std::mem::take(&mut self.drop_buffer);
        let (x, y) = self.mouse_pos;
        let Some(pane_id) = self.pane_id_under_or_focused(x, y) else {
            return;
        };
        let Some(pane) = self.panes.get_mut(&pane_id) else {
            return;
        };
        match drop_payload(pane.vt.bracketed_paste_active(), &paths) {
            Some(payload) => {
                if pane.vt.is_scrolled_back() {
                    pane.vt.scroll(monkeyshell_vt::Scroll::Bottom);
                    self.scroll_dirty = true;
                }
                pane.queue_write(&payload);
            }
            None => self.push_toast(ToastKind::Warning, tr("drop.rejected"), None, None),
        }
    }

    pub(crate) fn handle_dropped_file(&mut self, path: PathBuf) {
        if self.preferences_open {
            self.preferences_section = crate::PreferencesSection::Plugins;
            self.preferences_query.clear();
            self.import_plugin(&path);
            return;
        }
        self.queue_dropped_file(path);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::test_app;

    fn quoted(text: &str) -> Option<String> {
        quote_path(Path::new(text))
    }

    #[cfg(unix)]
    #[test]
    fn a_plain_path_is_wrapped_in_single_quotes() {
        assert_eq!(quoted("/tmp/a.txt").as_deref(), Some("'/tmp/a.txt'"));
    }

    #[cfg(unix)]
    #[test]
    fn spaces_dollars_backticks_semicolons_and_globs_stay_inert_inside_the_quotes() {
        for raw in ["/tmp/a b", "/tmp/$HOME", "/tmp/`id`", "/tmp/a;rm -rf x", "/tmp/*.rs", "/tmp/a&b|c>d", "/tmp/\\x", "/tmp/\"q\""] {
            assert_eq!(quoted(raw), Some(format!("'{raw}'")), "{raw}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_single_quote_is_closed_escaped_and_reopened() {
        assert_eq!(quoted("/tmp/it's").as_deref(), Some("'/tmp/it'\\''s'"));
        assert_eq!(quoted("'").as_deref(), Some("''\\'''"));
    }

    #[cfg(unix)]
    #[test]
    fn unicode_is_kept_as_is() {
        assert_eq!(quoted("/tmp/ñandú-日本.txt").as_deref(), Some("'/tmp/ñandú-日本.txt'"));
    }

    #[cfg(unix)]
    #[test]
    fn paths_with_control_characters_are_rejected() {
        for raw in ["/tmp/a\nb", "/tmp/a\rb", "/tmp/\x1b[201~x", "/tmp/a\0b", "/tmp/a\x7fb", "/tmp/a\tb"] {
            assert_eq!(quoted(raw), None, "{raw:?}");
        }
        assert_eq!(quoted(""), None);
    }

    #[cfg(unix)]
    #[test]
    fn a_path_that_is_not_utf8_is_rejected() {
        #[cfg(unix)]
        #[cfg(unix)]
        use std::os::unix::ffi::OsStrExt;
        let path = Path::new(std::ffi::OsStr::from_bytes(b"/tmp/\xff\xfe"));
        assert_eq!(quote_path(path), None);
    }

    #[test]
    fn several_paths_are_joined_with_spaces_and_end_with_a_space_and_no_newline() {
        let paths = [PathBuf::from("/a b"), PathBuf::from("/c")];
        assert_eq!(drop_payload(false, &paths), Some(b"'/a b' '/c' ".to_vec()));
    }

    #[test]
    fn bracketed_paste_wraps_the_quoted_paths_once() {
        let paths = [PathBuf::from("/a")];
        let payload = drop_payload(true, &paths).unwrap();
        assert_eq!(payload, b"\x1b[200~'/a' \x1b[201~".to_vec());
    }

    #[test]
    fn one_bad_path_rejects_the_whole_drop() {
        let paths = [PathBuf::from("/ok"), PathBuf::from("/bad\n")];
        assert_eq!(drop_payload(false, &paths), None);
        assert_eq!(drop_payload(true, &[]), None);
    }

    #[test]
    fn the_payload_always_goes_through_the_hardened_paste() {
        let paths = [PathBuf::from("/a\u{1b}[201~")];
        assert_eq!(drop_payload(true, &paths), None);
    }

    #[cfg(unix)]
    #[test]
    fn dropped_files_accumulate_until_the_flush_and_reach_the_focused_pane() {
        let mut app = test_app("drop-flush");
        app.handle_dropped_file(PathBuf::from("/tmp/one"));
        app.handle_dropped_file(PathBuf::from("/tmp/two words"));
        assert_eq!(app.drop_buffer.len(), 2);
        app.flush_dropped_files();
        assert!(app.drop_buffer.is_empty());
    }

    #[cfg(unix)]
    #[test]
    fn a_rejected_drop_shows_a_notice_and_clears_the_buffer() {
        let mut app = test_app("drop-reject");
        app.handle_dropped_file(PathBuf::from("/tmp/bad\nname"));
        app.flush_dropped_files();
        assert!(app.drop_buffer.is_empty());
        assert!(app.toasts_active());
    }

    #[cfg(unix)]
    #[test]
    fn with_preferences_open_a_drop_is_imported_as_a_plugin_not_pasted() {
        let mut app = test_app("drop-plugin");
        app.open_preferences();
        app.handle_dropped_file(PathBuf::from("/no/such/file.mcplugin"));
        assert!(app.drop_buffer.is_empty());
        assert_eq!(app.preferences_section, crate::PreferencesSection::Plugins);
        assert!(app.plugin_message.is_some());
    }
}
