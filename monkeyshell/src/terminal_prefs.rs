use std::ffi::OsString;
use std::path::PathBuf;

use monkeyshell_config::TerminalSettings;
use monkeyshell_pty::{expand_working_directory, find_executable};

pub fn validate(settings: &TerminalSettings) -> Vec<String> {
    let mut issues = Vec::new();
    let shell = settings.shell.trim();
    if !shell.is_empty() {
        let path_var = std::env::var_os("PATH");
        if find_executable(&OsString::from(shell), path_var.as_ref()).is_none() {
            issues.push(format!(
                "Shell \"{shell}\" was not found or is not executable; new panes will use $SHELL or /bin/sh and show a warning."
            ));
        }
    }
    let home = std::env::var_os("HOME").map(PathBuf::from);
    if let Some(dir) = expand_working_directory(&settings.working_directory, home.as_deref())
        && !dir.is_dir()
    {
        issues.push(format!(
            "Folder \"{}\" does not exist; new tabs will start in your home folder.",
            settings.working_directory.trim()
        ));
    }
    if settings.login_shell && !settings.command.trim().is_empty() {
        issues.push("Login shell is on: the command runs as `shell -c command` with a login argv0.".to_string());
    }
    issues
}

#[cfg(test)]
mod tests {
    use super::*;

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

    fn app_with(terminal: TerminalSettings) -> crate::app::App {
        let config = monkeyshell_config::Config { terminal, ..monkeyshell_config::Config::default() };
        crate::app::App::new(config, std::env::temp_dir().join("monkeyshell-test-terminal-prefs.toml"))
    }

    #[test]
    fn a_configured_working_directory_wins_for_new_panes() {
        let app = app_with(TerminalSettings { working_directory: "/tmp".into(), ..TerminalSettings::default() });
        assert_eq!(app.spawn_cwd(), Some(PathBuf::from("/tmp")));
    }

    #[test]
    fn without_a_configured_directory_the_focused_pane_cwd_is_inherited_when_known() {
        let mut app = app_with(TerminalSettings::default());
        assert_eq!(app.spawn_cwd(), None);
        let focused = app.tabs[app.active_tab].focused;
        app.panes.get_mut(&focused).unwrap().vt.feed(b"\x1b]7;file://localhost/var/tmp\x07");
        assert_eq!(app.spawn_cwd(), Some(PathBuf::from("/var/tmp")));
    }

    #[test]
    fn a_missing_configured_directory_still_yields_a_working_new_tab() {
        let mut app = app_with(TerminalSettings { working_directory: "/no/such/dir".into(), ..TerminalSettings::default() });
        let before = app.tabs.len();
        app.new_tab();
        assert_eq!(app.tabs.len(), before + 1);
    }

    #[test]
    fn changing_scrollback_in_preferences_reaches_every_live_pane() {
        let mut app = app_with(TerminalSettings::default());
        app.config.terminal.scrollback_lines = 123;
        app.config.terminal.word_chars = "_".into();
        app.apply_terminal_change();
        assert!(app.panes.values().all(|pane| pane.vt.scrollback_limit() == 123));
    }

    #[test]
    fn new_panes_start_with_the_configured_scrollback_limit() {
        let mut app = app_with(TerminalSettings { scrollback_lines: 0, ..TerminalSettings::default() });
        app.new_tab();
        assert!(app.panes.values().all(|pane| pane.vt.scrollback_limit() == 0));
    }

    fn exiting_app(action: monkeyshell_config::ExitAction) -> crate::app::App {
        app_with(TerminalSettings {
            shell: "/bin/sh".into(),
            command: "exit 3".into(),
            exit_action: action,
            ..TerminalSettings::default()
        })
    }

    fn reap_until(app: &mut crate::app::App, done: impl Fn(&crate::app::App) -> bool) -> bool {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(8);
        while std::time::Instant::now() < deadline {
            app.pump_pty();
            app.reap_exited_panes();
            if done(app) {
                return true;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        false
    }

    #[test]
    fn an_exited_shell_closes_the_pane_by_default() {
        let mut app = exiting_app(monkeyshell_config::ExitAction::Close);
        assert!(reap_until(&mut app, |app| app.tabs.is_empty()));
    }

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

    #[test]
    fn restart_loops_are_stopped_and_the_pane_ends_up_held() {
        let mut app = exiting_app(monkeyshell_config::ExitAction::Restart);
        assert!(reap_until(&mut app, |app| app.panes.values().any(|pane| pane.is_held())));
        assert_eq!(app.tabs.len(), 1);
    }
}
