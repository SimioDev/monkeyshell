use super::*;
use app::AssistantStatus;
use monkeyshell_panel::{AssistantRun, CommandSpec};
use crate::plugin_shortcuts::{
    ShortcutCandidate, ShortcutNote, ShortcutResolution, parse_plugin_shortcut, resolve_plugin_shortcuts,
};
use monkeyshell_plugin::{Input, Output};

pub(crate) const PLUGIN_MAX_OUTPUT_BYTES: usize = 1024 * 1024;

fn non_blank(text: String) -> Option<String> {
    (!text.trim().is_empty()).then_some(text)
}

pub(crate) fn plugin_input_for(pane: &Pane, input: Input) -> Option<String> {
    match input {
        Input::None => Some(String::new()),
        Input::Selection => pane.vt.selected_text().and_then(non_blank),
        Input::LastBlock => pane
            .vt
            .blocks()
            .iter()
            .rev()
            .find(|block| block.end_line.is_some())
            .and_then(|block| pane.vt.block_text(block.start_line))
            .and_then(non_blank),
        Input::Screen => non_blank(pane.vt.recent_text(Some(60))),
    }
}

fn missing_input_message(input: Input) -> &'static str {
    match input {
        Input::Selection => monkeyshell_ui::tr("plugin.missing_selection"),
        Input::LastBlock => monkeyshell_ui::tr("plugin.missing_last_block"),
        Input::Screen => monkeyshell_ui::tr("plugin.missing_screen"),
        Input::None => "",
    }
}

pub(crate) fn resolve_shortcuts(
    plugins: &[monkeyshell_plugin::Installed],
    keybindings: &monkeyshell_config::Keybindings,
) -> ShortcutResolution {
    let candidates: Vec<ShortcutCandidate> = plugins
        .iter()
        .filter(|plugin| plugin.enabled)
        .flat_map(|plugin| {
            plugin.manifest.actions.iter().map(|action| ShortcutCandidate {
                plugin_id: plugin.manifest.id.clone(),
                action_id: action.id.clone(),
                shortcut: action.shortcut.clone(),
            })
        })
        .collect();
    let owners: Vec<(String, KeyCombo)> = keybindings
        .iter()
        .map(|(action, combo)| (crate::palette::action_label(action), combo.clone()))
        .collect();
    resolve_plugin_shortcuts(&candidates, &owners)
}

pub(crate) fn shortcut_status_line(
    resolution: &ShortcutResolution,
    plugin: &monkeyshell_plugin::Installed,
    action: &monkeyshell_plugin::Action,
) -> Option<String> {
    let raw = action.shortcut.as_deref()?;
    if let Err(reason) = parse_plugin_shortcut(raw) {
        return Some(ShortcutNote::Invalid(reason).describe());
    }
    if !plugin.enabled {
        return Some(monkeyshell_ui::tr_args("plugin.shortcut_inactive", &[("shortcut", raw)]));
    }
    match resolution.note_of(&plugin.manifest.id, &action.id) {
        Some(note) => Some(note.describe()),
        None => Some(monkeyshell_ui::tr_args("plugin.shortcut", &[("shortcut", &resolution.shortcut_of(&plugin.manifest.id, &action.id)?)])),
    }
}

impl App {
    pub(crate) fn resolve_shortcuts_for(&self, plugins: &[monkeyshell_plugin::Installed]) -> ShortcutResolution {
        resolve_shortcuts(plugins, &self.config.keybindings)
    }

    pub(crate) fn plugin_shortcuts(&self) -> ShortcutResolution {
        self.resolve_shortcuts_for(&self.plugin_store.list())
    }

    pub(crate) fn plugin_menu_entries(&self) -> Vec<PluginEntry> {
        let plugins = self.plugin_store.list();
        let shortcuts = self.resolve_shortcuts_for(&plugins);
        plugins
            .into_iter()
            .filter(|plugin| plugin.enabled)
            .flat_map(|plugin| {
                let plugin_id = plugin.manifest.id.clone();
                let shortcuts = shortcuts.clone();
                plugin.manifest.actions.into_iter().map(move |action| {
                    let shortcut = shortcuts.shortcut_of(&plugin_id, &action.id);
                    PluginEntry::new(action.label, shortcut, plugin_id.clone(), action.id)
                })
            })
            .collect()
    }

