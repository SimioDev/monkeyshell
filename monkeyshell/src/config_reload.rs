use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

use monkeyshell_config::{Config, Severity};
use monkeyshell_ui::toast::ToastKind;
use monkeyshell_ui::{tr, tr_args};

use crate::app::App;

const POLL_INTERVAL: Duration = Duration::from_secs(1);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Stamp {
    modified: Option<SystemTime>,
    len: u64,
    inode: u64,
}

fn file_identity(meta: &std::fs::Metadata) -> u64 {
    monkeyshell_platform::fs_private::file_id(meta)
}

fn stamp_of(path: &Path) -> Option<Stamp> {
    let meta = std::fs::metadata(path).ok()?;
    if !meta.is_file() {
        return None;
    }
    Some(Stamp { modified: meta.modified().ok(), len: meta.len(), inode: file_identity(&meta) })
}

pub(crate) struct ConfigWatch {
    path: PathBuf,
    seen: Option<Stamp>,
    candidate: Option<Stamp>,
    next_poll: Instant,
}

impl ConfigWatch {
    pub(crate) fn new(path: PathBuf) -> ConfigWatch {
        let seen = stamp_of(&path);
        ConfigWatch { path, seen, candidate: None, next_poll: Instant::now() + POLL_INTERVAL }
    }

    pub(crate) fn mark_written(&mut self) {
        self.seen = stamp_of(&self.path);
        self.candidate = None;
    }

    pub(crate) fn poll(&mut self, now: Instant) -> bool {
        if now < self.next_poll {
            return false;
        }
        self.next_poll = now + POLL_INTERVAL;
        let Some(current) = stamp_of(&self.path) else {
            self.candidate = None;
            return false;
        };
        if self.seen == Some(current) {
            self.candidate = None;
            return false;
        }
        if self.candidate == Some(current) {
            self.seen = Some(current);
            self.candidate = None;
            return true;
        }
        self.candidate = Some(current);
        false
    }
}

impl App {
    pub(crate) fn persist_config(&mut self) {
        if std::mem::take(&mut self.config_on_disk_invalid) {
            let mut backup = self.config_path.clone().into_os_string();
            backup.push(".broken");
            let _ = std::fs::copy(&self.config_path, PathBuf::from(backup));
        }
        let _ = self.config.save(&self.config_path);
        self.config_watch.mark_written();
    }

    pub(crate) fn tick_config_reload(&mut self, now: Instant) -> bool {
        if !self.config_watch.poll(now) {
            return false;
        }
        self.reload_config_from_disk()
    }

    pub(crate) fn reload_config_from_disk(&mut self) -> bool {
        if !self.config_path.is_file() {
            return false;
        }
        let (new, issue) = Config::load_with_issue(&self.config_path);
        if !self.config_path.is_file() {
            return false;
        }
        let enabled = self.config.features.config_hot_reload;
        if issue.is_some() {
            if !enabled {
                return false;
            }
            self.report_reload_problem();
            return true;
        }
        if !enabled && !new.features.config_hot_reload {
            return false;
        }
        self.config_on_disk_invalid = false;
        self.apply_reloaded_config(new);
        self.push_toast(ToastKind::Success, tr("toast.config_reloaded"), None, None);
        true
    }

    fn report_reload_problem(&mut self) {
        self.config_on_disk_invalid = true;
        let lang = monkeyshell_ui::i18n::language();
        let first = monkeyshell_config::check_file(&self.config_path)
            .into_iter()
            .find(|diagnostic| diagnostic.severity == Severity::Error);
        let body = match first {
            Some(diagnostic) => {
                let reason = crate::config_cmd::describe(lang, &diagnostic);
                match diagnostic.line {
                    Some(line) => {
                        tr_args("toast.config_reload_line", &[("line", &line.to_string()), ("reason", &reason)])
                    }
                    None => tr_args("toast.config_reload_reason", &[("reason", &reason)]),
                }
            }
            None => tr("toast.config_reload_unknown").to_string(),
        };
        eprintln!("monkeyshell: {body}");
        self.push_toast(
            ToastKind::Error,
            tr("toast.config_reload_failed"),
            Some(&body),
            Some((tr("toast.reveal_file"), "reveal")),
        );
    }

