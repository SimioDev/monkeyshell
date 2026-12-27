use std::ffi::OsString;

use monkeyshell_config::TerminalSettings;
use monkeyshell_pty::{expand_working_directory, find_executable};

pub fn validate(settings: &TerminalSettings) -> Vec<String> {
    let mut issues = Vec::new();
    let shell = settings.shell.trim();
    if !shell.is_empty() {
        let path_var = std::env::var_os("PATH");
        if find_executable(&OsString::from(shell), path_var.as_ref()).is_none() {
            issues.push(monkeyshell_ui::tr_args("prefs.shell_not_found", &[("shell", shell)]));
        }
    }
    let home = monkeyshell_platform::dirs::home_dir();
    if let Some(dir) = expand_working_directory(&settings.working_directory, home.as_deref())
        && !dir.is_dir()
    {
        issues.push(monkeyshell_ui::tr_args("prefs.folder_missing", &[("folder", settings.working_directory.trim())]));
    }
    if settings.login_shell && !settings.command.trim().is_empty() {
        issues.push(monkeyshell_ui::tr("prefs.login_shell_note").to_string());
    }
    issues
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn defaults_have_no_issues() {
        assert!(validate(&TerminalSettings::default()).is_empty());
    }

    #[test]
    fn a_missing_shell_and_folder_are_reported_with_clear_messages() {
        let settings = TerminalSettings {
            shell: "/no/such/shell".into(),
            working_directory: "/no/such/dir".into(),
            ..TerminalSettings::default()
        };
        let issues = validate(&settings);
        assert_eq!(issues.len(), 2);
        assert!(issues[0].contains("/no/such/shell"));
        assert!(issues[1].contains("/no/such/dir"));
    }

    #[cfg(unix)]
    #[test]
    fn existing_shell_and_folder_pass() {
        let settings = TerminalSettings {
            shell: "/bin/sh".into(),
            working_directory: "/tmp".into(),
            ..TerminalSettings::default()
        };
        assert!(validate(&settings).is_empty());
    }

    #[test]
    fn a_shell_found_on_path_passes() {
        let settings = TerminalSettings { shell: "sh".into(), ..TerminalSettings::default() };
        assert!(validate(&settings).is_empty());
    }

    #[cfg(unix)]
    fn app_with(terminal: TerminalSettings) -> crate::test_support::TestApp {
        let config = monkeyshell_config::Config { terminal, ..crate::test_support::test_config() };
        crate::test_support::test_app_with("terminal-prefs", config)
    }

    #[cfg(unix)]
    #[test]
    fn a_configured_working_directory_wins_for_new_panes() {
        let app = app_with(TerminalSettings { working_directory: "/tmp".into(), ..TerminalSettings::default() });
        assert_eq!(app.spawn_cwd(), Some(PathBuf::from("/tmp")));
    }

    #[cfg(unix)]
    #[test]
    fn without_a_configured_directory_the_focused_pane_cwd_is_inherited_when_known() {
        let mut app = app_with(TerminalSettings::default());
        assert_eq!(app.spawn_cwd(), None);
        let focused = app.tabs[app.active_tab].focused;
        app.panes.get_mut(&focused).unwrap().vt.feed(b"\x1b]7;file://localhost/var/tmp\x07");
        assert_eq!(app.spawn_cwd(), Some(PathBuf::from("/var/tmp")));
    }

    #[cfg(unix)]
    #[test]
    fn a_missing_configured_directory_still_yields_a_working_new_tab() {
        let mut app = app_with(TerminalSettings { working_directory: "/no/such/dir".into(), ..TerminalSettings::default() });
        let before = app.tabs.len();
        app.new_tab();
        assert_eq!(app.tabs.len(), before + 1);
    }

    #[cfg(unix)]
    #[test]
    fn changing_scrollback_in_preferences_reaches_every_live_pane() {
        let mut app = app_with(TerminalSettings::default());
        app.config.terminal.scrollback_lines = 123;
        app.config.terminal.word_chars = "_".into();
        app.apply_terminal_change();
        assert!(app.panes.values().all(|pane| pane.vt.scrollback_limit() == 123));
    }

    #[cfg(unix)]
    #[test]
    fn new_panes_start_with_the_configured_scrollback_limit() {
        let mut app = app_with(TerminalSettings { scrollback_lines: 0, ..TerminalSettings::default() });
        app.new_tab();
        assert!(app.panes.values().all(|pane| pane.vt.scrollback_limit() == 0));
    }

    #[cfg(unix)]
    fn exiting_app(action: monkeyshell_config::ExitAction) -> crate::test_support::TestApp {
        app_with(TerminalSettings {
            shell: "/bin/sh".into(),
            command: "exit 3".into(),
            exit_action: action,
            ..TerminalSettings::default()
        })
    }

    fn reap_until(app: &mut crate::app::App, done: impl Fn(&crate::app::App) -> bool) -> bool {
        crate::test_support::wait_until(crate::test_support::test_timeout(), || {
            app.pump_pty();
            app.reap_exited_panes();
            done(app)
        })
    }

    #[cfg(unix)]
    #[test]
    fn an_exited_shell_closes_the_pane_by_default() {
        let mut app = exiting_app(monkeyshell_config::ExitAction::Close);
        assert!(reap_until(&mut app, |app| app.tabs.is_empty()));
    }

    #[cfg(unix)]
    #[test]
    fn hold_keeps_the_tab_alive_with_the_exit_code() {
        let mut app = exiting_app(monkeyshell_config::ExitAction::Hold);
        assert!(reap_until(&mut app, |app| app.panes.values().any(|pane| pane.is_held())));
        assert_eq!(app.tabs.len(), 1);
        let pane = app.panes.values().next().unwrap();
        assert_eq!(pane.exit_code, Some(3));
        let text: String = (0..24).flat_map(|r| (0..80).map(move |c| (r, c))).map(|(r, c)| pane.vt.cell(r, c).c).collect();
        assert!(text.contains("Process exited with code 3, press Enter to close"));
    }

    #[cfg(unix)]
    #[test]
    fn restart_loops_are_stopped_and_the_pane_ends_up_held() {
        let mut app = exiting_app(monkeyshell_config::ExitAction::Restart);
        assert!(reap_until(&mut app, |app| app.panes.values().any(|pane| pane.is_held())));
        assert_eq!(app.tabs.len(), 1);
    }

    #[cfg(unix)]
    fn busy_app(confirm: bool, tag: &str) -> crate::test_support::TestApp {
        let mut config = crate::test_support::test_config();
        config.terminal.confirm_close_running = confirm;
        let mut app = crate::test_support::test_app_with(tag, config);
        app.new_tab();
        crate::test_support::start_foreground_job(&mut app, 1);
        app
    }

    #[cfg(unix)]
    #[test]
    fn closing_asks_by_default_for_pane_tab_other_tabs_and_window() {
        let mut app = busy_app(true, "close-ask-default");
        app.request_close_tab(1);
        assert_eq!(app.pending_close, Some(crate::app::CloseRequest::Tab(1)));
        app.cancel_pending_close();
        app.request_close_other_tabs(0);
        assert_eq!(app.pending_close, Some(crate::app::CloseRequest::OtherTabs(0)));
        app.cancel_pending_close();
        app.request_quit();
        assert_eq!(app.pending_close, Some(crate::app::CloseRequest::Window));
        app.cancel_pending_close();
        app.active_tab = 1;
        app.request_close_focused_pane();
        assert!(matches!(app.pending_close, Some(crate::app::CloseRequest::Pane(_))));
    }

    #[cfg(unix)]
    #[test]
    fn with_confirmation_off_a_busy_tab_closes_without_a_dialog() {
        let mut app = busy_app(false, "close-noask-tab");
        app.request_close_tab(1);
        assert_eq!(app.pending_close, None);
        assert_eq!(app.tabs.len(), 1);
    }

    #[cfg(unix)]
    #[test]
    fn with_confirmation_off_closing_other_tabs_and_quitting_skip_the_dialog() {
        let mut app = busy_app(false, "close-noask-others");
        app.request_close_other_tabs(0);
        assert_eq!(app.pending_close, None);
        assert_eq!(app.tabs.len(), 1);
        let mut app = busy_app(false, "close-noask-quit");
        app.request_quit();
        assert_eq!(app.pending_close, None);
        assert!(app.quit_requested);
    }

    #[cfg(unix)]
    #[test]
    fn with_confirmation_off_a_busy_pane_closes_without_a_dialog() {
        let mut app = busy_app(false, "close-noask-pane");
        app.active_tab = 1;
        app.request_close_focused_pane();
        assert_eq!(app.pending_close, None);
        assert_eq!(app.tabs.len(), 1);
    }

    #[cfg(unix)]
    #[test]
    fn confirming_with_dont_ask_again_persists_the_setting() {
        let mut app = busy_app(true, "close-dontask-confirm");
        app.request_close_tab(1);
        app.close_dont_ask_again = true;
        app.confirm_pending_close();
        assert_eq!(app.tabs.len(), 1);
        assert!(!app.config.terminal.confirm_close_running);
        assert!(!app.close_dont_ask_again);
        let saved = monkeyshell_config::Config::load_or_default(&app.config_path);
        assert!(!saved.terminal.confirm_close_running);
    }

    #[cfg(unix)]
    #[test]
    fn confirming_without_the_checkbox_keeps_asking_and_saves_nothing() {
        let mut app = busy_app(true, "close-confirm-plain");
        app.request_close_tab(1);
        app.confirm_pending_close();
        assert!(app.config.terminal.confirm_close_running);
        assert!(!app.config_path.exists());
    }

    #[cfg(unix)]
    #[test]
    fn cancelling_with_the_checkbox_marked_saves_nothing_and_resets_it() {
        let mut app = busy_app(true, "close-dontask-cancel");
        app.request_close_tab(1);
        app.close_dont_ask_again = true;
        app.cancel_pending_close();
        assert!(app.config.terminal.confirm_close_running);
        assert!(!app.close_dont_ask_again);
        assert!(!app.config_path.exists());
        app.request_close_tab(1);
        assert!(!app.close_dont_ask_again);
    }

    #[cfg(unix)]
    fn sloppy_app(tag: &str, mode: monkeyshell_config::FocusMode) -> crate::test_support::TestApp {
        let mut app = app_with(TerminalSettings { focus: mode, ..TerminalSettings::default() });
        let _ = tag;
        app.split_focused(crate::layout::Orientation::Vertical);
        app
    }

    fn other_pane_point(app: &crate::app::App) -> (f64, f64, crate::layout::PaneId) {
        let focused = app.tabs[0].focused;
        let rects = app.pane_rects_for_active_tab(800.0, 600.0);
        let (id, rect) = rects.iter().find(|(id, _)| **id != focused).unwrap();
        let center = rect.center();
        (center.0 as f64, center.1 as f64, *id)
    }

    #[cfg(unix)]
    #[test]
    fn hovering_another_pane_moves_the_focus_only_in_sloppy_mode() {
        let mut app = sloppy_app("sloppy-on", monkeyshell_config::FocusMode::Sloppy);
        let (x, y, other) = other_pane_point(&app);
        app.sloppy_focus_at_with_size(x, y, 800.0, 600.0);
        assert_eq!(app.tabs[0].focused, other);

        let mut app = sloppy_app("click", monkeyshell_config::FocusMode::Click);
        let before = app.tabs[0].focused;
        let (x, y, _) = other_pane_point(&app);
        app.sloppy_focus_at_with_size(x, y, 800.0, 600.0);
        assert_eq!(app.tabs[0].focused, before);
    }

    #[cfg(unix)]
    #[test]
    fn sloppy_focus_does_not_steal_while_dragging_zoomed_or_under_an_overlay() {
        let mut app = sloppy_app("blockers", monkeyshell_config::FocusMode::Sloppy);
        let before = app.tabs[0].focused;
        let (x, y, _) = other_pane_point(&app);

        app.panes.get_mut(&before).unwrap().mouse_button_down = true;
        app.sloppy_focus_at_with_size(x, y, 800.0, 600.0);
        assert_eq!(app.tabs[0].focused, before);
        app.panes.get_mut(&before).unwrap().mouse_button_down = false;

        app.palette_open = true;
        app.sloppy_focus_at_with_size(x, y, 800.0, 600.0);
        assert_eq!(app.tabs[0].focused, before);
        app.palette_open = false;

        app.preferences_open = true;
        app.sloppy_focus_at_with_size(x, y, 800.0, 600.0);
        assert_eq!(app.tabs[0].focused, before);
        app.preferences_open = false;

        app.tabs[0].zoomed = Some(before);
        app.sloppy_focus_at_with_size(x, y, 800.0, 600.0);
        assert_eq!(app.tabs[0].focused, before);
    }
}