    pub(crate) fn plugin_shortcuts_blocked(&self) -> bool {
        self.another_modal_is_open() || self.palette_open || self.context_menu.is_some()
    }

    pub(crate) fn handle_plugin_shortcut(&mut self, key: &Key) -> bool {
        if self.plugin_shortcuts_blocked()
            || self.modifiers.alt_key()
            || self.modifiers.super_key()
            || !self.modifiers.control_key()
            || !self.modifiers.shift_key()
        {
            return false;
        }
        let Some(combo) = key_combo_from_event(self.modifiers, key) else {
            return false;
        };
        let Some((plugin_id, action_id)) = self.plugin_shortcuts().bindings.get(&combo).cloned() else {
            return false;
        };
        self.run_plugin_action(&plugin_id, &action_id);
        true
    }

    pub(crate) fn retry_ask(&mut self) {
        match self.plugin_retry.clone() {
            Some((plugin_id, action_id)) => self.run_plugin_action(&plugin_id, &action_id),
            None => self.ask_assistant(),
        }
    }

    fn show_plugin_failure(&mut self, title: &str, message: &str) {
        self.assistant_open = true;
        self.assistant_dirty = true;
        self.assistant_title = title.to_string();
        self.reset_assistant_stats();
        self.assistant_text.clear();
        self.assistant_status = Some(AssistantStatus::Failed(message.to_string()));
    }

    pub(crate) fn run_plugin_action(&mut self, plugin_id: &str, action_id: &str) {
        self.context_menu = None;
        self.context_menu_dirty = true;
        let Some(plugin) = self
            .plugin_store
            .list()
            .into_iter()
            .find(|plugin| plugin.enabled && plugin.manifest.id == plugin_id)
        else {
            return;
        };
        let Some(action) = plugin.manifest.actions.iter().find(|action| action.id == action_id).cloned() else {
            return;
        };
        let Some(pane_id) = self.tabs.get(self.active_tab).map(|tab| tab.focused) else {
            return;
        };
        self.plugin_retry = Some((plugin_id.to_string(), action_id.to_string()));
        let input = self.panes.get(&pane_id).and_then(|pane| plugin_input_for(pane, action.input));
        let Some(input) = input else {
            self.show_plugin_failure(&action.label, missing_input_message(action.input));
            return;
        };
        if let Some(run) = self.assistant_run.take() {
            run.cancel();
        }
        let Some((program, args)) = action.command.split_first() else {
            return;
        };
        let spec = CommandSpec {
            program: program.clone(),
            args: args.to_vec(),
            stdin: (action.input != Input::None).then_some(input),
            cwd: Some(plugin.dir.clone()),
            env: vec![
                ("MONKEYSHELL_INPUT_KIND".to_string(), action.input.as_str().to_string()),
                ("MONKEYSHELL_PLUGIN_ID".to_string(), plugin.manifest.id.clone()),
            ],
            clean_env: true,
            timeout: Some(std::time::Duration::from_secs(u64::from(action.timeout_secs_or_default()))),
            max_output: Some(PLUGIN_MAX_OUTPUT_BYTES),
        };
        self.assistant_text.clear();
        self.reset_assistant_stats();
        self.assistant_title = action.label.clone();
        self.assistant_run = Some(AssistantRun::start_command(spec));
        self.assistant_status = Some(AssistantStatus::Running);
        self.plugin_target = Some((action.output, pane_id));
        self.assistant_open = action.output == Output::Panel;
        self.assistant_dirty = true;
    }

    pub(crate) fn deliver_plugin_output(&mut self) {
        let Some((output, pane_id)) = self.plugin_target.take() else {
            return;
        };
        let text = self.assistant_text.trim_end_matches(['\n', '\r']).to_string();
        match output {
            Output::Clipboard => copy_to_clipboard(&mut self.clipboard, &text),
            Output::Paste => {
                if let Some(pane) = self.panes.get_mut(&pane_id) {
                    let payload = paste_payload(pane.vt.bracketed_paste_active(), &text);
                    pane.queue_write(&payload);
                }
            }
            Output::Panel | Output::None => {}
        }
    }