    pub(crate) fn apply_reloaded_config(&mut self, new: Config) {
        let old = std::mem::replace(&mut self.config, new);
        let font_family_changed = old.font_family != self.config.font_family;
        let font_size_changed = old.font_size != self.config.font_size;
        if font_family_changed
            && let Some(renderer) = self.renderer.as_mut()
        {
            renderer.set_font_family(&self.config.font_family);
        }
        if font_family_changed || font_size_changed {
            let size = self.config.font_size;
            self.apply_font_size_change(size);
        }
        if old.colors != self.config.colors {
            self.apply_colors_change();
        }
        if old.appearance != self.config.appearance {
            self.apply_appearance_change();
        }
        if old.terminal != self.config.terminal {
            self.apply_terminal_change();
        }
        if old.ui != self.config.ui
            && let Some(renderer) = self.renderer.as_mut()
        {
            renderer.set_ui_theme(&self.config);
        }
        if old.ui.language != self.config.ui.language {
            self.refresh_language_ui();
        }
        if old.font != self.config.font || old.keybindings != self.config.keybindings {
            self.layout_dirty = true;
        }
        self.cursor_blink.reset(Instant::now());
        self.preferences_dirty = true;
        self.layout_dirty = true;
        self.search_dirty = true;
        self.agents_dirty = true;
        if let Some(window) = self.window.as_ref() {
            window.request_redraw();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{TestDir, test_app};
    use monkeyshell_vt::Rgb;

    fn write(path: &Path, text: &str) {
        std::fs::write(path, text).unwrap();
    }

    fn rename_into_place(path: &Path, text: &str) {
        let tmp = path.with_extension("swp");
        std::fs::write(&tmp, text).unwrap();
        std::fs::rename(&tmp, path).unwrap();
    }

    fn at(base: Instant, seconds: u64) -> Instant {
        base + Duration::from_secs(seconds)
    }

    #[test]
    fn a_change_is_reported_once_after_it_settles() {
        let dir = TestDir::new("reload_detect");
        let path = dir.config_path();
        write(&path, "font_size = 13\n");
        let mut watch = ConfigWatch::new(path.clone());
        let base = Instant::now();
        assert!(!watch.poll(at(base, 2)));
        write(&path, "font_size = 20.5\n");
        assert!(!watch.poll(at(base, 4)));
        assert!(watch.poll(at(base, 6)));
        assert!(!watch.poll(at(base, 8)));
        assert!(!watch.poll(at(base, 10)));
    }

    #[test]
    fn polling_is_throttled_to_about_once_a_second() {
        let dir = TestDir::new("reload_throttle");
        let path = dir.config_path();
        write(&path, "a = 1\n");
        let mut watch = ConfigWatch::new(path.clone());
        let base = Instant::now();
        assert!(!watch.poll(at(base, 2)));
        write(&path, "a = 22\n");
        assert!(!watch.poll(at(base, 2)));
        assert!(!watch.poll(base + Duration::from_millis(2500)));
        assert!(!watch.poll(at(base, 3)));
        assert!(watch.poll(at(base, 4)));
    }

    #[test]
    fn writes_the_app_just_made_are_ignored() {
        let dir = TestDir::new("reload_own");
        let path = dir.config_path();
        write(&path, "font_size = 13\n");
        let mut watch = ConfigWatch::new(path.clone());
        let base = Instant::now();
        Config::default().save(&path).unwrap();
        watch.mark_written();
        for step in 1..=5 {
            assert!(!watch.poll(at(base, step * 2)));
        }
        write(&path, "font_size = 30\n");
        assert!(!watch.poll(at(base, 12)));
        assert!(watch.poll(at(base, 14)));
    }

    #[test]
    fn an_editor_that_replaces_the_file_by_rename_is_noticed() {
        let dir = TestDir::new("reload_rename");
        let path = dir.config_path();
        write(&path, "font_size = 13\n");
        let mut watch = ConfigWatch::new(path.clone());
        let base = Instant::now();
        rename_into_place(&path, "font_size = 13\n");
        assert!(!watch.poll(at(base, 2)));
        assert!(watch.poll(at(base, 4)));
    }

    #[test]
    fn a_file_that_vanishes_for_an_instant_is_not_a_change() {
        let dir = TestDir::new("reload_vanish");
        let path = dir.config_path();
        write(&path, "font_size = 13\n");
        let mut watch = ConfigWatch::new(path.clone());
        let base = Instant::now();
        let kept = std::fs::read(&path).unwrap();
        let stamp_before = stamp_of(&path);
        std::fs::remove_file(&path).unwrap();
        assert!(!watch.poll(at(base, 2)));
        assert!(!watch.poll(at(base, 4)));
        std::fs::write(&path, kept).unwrap();
        let reappeared = stamp_of(&path);
        let changed = reappeared != stamp_before;
        assert!(!watch.poll(at(base, 6)));
        assert_eq!(watch.poll(at(base, 8)), changed);
    }

    #[test]
    fn a_file_created_after_startup_is_noticed() {
        let dir = TestDir::new("reload_created");
        let path = dir.config_path();
        let mut watch = ConfigWatch::new(path.clone());
        let base = Instant::now();
        assert!(!watch.poll(at(base, 2)));
        write(&path, "font_size = 15\n");
        assert!(!watch.poll(at(base, 4)));
        assert!(watch.poll(at(base, 6)));
    }

    #[test]
    fn a_half_written_file_is_not_loaded_until_it_stops_changing() {
        let dir = TestDir::new("reload_settle");
        let path = dir.config_path();
        write(&path, "font_size = 13\n");
        let mut watch = ConfigWatch::new(path.clone());
        let base = Instant::now();
        write(&path, "font_si");
        assert!(!watch.poll(at(base, 2)));
        write(&path, "font_size = 18\n");
        assert!(!watch.poll(at(base, 4)));
        assert!(watch.poll(at(base, 6)));
    }

    #[cfg(unix)]
    fn app_with_file(tag: &str, text: &str) -> crate::test_support::TestApp {
        let app = test_app(tag);
        write(&app.config_path, text);
        app
    }

    #[cfg(unix)]
    #[test]
    fn a_valid_reload_applies_fonts_colors_cursor_opacity_and_features() {
        let mut app = app_with_file(
            "reload_apply",
            "font_size = 19.5\n[colors]\nbackground = \"#101820\"\nforeground = \"#eeeeee\"\nbackground_opacity = 0.8\n[cursor]\nshape = \"bar\"\nblink = false\n[features]\npane_branch = false\n[terminal]\nscrollback_lines = 777\npaste_images = \"off\"\n[ui]\ntoasts = true\n",
        );
        assert!(app.reload_config_from_disk());
        assert_eq!(app.config.font_size, 19.5);
        assert_eq!(app.config.colors.background, Rgb { r: 0x10, g: 0x18, b: 0x20 });
        assert_eq!(app.config.colors.background_opacity, 0.8);
        assert!(!app.config.features.pane_branch);
        assert_eq!(app.config.terminal.scrollback_lines, 777);
        assert_eq!(app.config.terminal.paste_images, monkeyshell_config::PasteImages::Off);
        assert!(!app.config.appearance.cursor.blink);
        let pane = app.panes.values().next().unwrap();
        assert_eq!(pane.font_size, 19.5);
        assert!(!app.config_on_disk_invalid);
    }

    #[cfg(unix)]
    #[test]
    fn a_reload_applies_keybindings_ligatures_agents_assistant_and_profile() {
        let mut app = app_with_file(
            "reload_groups",
            "active_profile = \"night\"\n[font]\nligatures = false\n[keybindings]\nnew_tab = \"ctrl+shift+u\"\n[assistant]\nmodel = \"haiku\"\nconfirm_before_send = false\n[agents]\nlauncher = \"opencode\"\n",
        );
        assert!(app.reload_config_from_disk());
        assert_eq!(app.config.active_profile.as_deref(), Some("night"));
        assert!(!app.config.font.ligatures);
        assert_eq!(
            app.config.keybindings.get(monkeyshell_config::KeyAction::NewTab),
            &monkeyshell_config::KeyCombo::new(true, true, "u")
        );
        assert_eq!(app.config.assistant.model.as_deref(), Some("haiku"));
        assert!(!app.config.assistant.confirm_before_send);
        assert_eq!(app.config.agents.launcher, "opencode");
    }

    #[cfg(unix)]
    #[test]
    fn the_scrollbar_mode_applies_on_reload_and_an_unknown_value_means_auto() {
        let mut app = app_with_file("reload_scrollbar", "[terminal]\nscrollbar = \"never\"\n");
        assert!(app.reload_config_from_disk());
        assert_eq!(app.config.terminal.scrollbar, monkeyshell_config::ScrollbarMode::Never);
        write(&app.config_path, "[terminal]\nscrollbar = \"sometimes\"\n");
        assert!(app.reload_config_from_disk());
        assert_eq!(app.config.terminal.scrollbar, monkeyshell_config::ScrollbarMode::Auto);
    }

    #[cfg(unix)]
    #[test]
    fn the_language_switches_without_restart() {
        let mut app = app_with_file("reload_language", "[ui]\nlanguage = \"es\"\n");
        let before = monkeyshell_ui::i18n::language();
        assert!(app.reload_config_from_disk());
        assert_eq!(app.config.ui.language, monkeyshell_config::UiLanguage::Es);
        monkeyshell_ui::i18n::set_language(before);
    }

    #[cfg(unix)]
    #[test]
    fn an_invalid_file_keeps_the_previous_config_and_the_file_untouched() {
        let mut app = app_with_file("reload_invalid", "font_size = 22\n");
        assert!(app.reload_config_from_disk());
        assert_eq!(app.config.font_size, 22.0);
        let broken = "font_size = 40\n[colors]\nbackground = \"azul\"\n";
        write(&app.config_path, broken);
        assert!(app.reload_config_from_disk());
        assert_eq!(app.config.font_size, 22.0);
        assert!(app.config_on_disk_invalid);
        assert_eq!(std::fs::read_to_string(&app.config_path).unwrap(), broken);
        let mut backup = app.config_path.clone().into_os_string();
        backup.push(".broken");
        assert!(!PathBuf::from(backup).exists());
        let toast = app.toasts.queue.toasts().last().unwrap().clone();
        assert_eq!(toast.kind, ToastKind::Error);
        assert!(toast.body.unwrap().contains("colors.background"));
    }

    #[cfg(unix)]
    #[test]
    fn a_syntax_error_toast_names_the_line() {
        let mut app = app_with_file("reload_syntax", "font_size = 22\n");
        assert!(app.reload_config_from_disk());
        write(&app.config_path, "font_size = 22\n\n[colors\n");
        app.reload_config_from_disk();
        let body = app.toasts.queue.toasts().last().unwrap().body.clone().unwrap();
        assert!(body.contains('3'), "{body}");
        assert_eq!(app.config.font_size, 22.0);
    }

    #[cfg(unix)]
    #[test]
    fn saving_over_a_broken_file_backs_it_up_first() {
        let mut app = app_with_file("reload_backup", "font_size = 22\n");
        write(&app.config_path, "zzz = [\n");
        app.reload_config_from_disk();
        app.persist_config();
        let mut backup = app.config_path.clone().into_os_string();
        backup.push(".broken");
        assert_eq!(std::fs::read_to_string(PathBuf::from(backup)).unwrap(), "zzz = [\n");
        assert!(!app.config_on_disk_invalid);
        assert!(monkeyshell_config::check_file(&app.config_path).is_empty());
    }

    #[cfg(unix)]
    #[test]
    fn persisting_does_not_trigger_a_reload() {
        let mut app = test_app("reload_persist_quiet");
        app.persist_config();
        let base = Instant::now();
        for step in 1..=5 {
            assert!(!app.tick_config_reload(at(base, step * 2)));
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_reload_does_not_rewrite_the_file_and_so_cannot_loop() {
        let mut app = app_with_file("reload_no_loop", "font_size = 21\n");
        let base = Instant::now();
        assert!(!app.tick_config_reload(at(base, 2)));
        assert!(app.tick_config_reload(at(base, 4)));
        let after = std::fs::read_to_string(&app.config_path).unwrap();
        assert_eq!(after, "font_size = 21\n");
        for step in 3..=10 {
            assert!(!app.tick_config_reload(at(base, step * 2)));
        }
    }

    #[cfg(unix)]
    #[test]
    fn with_hot_reload_off_changes_are_ignored_until_the_file_turns_it_back_on() {
        let mut app = app_with_file("reload_switch", "[features]\nconfig_hot_reload = false\n");
        assert!(app.reload_config_from_disk());
        assert!(!app.config.features.config_hot_reload);
        write(&app.config_path, "font_size = 25\n[features]\nconfig_hot_reload = false\n");
        assert!(!app.reload_config_from_disk());
        assert_ne!(app.config.font_size, 25.0);
        write(&app.config_path, "font_size = 25\n");
        assert!(app.reload_config_from_disk());
        assert_eq!(app.config.font_size, 25.0);
        assert!(app.config.features.config_hot_reload);
    }

    #[cfg(unix)]
    #[test]
    fn a_missing_file_never_resets_the_running_config() {
        let mut app = app_with_file("reload_missing", "font_size = 24\n");
        assert!(app.reload_config_from_disk());
        std::fs::remove_file(&app.config_path).unwrap();
        assert!(!app.reload_config_from_disk());
        assert_eq!(app.config.font_size, 24.0);
    }
}