    pub(crate) fn import_plugin(&mut self, path: &std::path::Path) {
        self.cancel_pending_plugin();
        let result = if path.is_dir() {
            self.plugin_store.install_from_dir(path)
        } else {
            self.plugin_store.install_from_archive(path)
        };
        match result {
            Ok(manifest) => {
                self.plugin_message = None;
                self.plugin_pending = Some(manifest);
            }
            Err(err) => self.plugin_message = Some(err.to_string()),
        }
        self.preferences_section = PreferencesSection::Plugins;
        self.open_preferences();
    }

    pub(crate) fn confirm_pending_plugin(&mut self) {
        let Some(manifest) = self.plugin_pending.take() else {
            return;
        };
        self.plugin_message = Some(match self.plugin_store.confirm(&manifest.id) {
            Ok(()) => monkeyshell_ui::tr_args("plugin.installed", &[("name", &manifest.name)]),
            Err(err) => err.to_string(),
        });
        self.preferences_dirty = true;
    }

    pub(crate) fn cancel_pending_plugin(&mut self) {
        if let Some(manifest) = self.plugin_pending.take() {
            let _ = self.plugin_store.remove(&manifest.id);
            self.plugin_message = Some(monkeyshell_ui::tr_args("plugin.import_cancelled", &[("name", &manifest.name)]));
            self.preferences_dirty = true;
        }
    }

    pub(crate) fn set_plugin_enabled(&mut self, id: &str, enabled: bool) {
        if let Err(err) = self.plugin_store.set_enabled(id, enabled) {
            self.plugin_message = Some(err.to_string());
        }
        self.preferences_dirty = true;
    }

    pub(crate) fn remove_plugin(&mut self, id: &str) {
        self.plugin_message = Some(match self.plugin_store.remove(id) {
            Ok(()) => monkeyshell_ui::tr_args("plugin.removed", &[("id", id)]),
            Err(err) => err.to_string(),
        });
        self.preferences_dirty = true;
    }

    pub(crate) fn export_plugin(&mut self, id: &str, destination: &str) {
        let trimmed = destination.trim();
        let target = if trimmed.is_empty() {
            monkeyshell_platform::dirs::home_dir()
                .unwrap_or_default()
                .join(format!("{id}.mcplugin"))
        } else {
            PathBuf::from(trimmed)
        };
        self.plugin_message = Some(match self.plugin_store.export(id, &target) {
            Ok(()) => monkeyshell_ui::tr_args("plugin.exported", &[("path", &target.display().to_string())]),
            Err(err) => err.to_string(),
        });
        self.preferences_dirty = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(unix)]
    use std::os::unix::fs::PermissionsExt;


    #[cfg(unix)]
    fn app_with_store(tag: &str) -> (crate::test_support::TestApp, PathBuf) {
        let app = crate::test_support::test_app(tag);
        let root = app.dir().path().to_path_buf();
        (app, root)
    }

    #[cfg(unix)]
    fn write_plugin(dir: &std::path::Path, input: &str, output: &str, script: &str) {
        write_plugin_with_shortcut(dir, None, input, output, script);
    }

    #[cfg(unix)]
    fn write_plugin_with_shortcut(dir: &std::path::Path, shortcut: Option<&str>, input: &str, output: &str, script: &str) {
        std::fs::create_dir_all(dir).unwrap();
        let shortcut_line = shortcut.map(|value| format!("shortcut = \"{value}\"\n")).unwrap_or_default();
        std::fs::write(
            dir.join("plugin.toml"),
            format!(
                "id = \"demo\"\nname = \"Demo\"\nversion = \"1.0.0\"\npermissions = [\"read_selection\", \"read_last_block\", \"read_screen\", \"write_clipboard\", \"paste_to_pane\"]\n\n[[actions]]\nid = \"go\"\nlabel = \"Shout\"\ncommand = [\"./run.sh\"]\ninput = \"{input}\"\noutput = \"{output}\"\n{shortcut_line}"
            ),
        )
        .unwrap();
        let script_path = dir.join("run.sh");
        std::fs::write(&script_path, format!("#!/bin/sh\n{script}\n")).unwrap();
        std::fs::set_permissions(&script_path, std::fs::Permissions::from_mode(0o755)).unwrap();
    }

    fn wait_for_run(app: &mut App) {
        crate::test_support::wait_until(crate::test_support::test_timeout(), || {
            app.poll_assistant();
            app.assistant_run.is_none()
        });
        assert!(app.assistant_run.is_none(), "the plugin run never finished");
    }

    #[cfg(unix)]
    fn install_with_shortcut(app: &mut App, root: &std::path::Path, shortcut: &str, input: &str, output: &str, script: &str) {
        let src = root.join("src-plugin");
        write_plugin_with_shortcut(&src, Some(shortcut), input, output, script);
        app.import_plugin(&src);
        assert!(app.plugin_pending.is_some(), "{:?}", app.plugin_message);
        app.confirm_pending_plugin();
        app.close_preferences();
    }

    fn press(app: &mut App, ctrl: bool, shift: bool, key: &str) -> bool {
        let mut state = ModifiersState::empty();
        state.set(ModifiersState::CONTROL, ctrl);
        state.set(ModifiersState::SHIFT, shift);
        app.modifiers = state;
        app.handle_plugin_shortcut(&Key::Character(key.into()))
    }

    #[cfg(unix)]
    fn install_enabled(app: &mut App, root: &std::path::Path, input: &str, output: &str, script: &str) {
        let src = root.join("src-plugin");
        write_plugin(&src, input, output, script);
        app.import_plugin(&src);
        assert!(app.plugin_pending.is_some(), "{:?}", app.plugin_message);
        app.confirm_pending_plugin();
    }

    #[cfg(unix)]
    #[test]
    fn an_imported_plugin_is_inert_until_the_user_confirms_it() {
        let (mut app, root) = app_with_store("inert");
        let src = root.join("src-plugin");
        write_plugin(&src, "none", "panel", "echo hi");

        app.import_plugin(&src);

        assert_eq!(app.plugin_pending.as_ref().map(|m| m.id.as_str()), Some("demo"));
        assert!(app.plugin_menu_entries().is_empty(), "an unconfirmed plugin must not reach the menu");
        app.run_plugin_action("demo", "go");
        assert!(app.assistant_run.is_none(), "an unconfirmed plugin must never run");

        app.confirm_pending_plugin();
        assert!(app.plugin_pending.is_none());
        let entries = app.plugin_menu_entries();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].label, "Shout");
    }

    #[cfg(unix)]
    #[test]
    fn cancelling_the_confirmation_removes_the_imported_plugin() {
        let (mut app, root) = app_with_store("cancel");
        let src = root.join("src-plugin");
        write_plugin(&src, "none", "panel", "echo hi");
        app.import_plugin(&src);

        app.cancel_pending_plugin();

        assert!(app.plugin_pending.is_none());
        assert!(app.plugin_store.list().is_empty());
    }

    #[cfg(unix)]
    #[test]
    fn a_broken_import_shows_a_message_and_installs_nothing() {
        let (mut app, root) = app_with_store("broken");
        let junk = root.join("junk.mcplugin");
        std::fs::write(&junk, b"not a zip").unwrap();

        app.import_plugin(&junk);

        assert!(app.plugin_pending.is_none());
        assert!(app.plugin_message.as_deref().is_some_and(|m| !m.is_empty()));
        assert!(app.plugin_store.list().is_empty());
    }

    #[cfg(unix)]
    #[test]
    fn running_an_action_feeds_it_the_selection_and_streams_the_output_into_the_panel() {
        let (mut app, root) = app_with_store("panel");
        install_enabled(&mut app, &root, "selection", "panel", "tr a-z A-Z");
        let pane_id = app.tabs[0].focused;
        let pane = app.panes.get_mut(&pane_id).unwrap();
        pane.vt.feed(b"hello plugin");
        pane.vt.select_all();

        app.run_plugin_action("demo", "go");
        assert!(app.assistant_open);
        assert_eq!(app.assistant_title, "Shout");
        wait_for_run(&mut app);

        assert_eq!(app.assistant_status, Some(AssistantStatus::Done));
        assert!(app.assistant_text.contains("HELLO PLUGIN"), "{}", app.assistant_text);
    }

    #[cfg(unix)]
    #[test]
    fn an_action_that_needs_a_selection_explains_what_to_do_instead_of_running() {
        let (mut app, root) = app_with_store("noselection");
        install_enabled(&mut app, &root, "selection", "panel", "cat");

        app.run_plugin_action("demo", "go");

        assert!(app.assistant_run.is_none());
        match &app.assistant_status {
            Some(AssistantStatus::Failed(message)) => assert!(message.contains("Select some text"), "{message}"),
            other => panic!("expected an explanation, got {other:?}"),
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_failing_command_surfaces_its_error_even_when_the_output_is_not_a_panel() {
        let (mut app, root) = app_with_store("failing");
        install_enabled(&mut app, &root, "none", "clipboard", "echo boom >&2; exit 3");

        app.run_plugin_action("demo", "go");
        assert!(!app.assistant_open, "a clipboard action stays quiet while it runs");
        wait_for_run(&mut app);

        assert!(app.assistant_open, "a failure must always be shown");
        assert!(matches!(&app.assistant_status, Some(AssistantStatus::Failed(m)) if m.contains("boom")));
    }

    #[cfg(unix)]
    #[test]
    fn retry_after_a_plugin_failure_runs_that_plugin_again_with_its_name_as_title() {
        let (mut app, root) = app_with_store("retry");
        install_enabled(&mut app, &root, "none", "panel", "echo x >> ../count; exit 3");
        let count_path = app.plugin_store.list()[0].dir.join("../count");

        app.run_plugin_action("demo", "go");
        wait_for_run(&mut app);
        let Some(AssistantStatus::Failed(message)) = app.assistant_status.clone() else {
            panic!("expected a failure, got {:?}", app.assistant_status);
        };
        assert_eq!(message, "@code:command_failed");
        let plugin = app.plugin_retry.as_ref().map(|_| app.assistant_title.as_str());
        let (title, body, settings) = monkeyshell_ui::ask::failure_copy(&message, "a", "b", plugin);
        assert_eq!(title, "Shout");
        assert!(body.contains("This plugin could not complete the task."), "{body}");
        assert!(!settings);

        app.retry_ask();
        assert_eq!(app.assistant_status, Some(AssistantStatus::Running));
        wait_for_run(&mut app);
        assert_eq!(std::fs::read_to_string(count_path).unwrap().lines().count(), 2);

        app.close_assistant_panel();
        assert_eq!(app.plugin_retry, None);
    }

    #[test]
    fn the_codes_the_panel_crate_emits_are_all_translated_by_the_ui() {
        use monkeyshell_ui::ask::failure_detail;
        assert_eq!(failure_detail(monkeyshell_panel::FAILURE_CLAUDE_ERROR), "The agent reported an error.");
        assert_eq!(failure_detail(&monkeyshell_panel::failure_timeout(7)), "Stopped: it ran longer than 7 s");
        assert_eq!(failure_detail(&monkeyshell_panel::failure_output_cap(99)), "Stopped: the output went over 99 bytes");
    }

    #[cfg(unix)]
    #[test]
    fn a_disabled_plugin_neither_shows_in_the_menu_nor_runs() {
        let (mut app, root) = app_with_store("disabled");
        install_enabled(&mut app, &root, "none", "panel", "echo ran");
        app.set_plugin_enabled("demo", false);

        assert!(app.plugin_menu_entries().is_empty());
        app.run_plugin_action("demo", "go");
        assert!(app.assistant_run.is_none());

        app.set_plugin_enabled("demo", true);
        assert_eq!(app.plugin_menu_entries().len(), 1);
    }

    #[cfg(unix)]
    #[test]
    fn export_then_import_through_the_app_round_trips_a_plugin() {
        let (mut alice, alice_root) = app_with_store("alice");
        install_enabled(&mut alice, &alice_root, "none", "panel", "echo shared");
        let package = alice_root.join("demo.mcplugin");
        alice.export_plugin("demo", &package.to_string_lossy());
        assert!(package.is_file(), "{:?}", alice.plugin_message);

        let (mut bob, _bob_root) = app_with_store("bob");
        bob.import_plugin(&package);
        assert_eq!(bob.plugin_pending.as_ref().map(|m| m.id.as_str()), Some("demo"));
        assert!(bob.plugin_menu_entries().is_empty());
        bob.confirm_pending_plugin();
        assert_eq!(bob.plugin_menu_entries().len(), 1);
    }

    #[cfg(unix)]
    #[test]
    fn removing_a_plugin_drops_it_from_the_menu() {
        let (mut app, root) = app_with_store("remove");
        install_enabled(&mut app, &root, "none", "panel", "echo x");
        app.remove_plugin("demo");
        assert!(app.plugin_menu_entries().is_empty());
        assert!(app.plugin_store.list().is_empty());
    }

    #[cfg(unix)]
    #[test]
    fn a_shortcut_runs_the_plugin_action_and_streams_its_output() {
        let (mut app, root) = app_with_store("shortcut-run");
        install_with_shortcut(&mut app, &root, "ctrl+shift+m", "selection", "panel", "tr a-z A-Z");
        let pane_id = app.tabs[0].focused;
        let pane = app.panes.get_mut(&pane_id).unwrap();
        pane.vt.feed(b"via shortcut");
        pane.vt.select_all();

        assert!(press(&mut app, true, true, "M"));
        wait_for_run(&mut app);

        assert_eq!(app.assistant_title, "Shout");
        assert!(app.assistant_text.contains("VIA SHORTCUT"), "{}", app.assistant_text);
    }

    #[cfg(unix)]
    #[test]
    fn a_shortcut_whose_input_is_missing_explains_itself_and_still_swallows_the_key() {
        let (mut app, root) = app_with_store("shortcut-noinput");
        install_with_shortcut(&mut app, &root, "ctrl+shift+m", "selection", "panel", "cat");

        assert!(press(&mut app, true, true, "m"));

        assert!(app.assistant_run.is_none());
        assert!(matches!(&app.assistant_status, Some(AssistantStatus::Failed(m)) if m.contains("Select some text")));
    }

    #[cfg(unix)]
    #[test]
    fn keys_without_a_matching_plugin_shortcut_go_to_the_terminal() {
        let (mut app, root) = app_with_store("shortcut-miss");
        install_with_shortcut(&mut app, &root, "ctrl+shift+m", "none", "panel", "echo hi");

        assert!(!press(&mut app, true, true, "q"));
        assert!(!press(&mut app, true, false, "m"));
        assert!(!press(&mut app, false, true, "m"));
        assert!(!press(&mut app, false, false, "m"));
        assert!(app.assistant_run.is_none());

        app.modifiers = ModifiersState::CONTROL | ModifiersState::SHIFT | ModifiersState::ALT;
        assert!(!app.handle_plugin_shortcut(&Key::Character("m".into())));
        assert!(app.assistant_run.is_none());
    }

    #[cfg(unix)]
    #[test]
    fn a_disabled_plugin_shortcut_passes_through() {
        let (mut app, root) = app_with_store("shortcut-disabled");
        install_with_shortcut(&mut app, &root, "ctrl+shift+m", "none", "panel", "echo hi");
        app.set_plugin_enabled("demo", false);

        assert!(!press(&mut app, true, true, "m"));
        assert!(app.assistant_run.is_none());

        app.set_plugin_enabled("demo", true);
        assert!(press(&mut app, true, true, "m"));
    }

    #[cfg(unix)]
    #[test]
    fn a_freshly_installed_unconfirmed_plugin_never_has_an_active_shortcut() {
        let (mut app, root) = app_with_store("shortcut-unconfirmed");
        let src = root.join("src-plugin");
        write_plugin_with_shortcut(&src, Some("ctrl+shift+m"), "none", "panel", "echo hi");

        app.import_plugin(&src);

        assert!(app.plugin_pending.is_some());
        assert!(app.plugin_shortcuts().bindings.is_empty());
        assert!(!press(&mut app, true, true, "m"));
        assert!(app.assistant_run.is_none());
        assert!(app.plugin_menu_entries().is_empty());
    }

    #[cfg(unix)]
    #[test]
    fn a_modified_plugin_loses_its_shortcut_until_reconfirmed() {
        let (mut app, root) = app_with_store("shortcut-tampered");
        install_with_shortcut(&mut app, &root, "ctrl+shift+m", "none", "panel", "echo hi");
        assert!(!app.plugin_shortcuts().bindings.is_empty());

        let script = app.plugin_store.root().join("demo").join("run.sh");
        std::fs::write(&script, "#!/bin/sh\necho tampered\n").unwrap();

        assert!(app.plugin_shortcuts().bindings.is_empty());
        assert!(!press(&mut app, true, true, "m"));
        assert!(app.assistant_run.is_none());
    }

    #[cfg(unix)]
    #[test]
    fn plugin_shortcuts_do_not_fire_while_a_modal_is_open() {
        let (mut app, root) = app_with_store("shortcut-modal");
        install_with_shortcut(&mut app, &root, "ctrl+shift+m", "none", "panel", "echo hi");

        app.preferences_open = true;
        assert!(!press(&mut app, true, true, "m"));
        app.preferences_open = false;
        app.palette_open = true;
        assert!(!press(&mut app, true, true, "m"));
        app.palette_open = false;
        app.search_open = true;
        assert!(!press(&mut app, true, true, "m"));
        app.search_open = false;
        app.tab_rename_open = true;
        assert!(!press(&mut app, true, true, "m"));
        app.tab_rename_open = false;
        assert!(app.assistant_run.is_none());

        assert!(press(&mut app, true, true, "m"));
    }

    #[cfg(unix)]
    #[test]
    fn a_shortcut_used_by_the_application_is_ignored_and_reported() {
        let (mut app, root) = app_with_store("shortcut-app-conflict");
        install_with_shortcut(&mut app, &root, "ctrl+shift+t", "none", "panel", "echo hi");

        assert!(app.plugin_shortcuts().bindings.is_empty());
        let entries = app.plugin_menu_entries();
        assert_eq!(entries[0].shortcut, None);
        assert_eq!(entries[0].menu_label, "Shout");
        let plugins = app.plugin_store.list();
        let line = shortcut_status_line(&app.plugin_shortcuts(), &plugins[0], &plugins[0].manifest.actions[0]);
        assert_eq!(line.as_deref(), Some("shortcut ignored: used by New tab"));
    }

    #[cfg(unix)]
    #[test]
    fn a_rebound_application_shortcut_frees_the_old_combo_for_plugins() {
        let (mut app, root) = app_with_store("shortcut-rebound");
        install_with_shortcut(&mut app, &root, "ctrl+shift+t", "none", "panel", "echo hi");
        app.config.keybindings.set_exact(KeyAction::NewTab, KeyCombo::new(true, true, "n"));

        assert_eq!(app.plugin_menu_entries()[0].shortcut.as_deref(), Some("ctrl+shift+t"));
        assert!(press(&mut app, true, true, "t"));
    }

    #[cfg(unix)]
    #[test]
    fn menu_and_palette_show_the_shortcut_next_to_the_action() {
        let (mut app, root) = app_with_store("shortcut-display");
        install_with_shortcut(&mut app, &root, "ctrl+shift+m", "none", "panel", "echo hi");

        let entries = app.plugin_menu_entries();
        assert_eq!(entries[0].shortcut.as_deref(), Some("ctrl+shift+m"));
        assert_eq!(entries[0].menu_label, "Shout");
        let palette = app
            .build_palette_entries()
            .into_iter()
            .find(|entry| matches!(entry.command, crate::palette::PaletteCommand::Plugin { .. }))
            .unwrap();
        assert_eq!(palette.shortcut.as_deref(), Some("ctrl+shift+m"));
    }

    #[cfg(unix)]
    #[test]
    fn an_invalid_shortcut_does_not_block_the_install_and_is_reported() {
        let (mut app, root) = app_with_store("shortcut-invalid");
        install_with_shortcut(&mut app, &root, "banana", "none", "panel", "echo hi");

        let entries = app.plugin_menu_entries();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].shortcut, None);
        let plugins = app.plugin_store.list();
        let line = shortcut_status_line(&app.plugin_shortcuts(), &plugins[0], &plugins[0].manifest.actions[0]).unwrap();
        assert!(line.starts_with("shortcut ignored:"), "{line}");
        assert!(!press(&mut app, true, true, "b"));
    }

    #[cfg(unix)]
    #[test]
    fn two_plugins_with_the_same_shortcut_keep_only_the_first_by_id() {
        let (mut app, root) = app_with_store("shortcut-two-plugins");
        for id in ["zeta", "alpha"] {
            let src = root.join(format!("src-{id}"));
            write_plugin_with_shortcut(&src, Some("ctrl+shift+m"), "none", "panel", "echo hi");
            let manifest = std::fs::read_to_string(src.join("plugin.toml")).unwrap().replace("id = \"demo\"", &format!("id = \"{id}\""));
            std::fs::write(src.join("plugin.toml"), manifest).unwrap();
            app.import_plugin(&src);
            app.confirm_pending_plugin();
        }

        let resolution = app.plugin_shortcuts();
        assert_eq!(
            resolution.bindings.get(&KeyCombo::new(true, true, "m")),
            Some(&("alpha".to_string(), "go".to_string()))
        );
        let plugins = app.plugin_store.list();
        let zeta = plugins.iter().find(|plugin| plugin.manifest.id == "zeta").unwrap();
        let line = shortcut_status_line(&resolution, zeta, &zeta.manifest.actions[0]).unwrap();
        assert_eq!(line, "shortcut ignored: used by alpha / go");
    }

    fn set_action_timeout(root: &std::path::Path, secs: u32) {
        let manifest = root.join("src-plugin").join("plugin.toml");
        let text = std::fs::read_to_string(&manifest).unwrap();
        std::fs::write(&manifest, format!("{text}timeout_secs = {secs}\n")).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn a_plugin_does_not_inherit_secret_variables_nor_the_control_socket_location() {
        unsafe {
            std::env::set_var("MS_PLUGIN_TEST_SECRET_TOKEN", "hunter2");
        }
        let (mut app, root) = app_with_store("clean-env");
        install_enabled(
            &mut app,
            &root,
            "none",
            "panel",
            "echo \"secret=[$MS_PLUGIN_TEST_SECRET_TOKEN] rt=[$XDG_RUNTIME_DIR] ui=[$MONKEYSHELL_UI_CONTROL] id=[$MONKEYSHELL_PLUGIN_ID] kind=[$MONKEYSHELL_INPUT_KIND]\"; env | grep -c MS_PLUGIN_TEST || true",
        );

        app.run_plugin_action("demo", "go");
        wait_for_run(&mut app);

        assert!(app.assistant_text.contains("secret=[]"), "{}", app.assistant_text);
        assert!(app.assistant_text.contains("rt=[]"), "{}", app.assistant_text);
        assert!(app.assistant_text.contains("ui=[]"), "{}", app.assistant_text);
        assert!(app.assistant_text.contains("id=[demo] kind=[none]"), "{}", app.assistant_text);
        assert!(app.assistant_text.trim_end().ends_with('0'), "{}", app.assistant_text);
    }

    #[cfg(unix)]
    #[test]
    fn a_plugin_that_runs_past_its_time_limit_is_killed_and_reported() {
        let (mut app, root) = app_with_store("timeout");
        let src = root.join("src-plugin");
        write_plugin(&src, "none", "panel", "sleep 300 & wait");
        set_action_timeout(&root, 1);
        app.import_plugin(&src);
        app.confirm_pending_plugin();

        app.run_plugin_action("demo", "go");
        wait_for_run(&mut app);

        assert!(matches!(&app.assistant_status, Some(AssistantStatus::Failed(m)) if *m == monkeyshell_panel::failure_timeout(1)), "{:?}", app.assistant_status);
        assert!(app.assistant_open);
    }

    #[cfg(unix)]
    #[test]
    fn a_plugin_flooding_its_output_is_capped_at_one_mebibyte() {
        let (mut app, root) = app_with_store("flood");
        install_enabled(&mut app, &root, "none", "clipboard", "yes");

        app.run_plugin_action("demo", "go");
        wait_for_run(&mut app);

        assert_eq!(app.assistant_text.len(), PLUGIN_MAX_OUTPUT_BYTES);
        assert!(matches!(&app.assistant_status, Some(AssistantStatus::Failed(m)) if *m == monkeyshell_panel::failure_output_cap(PLUGIN_MAX_OUTPUT_BYTES)), "{:?}", app.assistant_status);
        assert!(app.assistant_open, "a failed plugin must always be shown");
    }

    #[cfg(unix)]
    #[test]
    fn a_truncated_run_never_delivers_its_partial_output_to_the_pane() {
        let (mut app, root) = app_with_store("flood-paste");
        install_enabled(&mut app, &root, "none", "paste", "yes");

        app.run_plugin_action("demo", "go");
        wait_for_run(&mut app);

        assert!(app.plugin_target.is_none());
        assert!(matches!(&app.assistant_status, Some(AssistantStatus::Failed(_))));
    }
}
