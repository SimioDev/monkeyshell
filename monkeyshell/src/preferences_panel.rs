use super::*;
use crate::app::{ABOUT_REPOSITORY, about_version_label};

use egui::{Id, Key, Modifiers, Rect, Sense, UiBuilder, vec2};
use monkeyshell_ui::i18n::{self, Lang};
use monkeyshell_ui::icons::Icon;
use monkeyshell_ui::modal;
use monkeyshell_ui::overlay::ModalKind;
use monkeyshell_ui::prefs::{self, SettingEntry};
use monkeyshell_ui::widgets::{self, ButtonKind, ChipKind};
use monkeyshell_ui::{fonts, metrics, tr, tr_args};

const fn entry(page: usize, label: &'static str, desc: Option<&'static str>) -> SettingEntry {
    SettingEntry { page, label, desc }
}

pub(crate) const SETTINGS: &[SettingEntry] = &[
    entry(0, "prefs.language", Some("prefs.language_note")),
    entry(0, "prefs.font_size", None),
    entry(0, "prefs.ligatures", Some("prefs.ligatures_desc")),
    entry(0, "prefs.background_opacity", Some("prefs.background_opacity_desc")),
    entry(0, "prefs.foreground", None),
    entry(0, "prefs.background", None),
    entry(0, "prefs.divider", Some("prefs.divider_desc")),
    entry(0, "prefs.focus_border", Some("prefs.focus_border_desc")),
    entry(0, "prefs.custom_selection_color", Some("prefs.custom_selection_color_desc")),
    entry(1, "prefs.preset", Some("prefs.preset_desc")),
    entry(1, "prefs.palette_normal", None),
    entry(1, "prefs.palette_bright", None),
    entry(1, "prefs.bold_text_uses_the_bright_colors", Some("prefs.bold_text_uses_the_bright_colors_desc")),
    entry(1, "prefs.allow_bold_text", Some("prefs.allow_bold_text_desc")),
    entry(1, "prefs.cursor_shape", None),
    entry(1, "prefs.blink", None),
    entry(1, "prefs.blink_interval_ms", None),
    entry(1, "prefs.custom_cursor_color", Some("prefs.custom_cursor_color_desc")),
    entry(1, "prefs.when_the_pane_or_window_has", Some("prefs.when_the_pane_or_window_has_desc")),
    entry(1, "prefs.dim_inactive_panes", Some("prefs.panes_receiving_a_broadcast_are_never")),
    entry(1, "prefs.active_title_color", None),
    entry(1, "prefs.inactive_title_color", None),
    entry(1, "prefs.broadcast_title_color", None),
    entry(2, "prefs.shell", Some("prefs.empty_shell_then_bin_sh")),
    entry(2, "prefs.run_the_shell_as_a_login", Some("prefs.run_the_shell_as_a_login_desc")),
    entry(2, "prefs.command", Some("prefs.a_command_runs_as_shell_c")),
    entry(2, "prefs.start_folder", Some("prefs.empty_same_folder_as_the_focused")),
    entry(2, "prefs.history_lines", None),
    entry(2, "prefs.scroll_to_the_bottom_on_new", Some("prefs.scroll_to_the_bottom_on_new_desc")),
    entry(2, "prefs.scroll_to_the_bottom_on_keystroke", Some("prefs.scroll_to_the_bottom_on_keystroke_desc")),
    entry(2, "prefs.when_the_shell_exits", Some("prefs.keep_open_shows_the_exit_code")),
    entry(2, "prefs.word_characters", Some("prefs.kept_inside_a_word_on_double")),
    entry(2, "prefs.ask_before_closing_a_pane_or", Some("prefs.ask_before_closing_a_pane_or_desc")),
    entry(2, "prefs.visual_flash", Some("prefs.visual_flash_desc")),
    entry(2, "prefs.play_the_system_bell_sound", Some("prefs.play_the_system_bell_sound_desc")),
    entry(2, "prefs.flag_the_window_as_urgent_while", Some("prefs.flag_the_window_as_urgent_while_desc")),
    entry(2, "prefs.copy_to_the_clipboard_when_a", Some("prefs.the_selection_is_always_copied_to")),
    entry(2, "prefs.ctrl_c_copies_the_selection_when", Some("prefs.ctrl_c_copies_the_selection_when_desc")),
    entry(2, "prefs.disable_middle_click_paste", Some("prefs.disable_middle_click_paste_desc")),
    entry(2, "prefs.pane_focus", Some("prefs.pane_focus_desc")),
    entry(2, "prefs.ime", Some("prefs.ime_desc")),
    entry(2, "prefs.paste_images", Some("prefs.paste_images_desc")),
    entry(2, "prefs.scrollbar", Some("prefs.scrollbar_desc")),
    entry(2, "prefs.completion_mode", Some("prefs.completion_mode_desc")),
    entry(2, "prefs.session_restore", Some("prefs.session_restore_desc")),
    entry(2, "prefs.session_keep_running", Some("prefs.session_keep_running_desc")),
    entry(2, "prefs.completion_max", Some("prefs.completion_max_desc")),
    entry(2, "prefs.completion_git", Some("prefs.completion_git_desc")),
    entry(2, "prefs.completion_npm", Some("prefs.completion_npm_desc")),
    entry(2, "prefs.completion_make", Some("prefs.completion_make_desc")),
    entry(2, "prefs.completion_cargo", Some("prefs.completion_cargo_desc")),
    entry(2, "prefs.completion_ssh", Some("prefs.completion_ssh_desc")),
    entry(2, "prefs.completion_kube", Some("prefs.completion_kube_desc")),
    entry(2, "prefs.completion_paths", Some("prefs.completion_paths_desc")),
    entry(3, "prefs.agent_status_indicator", Some("prefs.agent_status_indicator_desc")),
    entry(3, "prefs.external_input_flash", Some("prefs.external_input_flash_desc")),
    entry(3, "prefs.desktop_notifications_on_agent_status_change", None),
    entry(3, "prefs.notify_agent_done", Some("prefs.notify_agent_states_desc")),
    entry(3, "prefs.notify_agent_blocked", Some("prefs.notify_agent_blocked_desc")),
    entry(3, "prefs.notify_agent_error", Some("prefs.notify_agent_error_desc")),
    entry(3, "prefs.in_window_notices", Some("prefs.in_window_notices_desc")),
    entry(3, "prefs.long_command_label", Some("prefs.long_command_desc")),
    entry(3, "prefs.clickable_urls_ctrl_click", Some("prefs.clickable_urls_ctrl_click_desc")),
    entry(3, "prefs.title_bar_on_every_pane", Some("prefs.title_bar_on_every_pane_desc")),
    entry(3, "prefs.git_branch_in_the_pane_title", Some("prefs.git_branch_in_the_pane_title_desc")),
    entry(3, "prefs.control_socket", Some("prefs.lets_other_processes_running_as_you")),
    entry(3, "prefs.config_hot_reload", Some("prefs.config_hot_reload_desc")),
    entry(3, "prefs.mcp_enabled", Some("prefs.mcp_enabled_desc")),
    entry(3, "prefs.mcp_remember", Some("prefs.mcp_remember_desc")),
    entry(3, "prefs.enable_ask_claude", Some("prefs.sends_the_last_command_and_its")),
    entry(3, "prefs.assistant_provider", Some("prefs.assistant_provider_desc")),
    entry(3, "prefs.allow_tool_access", Some("prefs.allow_tool_access_hint")),
    entry(3, "prefs.review_and_edit_the_question_before", None),
    entry(3, "prefs.model", None),
    entry(3, "prefs.reply_language", None),
    entry(3, "prefs.show_model_tokens_cost_and_context", None),
    entry(4, "prefs.profile_name", None),
    entry(5, "prefs.layout_name", None),
    entry(6, "prefs.branch", None),
    entry(6, "prefs.task_optional", None),
    entry(6, "prefs.create_worktree_pane", None),
    entry(7, "prefs.filter_shortcuts", None),
    entry(8, "prefs.import_2", Some("prefs.plugins_drop")),
    entry(8, "prefs.export_to", None),
    entry(9, "prefs.ssh_add", Some("prefs.ssh_subtitle")),
    entry(9, "prefs.ssh_name", Some("prefs.ssh_name_desc")),
    entry(9, "prefs.ssh_host", Some("prefs.ssh_host_desc")),
    entry(9, "prefs.ssh_user", Some("prefs.ssh_user_desc")),
    entry(9, "prefs.ssh_port", Some("prefs.ssh_port_desc")),
    entry(9, "prefs.ssh_jump", Some("prefs.ssh_jump_desc")),
    entry(9, "prefs.ssh_identity", Some("prefs.ssh_identity_desc")),
    entry(9, "prefs.ssh_extra_args", Some("prefs.ssh_extra_args_desc")),
    entry(9, "prefs.ssh_config_hosts", Some("prefs.ssh_scope_note")),
    entry(10, "prefs.about_repository", None),
    entry(10, "prefs.about_license", None),
];

pub(crate) const PAGE_KEYS: [&str; 11] = [
    "section.global",
    "section.appearance",
    "section.terminal",
    "section.features",
    "section.profiles",
    "section.layouts",
    "section.agents",
    "section.keybindings",
    "section.plugins",
    "section.ssh",
    "section.about",
];

const ABOUT_ICON_RGBA: &[u8] = include_bytes!("../../assets/icons/monkeyshell-64.rgba");

impl PreferencesSection {
    pub(crate) fn index(self) -> usize {
        Self::ALL.iter().position(|candidate| *candidate == self).unwrap_or(0)
    }

    pub(crate) fn from_index(index: usize) -> PreferencesSection {
        Self::ALL[index % Self::ALL.len()]
    }

    fn icon(self) -> Icon {
        match self {
            PreferencesSection::Global => Icon::Sliders,
            PreferencesSection::Appearance => Icon::Drop,
            PreferencesSection::Terminal => Icon::Terminal,
            PreferencesSection::Features => Icon::Sparkle,
            PreferencesSection::Profiles => Icon::User,
            PreferencesSection::Layouts => Icon::Layout,
            PreferencesSection::Agents => Icon::Pulse,
            PreferencesSection::Keybindings => Icon::Keyboard,
            PreferencesSection::Plugins => Icon::Plug,
            PreferencesSection::Ssh => Icon::Server,
            PreferencesSection::About => Icon::Info,
        }
    }

    fn subtitle(self) -> &'static str {
        match self {
            PreferencesSection::Global => tr("prefs.font_transparency_and_the_colors_monkeyshell"),
            PreferencesSection::Appearance => tr("prefs.palette_bold_text_cursor_and_pane"),
            PreferencesSection::Terminal => tr("prefs.shell_startup_and_behaviour_changes_to"),
            PreferencesSection::Features => tr("prefs.features_subtitle"),
            PreferencesSection::Profiles => tr("prefs.save_the_current_font_color_setup"),
            PreferencesSection::Layouts => tr("prefs.layouts_subtitle"),
            PreferencesSection::Agents => tr("prefs.agents_subtitle"),
            PreferencesSection::Keybindings => tr("prefs.click_a_shortcut_then_press_the"),
            PreferencesSection::Plugins => tr("prefs.plugins_subtitle"),
            PreferencesSection::Ssh => tr("prefs.ssh_subtitle"),
            PreferencesSection::About => tr("prefs.gpu_accelerated_terminal_emulator_for_linux"),
        }
    }
}

struct Draft {
    section: PreferencesSection,
    query: String,
    keybindings: monkeyshell_config::Keybindings,
    keybinding_capture: Option<KeyAction>,
    keybinding_last_swap: Option<(KeyAction, KeyAction)>,
    font_size: f32,
    ligatures: bool,
    opacity: f32,
    foreground: [u8; 3],
    background: [u8; 3],
    divider: [u8; 3],
    focus_border: [u8; 3],
    selection: Option<[u8; 3]>,
    features: monkeyshell_config::Features,
    terminal: monkeyshell_config::TerminalSettings,
    completion: monkeyshell_config::CompletionSettings,
    mcp: monkeyshell_config::McpSettings,
    session: monkeyshell_config::SessionSettings,
    appearance: monkeyshell_config::Appearance,
    palette_preset_selected: usize,
    assistant_model_text: String,
    assistant_show_usage: bool,
    assistant_enabled: bool,
    assistant_provider_index: usize,
    assistant_confirm: bool,
    assistant_ack_tools: bool,
    assistant_reply_language: String,
    ui_language: monkeyshell_config::UiLanguage,
    ui_toasts: bool,
    updates_check: bool,
    config_notice: Option<String>,
    terminal_issues: Vec<String>,
    plugins_list: Vec<monkeyshell_plugin::Installed>,
    plugin_shortcuts: crate::plugin_shortcuts::ShortcutResolution,
    plugin_pending: Option<monkeyshell_plugin::Manifest>,
    plugin_message: Option<String>,
    plugin_import_path: String,
    plugin_export_path: String,
    plugin_toggle: Option<(String, bool)>,
    plugin_remove: Option<String>,
    plugin_export: Option<String>,
    plugin_import_requested: bool,
    plugin_confirm: bool,
    plugin_cancel: bool,
    layout_name_input: String,
    saved_layout_names: Vec<String>,
    save_layout_requested: bool,
    load_layout_requested: Option<String>,
    agent_branch_input: String,
    agent_task_input: String,
    agent_worktree_error: Option<String>,
    agent_repo_root: Option<PathBuf>,
    agent_worktrees: Vec<agent_worktree::WorktreeEntry>,
    agent_create_requested: bool,
    agent_launcher: String,
    agent_launcher_options: Vec<(String, String)>,
    agent_launcher_label: String,
    agent_launcher_known: bool,
    agent_launcher_prompt: bool,
    agent_launcher_missing_binary: Option<String>,
    agent_open_requested: Option<PathBuf>,
    ssh_hosts: Vec<monkeyshell_config::SshHost>,
    profiles: Vec<String>,
    active_profile: Option<String>,
    profile_new_name: String,
    profile_rename_target: Option<String>,
    profile_rename_name: String,
    profile_action: Option<ProfileAction>,
    about_icon: (egui::TextureId, egui::Vec2),
}

fn rgb(value: monkeyshell_vt::Rgb) -> [u8; 3] {
    [value.r, value.g, value.b]
}

const ASSISTANT_PROVIDERS: [&str; 4] = ["auto", "claude", "opencode", "custom"];

fn assistant_provider_index(provider: &str) -> usize {
    ASSISTANT_PROVIDERS.iter().position(|known| *known == provider).unwrap_or(ASSISTANT_PROVIDERS.len())
}

fn to_rgb(value: [u8; 3]) -> monkeyshell_vt::Rgb {
    monkeyshell_vt::Rgb { r: value[0], g: value[1], b: value[2] }
}

fn group_row_button(ui: &mut egui::Ui, kind: ButtonKind, label: &str) -> bool {
    widgets::button(ui, kind, label).clicked()
}

fn page_global(ui: &mut egui::Ui, d: &mut Draft) {
    prefs::group(ui, Some(tr("prefs.interface")), |ui| {
        let options: Vec<(monkeyshell_config::UiLanguage, String)> = monkeyshell_config::UiLanguage::ALL
            .iter()
            .map(|candidate| (*candidate, crate::labels::language_text(*candidate).to_string()))
            .collect();
        prefs::select_row(ui, tr("prefs.language"), Some(tr("prefs.language_note")), "ui_language", &mut d.ui_language, &options, 170.0);
    });
    prefs::group(ui, Some(tr("prefs.font")), |ui| {
        prefs::slider_row(
            ui,
            tr("prefs.font_size"),
            None,
            &mut d.font_size,
            monkeyshell_config::MIN_FONT_SIZE..=monkeyshell_config::MAX_FONT_SIZE,
            0,
            " pt",
        );
        prefs::switch_row(ui, tr("prefs.ligatures"), Some(tr("prefs.ligatures_desc")), &mut d.ligatures);
        prefs::slider_row(ui, tr("prefs.background_opacity"), Some(tr("prefs.background_opacity_desc")), &mut d.opacity, 0.0..=1.0, 2, "");
    });
    prefs::group(ui, Some(tr("prefs.colors")), |ui| {
        prefs::color_row(ui, tr("prefs.foreground"), None, "foreground", &mut d.foreground);
        prefs::color_row(ui, tr("prefs.background"), None, "background", &mut d.background);
        prefs::color_row(ui, tr("prefs.divider"), Some(tr("prefs.divider_desc")), "divider", &mut d.divider);
        prefs::color_row(ui, tr("prefs.focus_border"), Some(tr("prefs.focus_border_desc")), "focus_border", &mut d.focus_border);
        let fallback = d.foreground;
        prefs::optional_color_row(ui, tr("prefs.custom_selection_color"), Some(tr("prefs.custom_selection_color_desc")), "selection", &mut d.selection, fallback);
    });
}

fn page_terminal(ui: &mut egui::Ui, d: &mut Draft) {
    let t = &mut d.terminal;
    prefs::group(ui, Some(tr("prefs.shell_and_command")), |ui| {
        prefs::text_row(ui, tr("prefs.shell"), None, &mut t.shell, tr("prefs.empty_shell_then_bin_sh"), 230.0);
        prefs::switch_row(ui, tr("prefs.run_the_shell_as_a_login"), Some(tr("prefs.run_the_shell_as_a_login_desc")), &mut t.login_shell);
        prefs::text_row(
            ui,
            tr("prefs.command"),
            Some(tr("prefs.a_command_runs_as_shell_c")),
            &mut t.command,
            tr("prefs.empty_interactive_shell"),
            230.0,
        );
        prefs::text_row(ui, tr("prefs.start_folder"), None, &mut t.working_directory, tr("prefs.empty_same_folder_as_the_focused"), 230.0);
    });
    for issue in &d.terminal_issues {
        prefs::warn_banner(ui, issue);
    }
    let t = &mut d.terminal;
    prefs::group(ui, Some(tr("prefs.scrollback")), |ui| {
        let hint = tr_args("prefs.history_hint", &[("max", &monkeyshell_config::MAX_SCROLLBACK_LINES.to_string())]);
        prefs::stepper_row(
            ui,
            tr("prefs.history_lines"),
            Some(&hint),
            &mut t.scrollback_lines,
            0..=monkeyshell_config::MAX_SCROLLBACK_LINES,
            100.0,
            "",
        );
        prefs::switch_row(ui, tr("prefs.scroll_to_the_bottom_on_new"), Some(tr("prefs.scroll_to_the_bottom_on_new_desc")), &mut t.scroll_on_output);
        prefs::switch_row(ui, tr("prefs.scroll_to_the_bottom_on_keystroke"), Some(tr("prefs.scroll_to_the_bottom_on_keystroke_desc")), &mut t.scroll_on_keystroke);
    });
    prefs::group(ui, Some(tr("prefs.closing")), |ui| {
        let actions: Vec<(monkeyshell_config::ExitAction, String)> = monkeyshell_config::ExitAction::ALL
            .iter()
            .map(|action| (*action, crate::labels::exit_action_text(*action).to_string()))
            .collect();
        prefs::select_row(
            ui,
            tr("prefs.when_the_shell_exits"),
            Some(tr("prefs.keep_open_shows_the_exit_code")),
            "terminal_exit_action",
            &mut t.exit_action,
            &actions,
            170.0,
        );
        prefs::switch_row(ui, tr("prefs.ask_before_closing_a_pane_or"), Some(tr("prefs.ask_before_closing_a_pane_or_desc")), &mut t.confirm_close_running);
        prefs::row(ui, tr("prefs.word_characters"), Some(tr("prefs.kept_inside_a_word_on_double")), 250.0, |ui| {
            if widgets::button(ui, ButtonKind::Secondary, tr("prefs.reset")).clicked() {
                t.word_chars = monkeyshell_config::DEFAULT_WORD_CHARS.to_string();
            }
            ui.add(egui::TextEdit::singleline(&mut t.word_chars).desired_width(150.0).margin(egui::Margin::symmetric(8, 5)));
        });
    });
    prefs::group(ui, Some(tr("prefs.bell")), |ui| {
        prefs::switch_row(ui, tr("prefs.visual_flash"), Some(tr("prefs.visual_flash_desc")), &mut t.bell.visual);
        prefs::switch_row(ui, tr("prefs.play_the_system_bell_sound"), Some(tr("prefs.play_the_system_bell_sound_desc")), &mut t.bell.audible);
        prefs::switch_row(ui, tr("prefs.flag_the_window_as_urgent_while"), Some(tr("prefs.flag_the_window_as_urgent_while_desc")), &mut t.bell.urgent);
    });
    prefs::group(ui, Some(tr("prefs.copy_and_paste")), |ui| {
        prefs::switch_row(
            ui,
            tr("prefs.copy_to_the_clipboard_when_a"),
            Some(tr("prefs.the_selection_is_always_copied_to")),
            &mut t.copy_on_selection,
        );
        prefs::switch_row(ui, tr("prefs.ctrl_c_copies_the_selection_when"), Some(tr("prefs.ctrl_c_copies_the_selection_when_desc")), &mut t.smart_copy);
        prefs::switch_row(ui, tr("prefs.disable_middle_click_paste"), Some(tr("prefs.disable_middle_click_paste_desc")), &mut t.disable_mouse_paste);
    });
    prefs::group(ui, Some(tr("prefs.group_input")), |ui| {
        let modes: Vec<(monkeyshell_config::FocusMode, String)> = monkeyshell_config::FocusMode::ALL
            .iter()
            .map(|mode| (*mode, crate::labels::focus_mode_text(*mode).to_string()))
            .collect();
        prefs::select_row(
            ui,
            tr("prefs.pane_focus"),
            Some(tr("prefs.pane_focus_desc")),
            "terminal_focus_mode",
            &mut t.focus,
            &modes,
            190.0,
        );
        prefs::switch_row(ui, tr("prefs.ime"), Some(tr("prefs.ime_desc")), &mut t.ime);
        let image_modes: Vec<(monkeyshell_config::PasteImages, String)> = monkeyshell_config::PasteImages::ALL
            .iter()
            .map(|mode| (*mode, crate::labels::paste_images_text(*mode).to_string()))
            .collect();
        prefs::select_row(
            ui,
            tr("prefs.paste_images"),
            Some(tr("prefs.paste_images_desc")),
            "terminal_paste_images",
            &mut t.paste_images,
            &image_modes,
            230.0,
        );
        let scrollbar_modes: Vec<(monkeyshell_config::ScrollbarMode, String)> = monkeyshell_config::ScrollbarMode::ALL
            .iter()
            .map(|mode| (*mode, crate::labels::scrollbar_mode_text(*mode).to_string()))
            .collect();
        prefs::select_row(
            ui,
            tr("prefs.scrollbar"),
            Some(tr("prefs.scrollbar_desc")),
            "terminal_scrollbar",
            &mut t.scrollbar,
            &scrollbar_modes,
            230.0,
        );
    });
    let c = &mut d.completion;
    prefs::group(ui, Some(tr("prefs.group_completion")), |ui| {
        let modes: Vec<(monkeyshell_config::CompletionMode, String)> = monkeyshell_config::CompletionMode::ALL
            .iter()
            .map(|mode| (*mode, crate::labels::completion_mode_text(*mode).to_string()))
            .collect();
        prefs::select_row(
            ui,
            tr("prefs.completion_mode"),
            Some(tr("prefs.completion_mode_desc")),
            "completion_mode",
            &mut c.mode,
            &modes,
            170.0,
        );
        prefs::stepper_row(
            ui,
            tr("prefs.completion_max"),
            Some(tr("prefs.completion_max_desc")),
            &mut c.max_results,
            monkeyshell_config::MIN_COMPLETION_RESULTS..=monkeyshell_config::MAX_COMPLETION_RESULTS,
            1.0,
            "",
        );
        prefs::switch_row(ui, tr("prefs.completion_git"), Some(tr("prefs.completion_git_desc")), &mut c.sources.git);
        prefs::switch_row(ui, tr("prefs.completion_npm"), Some(tr("prefs.completion_npm_desc")), &mut c.sources.npm);
        prefs::switch_row(ui, tr("prefs.completion_make"), Some(tr("prefs.completion_make_desc")), &mut c.sources.make);
        prefs::switch_row(ui, tr("prefs.completion_cargo"), Some(tr("prefs.completion_cargo_desc")), &mut c.sources.cargo);
        prefs::switch_row(ui, tr("prefs.completion_ssh"), Some(tr("prefs.completion_ssh_desc")), &mut c.sources.ssh);
        prefs::switch_row(ui, tr("prefs.completion_kube"), Some(tr("prefs.completion_kube_desc")), &mut c.sources.kube);
        prefs::switch_row(ui, tr("prefs.completion_paths"), Some(tr("prefs.completion_paths_desc")), &mut c.sources.paths);
    });
    let session = &mut d.session;
    prefs::group(ui, Some(tr("prefs.group_session")), |ui| {
        let modes: Vec<(monkeyshell_config::RestoreMode, String)> = monkeyshell_config::RestoreMode::ALL
            .iter()
            .map(|mode| (*mode, crate::labels::restore_mode_text(*mode).to_string()))
            .collect();
        prefs::select_row(
            ui,
            tr("prefs.session_restore"),
            Some(tr("prefs.session_restore_desc")),
            "session_restore",
            &mut session.restore,
            &modes,
            170.0,
        );
        prefs::switch_row(
            ui,
            tr("prefs.session_keep_running"),
            Some(tr("prefs.session_keep_running_desc")),
            &mut session.keep_running,
        );
    });
}

fn page_features(ui: &mut egui::Ui, d: &mut Draft) {
    let f = &mut d.features;
    prefs::group(ui, Some(tr("prefs.group_notifications")), |ui| {
        prefs::switch_row(ui, tr("prefs.agent_status_indicator"), Some(tr("prefs.agent_status_indicator_desc")), &mut f.agent_status_indicator);
        prefs::switch_row(ui, tr("prefs.external_input_flash"), Some(tr("prefs.external_input_flash_desc")), &mut f.external_input_flash);
        prefs::switch_row(ui, tr("prefs.desktop_notifications_on_agent_status_change"), None, &mut f.agent_notifications);
        prefs::switch_row(ui, tr("prefs.notify_agent_done"), Some(tr("prefs.notify_agent_states_desc")), &mut f.agent_notify_done);
        prefs::switch_row(ui, tr("prefs.notify_agent_blocked"), Some(tr("prefs.notify_agent_blocked_desc")), &mut f.agent_notify_blocked);
        prefs::switch_row(ui, tr("prefs.notify_agent_error"), Some(tr("prefs.notify_agent_error_desc")), &mut f.agent_notify_error);
        prefs::switch_row(ui, tr("prefs.in_window_notices"), Some(tr("prefs.in_window_notices_desc")), &mut d.ui_toasts);
        prefs::switch_row(ui, tr("prefs.check_updates"), Some(tr("prefs.check_updates_desc")), &mut d.updates_check);
        prefs::row(ui, tr("prefs.long_command_label"), Some(tr("prefs.long_command_desc")), 150.0, |ui| {
            widgets::toggle(ui, &mut f.long_command_notifications);
            ui.add_enabled(
                f.long_command_notifications,
                egui::DragValue::new(&mut f.long_command_seconds)
                    .range(monkeyshell_config::MIN_LONG_COMMAND_SECONDS..=monkeyshell_config::MAX_LONG_COMMAND_SECONDS)
                    .suffix(" s"),
            );
        });
    });
    prefs::group(ui, Some(tr("prefs.group_panes_links")), |ui| {
        prefs::switch_row(ui, tr("prefs.clickable_urls_ctrl_click"), Some(tr("prefs.clickable_urls_ctrl_click_desc")), &mut f.clickable_urls);
        prefs::switch_row(ui, tr("prefs.title_bar_on_every_pane"), Some(tr("prefs.title_bar_on_every_pane_desc")), &mut f.pane_titlebar);
        prefs::switch_row(ui, tr("prefs.git_branch_in_the_pane_title"), Some(tr("prefs.git_branch_in_the_pane_title_desc")), &mut f.pane_branch);
    });
    prefs::group(ui, Some(tr("prefs.group_advanced")), |ui| {
        prefs::switch_row(ui, tr("prefs.control_socket"), Some(tr("prefs.lets_other_processes_running_as_you")), &mut f.control_socket);
        prefs::switch_row(ui, tr("prefs.config_hot_reload"), Some(tr("prefs.config_hot_reload_desc")), &mut f.config_hot_reload);
    });
    prefs::group(ui, Some(tr("prefs.group_mcp")), |ui| {
        prefs::switch_row(ui, tr("prefs.mcp_enabled"), Some(tr("prefs.mcp_enabled_desc")), &mut d.mcp.enabled);
        prefs::switch_row(ui, tr("prefs.mcp_remember"), Some(tr("prefs.mcp_remember_desc")), &mut d.mcp.allow_remember);
    });
    prefs::group(ui, Some(tr("prefs.ask_claude")), |ui| {
        prefs::switch_row(ui, tr("prefs.enable_ask_claude"), Some(tr("prefs.sends_the_last_command_and_its")), &mut d.assistant_enabled);
        let mut provider_options: Vec<(usize, String)> = vec![
            (0, tr("prefs.assistant_provider_auto").to_string()),
            (1, "Claude".to_string()),
            (2, "OpenCode".to_string()),
            (3, tr("prefs.assistant_provider_custom").to_string()),
        ];
        if d.assistant_provider_index == ASSISTANT_PROVIDERS.len() {
            provider_options.push((ASSISTANT_PROVIDERS.len(), tr("prefs.assistant_provider_other").to_string()));
        }
        prefs::select_row(
            ui,
            tr("prefs.assistant_provider"),
            Some(tr("prefs.assistant_provider_desc")),
            "assistant_provider",
            &mut d.assistant_provider_index,
            &provider_options,
            170.0,
        );
        prefs::switch_row(ui, tr("prefs.allow_tool_access"), Some(tr("prefs.allow_tool_access_hint")), &mut d.assistant_ack_tools);
        prefs::switch_row(ui, tr("prefs.review_and_edit_the_question_before"), None, &mut d.assistant_confirm);
        prefs::text_row(ui, tr("prefs.model"), None, &mut d.assistant_model_text, tr("prefs.cli_default"), 190.0);
        prefs::text_row(
            ui,
            tr("prefs.reply_language"),
            None,
            &mut d.assistant_reply_language,
            tr("prefs.e_g_spanish_empty_automatic"),
            190.0,
        );
        d.assistant_reply_language.truncate(d.assistant_reply_language.char_indices().nth(40).map_or(d.assistant_reply_language.len(), |(i, _)| i));
        prefs::switch_row(ui, tr("prefs.show_model_tokens_cost_and_context"), None, &mut d.assistant_show_usage);
    });
}

fn page_profiles(ui: &mut egui::Ui, d: &mut Draft) {
    prefs::group(ui, Some(tr("prefs.saved_profiles")), |ui| {
        if d.profiles.is_empty() {
            prefs::row(ui, tr("prefs.no_saved_profiles_yet"), None, 24.0, |_| {});
        }
        let names = d.profiles.clone();
        for name in &names {
            let is_active = d.active_profile.as_deref() == Some(name.as_str());
            let is_renaming = d.profile_rename_target.as_deref() == Some(name.as_str());
            if is_renaming {
                prefs::row(ui, tr("prefs.rename"), None, 330.0, |ui| {
                    if widgets::button(ui, ButtonKind::Secondary, tr("prefs.cancel")).clicked() {
                        d.profile_rename_target = None;
                    }
                    if widgets::button(ui, ButtonKind::Primary, tr("prefs.save")).clicked() {
                        d.profile_action = Some(ProfileAction::Rename { from: name.clone(), to: d.profile_rename_name.clone() });
                        d.profile_rename_target = None;
                    }
                    ui.add(egui::TextEdit::singleline(&mut d.profile_rename_name).desired_width(150.0).margin(egui::Margin::symmetric(8, 5)));
                });
                continue;
            }
            let label = if is_active { tr_args("prefs.profile_active", &[("name", name)]) } else { name.clone() };
            prefs::row(ui, &label, None, 270.0, |ui| {
                if group_row_button(ui, ButtonKind::Ghost, tr("prefs.delete")) {
                    d.profile_action = Some(ProfileAction::Delete(name.clone()));
                }
                if group_row_button(ui, ButtonKind::Secondary, tr("prefs.rename")) {
                    d.profile_rename_target = Some(name.clone());
                    d.profile_rename_name = name.clone();
                }
                if !is_active && group_row_button(ui, ButtonKind::Primary, tr("prefs.activate")) {
                    d.profile_action = Some(ProfileAction::Activate(name.clone()));
                }
            });
        }
    });
    prefs::group(ui, Some(tr("prefs.new_profile")), |ui| {
        prefs::row(ui, tr("prefs.profile_name"), None, 330.0, |ui| {
            let can_create = !d.profile_new_name.trim().is_empty();
            let clicked = ui
                .add_enabled_ui(can_create, |ui| widgets::button(ui, ButtonKind::Primary, tr("prefs.save")).clicked())
                .inner;
            if clicked {
                d.profile_action = Some(ProfileAction::Create(d.profile_new_name.clone()));
                d.profile_new_name.clear();
            }
            ui.add(
                egui::TextEdit::singleline(&mut d.profile_new_name)
                    .desired_width(190.0)
                    .hint_text(prefs::hint_text(ui, tr("prefs.profile_name")))
                    .margin(egui::Margin::symmetric(8, 5)),
            );
        });
    });
}

fn page_layouts(ui: &mut egui::Ui, d: &mut Draft) {
    prefs::group(ui, Some(tr("prefs.saved_layouts")), |ui| {
        if d.saved_layout_names.is_empty() {
            prefs::row(ui, tr("prefs.no_saved_layouts_yet"), None, 24.0, |_| {});
        }
        let names = d.saved_layout_names.clone();
        for name in &names {
            prefs::row(ui, name, None, 90.0, |ui| {
                if group_row_button(ui, ButtonKind::Secondary, tr("prefs.load")) {
                    d.load_layout_requested = Some(name.clone());
                }
            });
        }
    });
    prefs::group(ui, Some(tr("prefs.save_current_layout")), |ui| {
        prefs::row(ui, tr("prefs.layout_name"), None, 330.0, |ui| {
            let can_save = !d.layout_name_input.trim().is_empty();
            let clicked = ui
                .add_enabled_ui(can_save, |ui| widgets::button(ui, ButtonKind::Primary, tr("prefs.save")).clicked())
                .inner;
            if clicked {
                d.save_layout_requested = true;
            }
            ui.add(
                egui::TextEdit::singleline(&mut d.layout_name_input)
                    .desired_width(150.0)
                    .hint_text(prefs::hint_text(ui, tr("prefs.layout_name")))
                    .margin(egui::Margin::symmetric(8, 5)),
            );
        });
    });
    prefs::note(ui, tr("prefs.saves_the_structure_of_your_tabs"));
}

const CUSTOM_LAUNCHER_ID: &str = "custom";

fn page_agents(ui: &mut egui::Ui, d: &mut Draft) {
    prefs::group(ui, Some(tr("prefs.new_worktree")), |ui| {
        let custom_index = d.agent_launcher_options.len();
        let mut selected = d
            .agent_launcher_options
            .iter()
            .position(|(id, _)| *id == d.agent_launcher)
            .unwrap_or(custom_index);
        let mut choices: Vec<(usize, String)> = d
            .agent_launcher_options
            .iter()
            .enumerate()
            .map(|(index, (_, label))| (index, label.clone()))
            .collect();
        choices.push((custom_index, tr("prefs.agent_custom").to_string()));
        if prefs::select_row(ui, tr("prefs.agent"), None, "agent_launcher", &mut selected, &choices, 190.0) {
            d.agent_launcher = match d.agent_launcher_options.get(selected) {
                Some((id, _)) => id.clone(),
                None => CUSTOM_LAUNCHER_ID.to_string(),
            };
        }
        if selected == custom_index {
            prefs::text_row(ui, tr("prefs.agent_custom_id"), None, &mut d.agent_launcher, CUSTOM_LAUNCHER_ID, 190.0);
            d.agent_launcher.truncate(d.agent_launcher.char_indices().nth(64).map_or(d.agent_launcher.len(), |(i, _)| i));
        }
        prefs::text_row(ui, tr("prefs.branch"), None, &mut d.agent_branch_input, "feature/name", 230.0);
        prefs::text_row(ui, tr("prefs.task_optional"), None, &mut d.agent_task_input, "", 230.0);
        prefs::row(ui, tr("prefs.create_worktree_pane"), None, 190.0, |ui| {
            let can_create = !d.agent_branch_input.trim().is_empty();
            let clicked = ui
                .add_enabled_ui(can_create, |ui| {
                    widgets::button_with_icon(ui, ButtonKind::Primary, Some(Icon::Worktree), tr("prefs.create"))
                        .clicked()
                })
                .inner;
            if clicked {
                d.agent_create_requested = true;
            }
        });
    });
    if !d.agent_launcher_known {
        prefs::warn_banner(ui, &tr_args("prefs.agent_unknown", &[("id", &d.agent_launcher)]));
    } else {
        if !d.agent_launcher_prompt {
            prefs::warn_banner(ui, &tr_args("prefs.agent_no_initial_prompt", &[("agent", &d.agent_launcher_label)]));
        }
        if let Some(binary) = &d.agent_launcher_missing_binary {
            prefs::warn_banner(ui, &tr_args("prefs.agent_binary_missing", &[("binary", binary)]));
        }
    }
    if let Some(error) = &d.agent_worktree_error {
        prefs::warn_banner(ui, &tr_args("prefs.error_prefix", &[("error", error)]));
    }
    prefs::group(ui, Some(tr("prefs.agent_worktrees")), |ui| {
        if d.agent_repo_root.is_none() {
            prefs::row(ui, tr("prefs.the_focused_pane_is_not_inside"), None, 24.0, |_| {});
        } else if d.agent_worktrees.is_empty() {
            prefs::row(ui, tr("prefs.no_agent_worktrees_created_yet"), None, 24.0, |_| {});
        }
        let entries = d.agent_worktrees.clone();
        for entry in &entries {
            let label = entry.branch.clone().unwrap_or_else(|| entry.path.display().to_string());
            let path = entry.path.display().to_string();
            prefs::row(ui, &label, Some(&path), 150.0, |ui| {
                if group_row_button(ui, ButtonKind::Secondary, tr("prefs.open_pane_here")) {
                    d.agent_open_requested = Some(entry.path.clone());
                }
            });
        }
    });
    prefs::note(ui, &tr_args("prefs.creates_a_git_worktree_for_a", &[("agent", &d.agent_launcher_label)]));
}

fn page_keybindings(ui: &mut egui::Ui, d: &mut Draft, ctx: &egui::Context) {
    let filter_id = Id::NULL.with("ms-kb-filter");
    let mut filter = ui.data(|data| data.get_temp::<String>(filter_id)).unwrap_or_default();
    if let Some(action) = d.keybinding_capture {
        prefs::banner(
            ui,
            Icon::Keyboard,
            monkeyshell_ui::theme::tokens(ctx).accent_text,
            &tr_args("prefs.waiting_shortcut", &[("action", &crate::palette::action_label(action))]),
        );
    } else if let Some((remapped, displaced)) = d.keybinding_last_swap {
        prefs::info_banner(
            ui,
            &tr_args(
                "prefs.swapped_shortcuts",
                &[("first", &crate::palette::action_label(remapped)), ("second", &crate::palette::action_label(displaced))],
            ),
        );
    }
    ui.add_space(metrics::SPACE_4);
    widgets::text_input(ui, &mut filter, tr("prefs.filter_shortcuts"));
    let needle = prefs::fold(&filter);
    ui.data_mut(|data| data.insert_temp(filter_id, filter));
    let mut shown = 0usize;
    prefs::group(ui, None, |ui| {
        for action in KeyAction::ALL {
            let label = crate::palette::action_label(action);
            let combo_text = d.keybindings.get(action).format();
            if !needle.is_empty() && !prefs::fold(&format!("{label} {combo_text}")).contains(&needle) {
                continue;
            }
            shown += 1;
            let is_capturing = d.keybinding_capture == Some(action);
            let keys = monkeyshell_ui::surfaces::shortcut_keys(&combo_text);
            let response = prefs::row(ui, &label, None, 220.0, |ui| {
                prefs::shortcut_button(ui, &keys, is_capturing, tr("prefs.press_a_key"), 220.0)
            });
            if response.clicked() {
                d.keybinding_last_swap = None;
                d.keybinding_capture = if is_capturing { None } else { Some(action) };
            }
        }
    });
    if shown == 0 {
        prefs::note(ui, tr("prefs.shortcut_none"));
    }
    if let Some(action) = d.keybinding_capture {
        let events = ctx.input(|input| input.events.clone());
        for event in &events {
            if let egui::Event::Key { key: egui::Key::Escape, pressed: true, .. } = event {
                d.keybinding_capture = None;
                break;
            }
            if let egui::Event::Key { key, pressed: true, repeat: false, modifiers, .. } = event
                && let Some(combo) = key_combo_from_egui_key(*key, *modifiers)
            {
                let displaced = d.keybindings.set(action, combo);
                d.keybinding_last_swap = displaced.map(|other| (action, other));
                d.keybinding_capture = None;
                break;
            }
        }
    }
}

fn plugin_status_chip(ui: &mut egui::Ui, plugin: &monkeyshell_plugin::Installed) {
    if !plugin.confirmed {
        widgets::chip(ui, ChipKind::Warning, tr("prefs.plugin_review"));
    } else if plugin.enabled {
        widgets::chip(ui, ChipKind::Success, tr("prefs.plugin_enabled"));
    } else {
        widgets::chip(ui, ChipKind::Neutral, tr("prefs.plugin_disabled"));
    }
}

fn plugin_card(ui: &mut egui::Ui, d: &mut Draft, plugin: &monkeyshell_plugin::Installed) {
    let tokens = monkeyshell_ui::theme::tokens(ui.ctx());
    let color = monkeyshell_ui::theme::color;
    let width = ui.available_width();
    let remove_id = Id::NULL.with(("ms-plugin-remove", plugin.manifest.id.as_str()));
    let confirming = ui.data(|data| data.get_temp::<bool>(remove_id)).unwrap_or(false);
    ui.add_space(metrics::SPACE_3);
    egui::Frame::new()
        .fill(color(tokens.s1))
        .stroke(egui::Stroke::new(1.0, color(tokens.line)))
        .corner_radius(egui::CornerRadius::same(metrics::RADIUS_POPOVER))
        .inner_margin(egui::Margin::same(14))
        .show(ui, |ui| {
            ui.set_width(width - 30.0);
            ui.spacing_mut().item_spacing = vec2(8.0, 6.0);
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new(&plugin.manifest.name)
                        .font(fonts::semibold(metrics::TEXT_TITLE))
                        .color(color(tokens.text1)),
                );
                ui.label(
                    egui::RichText::new(format!("v{}", plugin.manifest.version))
                        .font(fonts::body_sized(metrics::TEXT_CAPTION))
                        .color(color(tokens.text3)),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| plugin_status_chip(ui, plugin));
            });
            if !plugin.manifest.description.is_empty() {
                ui.add(
                    egui::Label::new(
                        egui::RichText::new(&plugin.manifest.description)
                            .font(fonts::body_sized(metrics::TEXT_SMALL))
                            .color(color(tokens.text2)),
                    )
                    .wrap(),
                );
            }
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
                if plugin.manifest.permissions.is_empty() {
                    widgets::chip(ui, ChipKind::Outline, tr("prefs.plugin_no_permissions"));
                }
                for permission in &plugin.manifest.permissions {
                    widgets::chip(ui, ChipKind::Outline, crate::labels::permission_text(*permission));
                }
            });
            for action in &plugin.manifest.actions {
                let text = match crate::plugins::shortcut_status_line(&d.plugin_shortcuts, plugin, action) {
                    Some(status) => format!("{} \u{b7} {status}", action.label),
                    None => action.label.clone(),
                };
                ui.add(
                    egui::Label::new(
                        egui::RichText::new(text).font(fonts::body_sized(metrics::TEXT_CAPTION)).color(color(tokens.text3)),
                    )
                    .wrap(),
                );
            }
            ui.add_space(2.0);
            ui.horizontal(|ui| {
                let mut enabled = plugin.enabled;
                if widgets::toggle(ui, &mut enabled).changed() {
                    d.plugin_toggle = Some((plugin.manifest.id.clone(), enabled));
                }
                ui.label(
                    egui::RichText::new(if plugin.enabled { tr("prefs.plugin_enabled") } else { tr("prefs.plugin_disabled") })
                        .font(fonts::body_sized(metrics::TEXT_SMALL))
                        .color(color(tokens.text2)),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if confirming {
                        if widgets::button(ui, ButtonKind::Secondary, tr("prefs.cancel")).clicked() {
                            ui.data_mut(|data| data.insert_temp(remove_id, false));
                        }
                        if widgets::button(ui, ButtonKind::Danger, tr("prefs.remove")).clicked() {
                            d.plugin_remove = Some(plugin.manifest.id.clone());
                            ui.data_mut(|data| data.insert_temp(remove_id, false));
                        }
                        ui.label(
                            egui::RichText::new(tr("prefs.plugin_remove_confirm"))
                                .font(fonts::body_sized(metrics::TEXT_SMALL))
                                .color(color(tokens.text1)),
                        );
                    } else {
                        if widgets::button(ui, ButtonKind::Ghost, tr("prefs.remove")).clicked() {
                            ui.data_mut(|data| data.insert_temp(remove_id, true));
                        }
                        if widgets::button(ui, ButtonKind::Secondary, tr("prefs.export")).clicked() {
                            d.plugin_export = Some(plugin.manifest.id.clone());
                        }
                    }
                });
            });
        });
}

fn page_plugins(ui: &mut egui::Ui, d: &mut Draft) {
    let tokens = monkeyshell_ui::theme::tokens(ui.ctx());
    let color = monkeyshell_ui::theme::color;
    if let Some(message) = d.plugin_message.clone() {
        prefs::info_banner(ui, &message);
    }
    if let Some(pending) = d.plugin_pending.clone() {
        ui.add_space(metrics::SPACE_3);
        egui::Frame::new()
            .fill(color(monkeyshell_ui::tokens::tinted_fill(tokens.s1, tokens.warning, 0.10, tokens.warning)))
            .stroke(egui::Stroke::new(1.0, color(tokens.warning).gamma_multiply(0.5)))
            .corner_radius(egui::CornerRadius::same(metrics::RADIUS_POPOVER))
            .inner_margin(egui::Margin::same(14))
            .show(ui, |ui| {
                ui.set_width(ui.available_width() - 2.0);
                ui.spacing_mut().item_spacing = vec2(8.0, 6.0);
                ui.label(
                    egui::RichText::new(tr_args("prefs.review_before_enabling", &[("name", &pending.name), ("version", &pending.version)]))
                        .font(fonts::semibold(metrics::TEXT_TITLE))
                        .color(color(tokens.text1)),
                );
                if !pending.author.is_empty() {
                    ui.label(
                        egui::RichText::new(tr_args("prefs.by_author", &[("author", &pending.author)]))
                            .font(fonts::body_sized(metrics::TEXT_SMALL))
                            .color(color(tokens.text2)),
                    );
                }
                if !pending.description.is_empty() {
                    ui.add(
                        egui::Label::new(
                            egui::RichText::new(&pending.description)
                                .font(fonts::body_sized(metrics::TEXT_SMALL))
                                .color(color(tokens.text2)),
                        )
                        .wrap(),
                    );
                }
                widgets::section_label(ui, tr("prefs.it_asks_to"));
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
                    if pending.permissions.is_empty() {
                        widgets::chip(ui, ChipKind::Outline, tr("prefs.plugin_no_permissions"));
                    }
                    for permission in &pending.permissions {
                        widgets::chip(ui, ChipKind::Outline, crate::labels::permission_text(*permission));
                    }
                });
                widgets::section_label(ui, tr("prefs.commands_it_can_run"));
                for action in &pending.actions {
                    let command = modal::truncate_to_width(
                        ui,
                        &format!("{}: {}", action.label, action.command.join(" ")),
                        egui::FontId::monospace(12.0),
                        ui.available_width(),
                    );
                    ui.label(egui::RichText::new(command).font(egui::FontId::monospace(12.0)).color(color(tokens.text1)));
                }
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    if widgets::button(ui, ButtonKind::Primary, tr("prefs.trust_and_enable")).clicked() {
                        d.plugin_confirm = true;
                    }
                    if widgets::button(ui, ButtonKind::Secondary, tr("prefs.cancel_and_remove")).clicked() {
                        d.plugin_cancel = true;
                    }
                });
            });
    }
    ui.add_space(metrics::SPACE_4);
    prefs::drop_zone(ui, |ui| {
        ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
        ui.horizontal(|ui| {
            let (rect, _) = ui.allocate_exact_size(vec2(18.0, 18.0), Sense::hover());
            monkeyshell_ui::icons::paint_in(ui.painter(), rect, Icon::Upload, color(tokens.text2));
            ui.add(
                egui::Label::new(
                    egui::RichText::new(tr("prefs.plugins_drop"))
                        .font(fonts::medium(metrics::TEXT_HEADING))
                        .color(color(tokens.text1)),
                )
                .wrap(),
            );
        });
        ui.label(
            egui::RichText::new(tr("prefs.plugins_drop_hint"))
                .font(fonts::body_sized(metrics::TEXT_SMALL))
                .color(color(tokens.text2)),
        );
        ui.horizontal(|ui| {
            let width = ui.available_width();
            ui.add(
                egui::TextEdit::singleline(&mut d.plugin_import_path)
                    .hint_text(prefs::hint_text(ui, tr("prefs.path_to_a_mcplugin_file_or")))
                    .desired_width(width - 96.0)
                    .margin(egui::Margin::symmetric(8, 5)),
            );
            if widgets::button(ui, ButtonKind::Primary, tr("prefs.import_2")).clicked() {
                d.plugin_import_requested = true;
            }
        });
    });
    if d.plugins_list.is_empty() {
        prefs::group(ui, Some(tr("prefs.installed_plugins")), |ui| {
            prefs::row(ui, tr("prefs.no_plugins_installed"), None, 24.0, |_| {});
        });
    } else {
        ui.add_space(metrics::SPACE_4);
        widgets::section_label(ui, tr("prefs.installed_plugins"));
        ui.add_space(-metrics::SPACE_1);
    }
    let installed = d.plugins_list.clone();
    for plugin in &installed {
        plugin_card(ui, d, plugin);
    }
    if !installed.is_empty() {
        prefs::group(ui, Some(tr("prefs.export")), |ui| {
            prefs::text_row(
                ui,
                tr("prefs.export_to"),
                None,
                &mut d.plugin_export_path,
                tr("prefs.file_path_empty_means_your_home"),
                230.0,
            );
        });
    }
    ui.add_space(metrics::SPACE_4);
}

fn page_about(ui: &mut egui::Ui, d: &mut Draft) {
    let tokens = monkeyshell_ui::theme::tokens(ui.ctx());
    let color = monkeyshell_ui::theme::color;
    ui.add_space(metrics::SPACE_5);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 16.0;
        ui.image((d.about_icon.0, vec2(64.0, 64.0)));
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            ui.add_space(8.0);
            ui.label(
                egui::RichText::new(tr("prefs.monkeyshell"))
                    .font(fonts::semibold(metrics::TEXT_DISPLAY))
                    .color(color(tokens.text1)),
            );
            ui.label(
                egui::RichText::new(about_version_label())
                    .font(fonts::body_sized(metrics::TEXT_BODY))
                    .color(color(tokens.text2)),
            );
        });
    });
    prefs::group(ui, None, |ui| {
        prefs::row(ui, tr("prefs.about_repository"), None, 260.0, |ui| {
            ui.add(egui::Hyperlink::from_label_and_url(
                egui::RichText::new(ABOUT_REPOSITORY).font(fonts::body_sized(metrics::TEXT_BODY)),
                format!("https://{ABOUT_REPOSITORY}"),
            ));
        });
        prefs::row(ui, tr("prefs.about_license"), None, 260.0, |ui| {
            ui.label(
                egui::RichText::new("MIT / Apache-2.0")
                    .font(fonts::body_sized(metrics::TEXT_BODY))
                    .color(color(tokens.text2)),
            );
        });
    });
    ui.add_space(metrics::SPACE_4);
}

fn render_page(ui: &mut egui::Ui, d: &mut Draft, ctx: &egui::Context) {
    if let Some(notice) = d.config_notice.clone() {
        prefs::warn_banner(ui, &tr_args("prefs.config_problem", &[("notice", &notice)]));
    }
    match d.section {
        PreferencesSection::Global => page_global(ui, d),
        PreferencesSection::Appearance => crate::appearance_prefs::show(ui, &mut d.appearance, &mut d.palette_preset_selected),
        PreferencesSection::Terminal => page_terminal(ui, d),
        PreferencesSection::Features => page_features(ui, d),
        PreferencesSection::Profiles => page_profiles(ui, d),
        PreferencesSection::Layouts => page_layouts(ui, d),
        PreferencesSection::Agents => page_agents(ui, d),
        PreferencesSection::Keybindings => page_keybindings(ui, d, ctx),
        PreferencesSection::Plugins => page_plugins(ui, d),
        PreferencesSection::Ssh => crate::ssh_prefs::show(ui, &mut d.ssh_hosts),
        PreferencesSection::About => page_about(ui, d),
    }
    ui.add_space(metrics::SPACE_5);
}

fn search_results_view(ui: &mut egui::Ui, d: &mut Draft, hits: &[usize], selected: &mut usize, activate: &mut Option<usize>) {
    let tokens = monkeyshell_ui::theme::tokens(ui.ctx());
    let color = monkeyshell_ui::theme::color;
    ui.add_space(metrics::SPACE_3);
    if hits.is_empty() {
        let width = ui.available_width();
        let (rect, _) = ui.allocate_exact_size(vec2(width, 120.0), Sense::hover());
        let shown: String = d.query.trim().chars().take(40).collect();
        ui.painter().text(
            rect.center() - vec2(0.0, 10.0),
            egui::Align2::CENTER_CENTER,
            tr_args("prefs.search_none", &[("query", &shown)]),
            fonts::body_sized(metrics::TEXT_HEADING),
            color(tokens.text2),
        );
        ui.painter().text(
            rect.center() + vec2(0.0, 12.0),
            egui::Align2::CENTER_CENTER,
            tr("prefs.search_none_hint"),
            fonts::body_sized(metrics::TEXT_CAPTION),
            color(tokens.text3),
        );
        return;
    }
    for (position, index) in hits.iter().enumerate() {
        let item = SETTINGS[*index];
        let page = tr_dyn_key(PAGE_KEYS[item.page]);
        let response = prefs::result_row(ui, page, tr_dyn_key(item.label), item.desc.map(tr_dyn_key), position == *selected);
        if response.clicked() {
            *activate = Some(*index);
        }
        if response.hovered() && ui.input(|input| input.pointer.delta() != egui::Vec2::ZERO) {
            *selected = position;
        }
    }
}

fn tr_dyn_key(key: &'static str) -> &'static str {
    i18n::tr_in(i18n::language(), key)
}

impl App {
    pub(crate) fn update_preferences_panel(&mut self) -> Option<egui::FullOutput> {
        if !self.preferences_open {
            return None;
        }
        let window = self.window?;
        let renderer = self.renderer.as_mut()?;
        let raw_input = renderer.egui_take_input(window);
        let ctx = renderer.egui_context();

        let plugins_list = self.plugin_store.list();
        let focused_pane_cwd = self
            .tabs
            .get(self.active_tab)
            .map(|tab| tab.focused)
            .and_then(|id| self.panes.get(&id))
            .and_then(|pane| pane.vt.cwd())
            .map(PathBuf::from)
            .or_else(|| std::env::current_dir().ok())
            .unwrap_or_else(|| PathBuf::from("."));
        let agent_repo_root =
            (self.preferences_section == PreferencesSection::Agents).then(|| agent_worktree::repo_toplevel(&focused_pane_cwd)).flatten();
        let agent_worktrees = agent_repo_root.as_deref().map(agent_worktree::list_agent_worktrees).unwrap_or_default();
        let agent_launcher_options: Vec<(String, String)> = self
            .config
            .agents
            .known
            .iter()
            .filter(|profile| profile.enabled)
            .map(|profile| (profile.id.clone(), profile.label.clone()))
            .collect();
        let launcher_profile = self.config.agents.launcher_profile();
        let agent_launcher_missing_binary = (self.preferences_section == PreferencesSection::Agents)
            .then_some(launcher_profile)
            .flatten()
            .and_then(agent_worktree::launch_binary)
            .filter(|binary| !monkeyshell_panel::binary_is_available(binary));
        let layouts_dir = layouts_dir_for(&self.config_path);
        let about_texture = self.about_icon_texture.get_or_insert_with(|| {
            ctx.load_texture(
                "monkeyshell-about-icon-64",
                egui::ColorImage::from_rgba_unmultiplied([64, 64], ABOUT_ICON_RGBA),
                egui::TextureOptions::LINEAR,
            )
        });
        let about_icon = (about_texture.id(), about_texture.resolution_vec2());

        let mut d = Draft {
            section: self.preferences_section,
            query: std::mem::take(&mut self.preferences_query),
            keybindings: self.config.keybindings.clone(),
            keybinding_capture: self.keybinding_capture,
            keybinding_last_swap: self.keybinding_last_swap,
            font_size: self.config.font_size,
            ligatures: self.config.font.ligatures,
            opacity: self.config.colors.background_opacity,
            foreground: rgb(self.config.colors.foreground),
            background: rgb(self.config.colors.background),
            divider: rgb(self.config.colors.divider_color),
            focus_border: rgb(self.config.colors.focus_border_color),
            selection: self.config.colors.selection_background.map(rgb),
            features: self.config.features,
            terminal: self.config.terminal.clone(),
            completion: self.config.completion,
            mcp: self.config.mcp,
            session: self.config.session,
            appearance: self.config.appearance,
            palette_preset_selected: self.palette_preset_selected,
            assistant_model_text: self.config.assistant.model.clone().unwrap_or_default(),
            assistant_show_usage: self.config.assistant.show_usage,
            assistant_enabled: self.config.assistant.enabled,
            assistant_provider_index: assistant_provider_index(&self.config.assistant.provider),
            assistant_confirm: self.config.assistant.confirm_before_send,
            assistant_ack_tools: self.config.assistant.acknowledge_tool_access,
            assistant_reply_language: self.config.assistant.reply_language.clone(),
            ui_language: self.config.ui.language,
            ui_toasts: self.config.ui.toasts,
            updates_check: self.config.updates.check,
            config_notice: self.config_notice.as_ref().map(crate::config_issue_text),
            terminal_issues: crate::terminal_prefs::validate(&self.config.terminal),
            plugin_shortcuts: crate::plugins::resolve_shortcuts(&plugins_list, &self.config.keybindings),
            plugins_list,
            plugin_pending: self.plugin_pending.clone(),
            plugin_message: self.plugin_message.clone(),
            plugin_import_path: self.plugin_import_path.clone(),
            plugin_export_path: self.plugin_export_path.clone(),
            plugin_toggle: None,
            plugin_remove: None,
            plugin_export: None,
            plugin_import_requested: false,
            plugin_confirm: false,
            plugin_cancel: false,
            layout_name_input: self.layout_name_input.clone(),
            saved_layout_names: saved_layouts::list_layout_names(&layouts_dir),
            save_layout_requested: false,
            load_layout_requested: None,
            agent_branch_input: self.agent_branch_input.clone(),
            agent_task_input: self.agent_task_input.clone(),
            agent_worktree_error: self.agent_worktree_error.clone(),
            agent_launcher: self.config.agents.launcher.clone(),
            agent_launcher_options,
            agent_launcher_label: launcher_profile.map(|profile| profile.label.clone()).unwrap_or_else(|| self.config.agents.launcher.clone()),
            agent_launcher_known: launcher_profile.is_some(),
            agent_launcher_prompt: launcher_profile.is_some_and(|profile| profile.initial_prompt),
            agent_launcher_missing_binary,
            agent_repo_root,
            agent_worktrees,
            agent_create_requested: false,
            agent_open_requested: None,
            ssh_hosts: self.config.ssh.hosts.clone(),
            profiles: monkeyshell_config::list_profiles(&self.profiles_dir),
            active_profile: self.config.active_profile.clone(),
            profile_new_name: self.profile_new_name.clone(),
            profile_rename_target: self.profile_rename_target.clone(),
            profile_rename_name: self.profile_rename_name.clone(),
            profile_action: None,
            about_icon,
        };
        let was_capturing = d.keybinding_capture.is_some();
        let focus_search = self.preferences_focus_search;
        let mut should_close = false;

        let full_output = ctx.run_pass(raw_input, |ctx| {
            let popup_open = egui::Popup::is_any_open(ctx);
            let mut page_delta: isize = 0;
            let mut want_search_focus = focus_search;
            let search_id = prefs::search_id();
            let focused = ctx.memory(|memory| memory.focused());
            let results_mode = !d.query.trim().is_empty();
            let mut result_step: isize = 0;
            let mut result_enter = false;
            if !was_capturing {
                ctx.input_mut(|input| {
                    if input.consume_key(Modifiers::CTRL | Modifiers::SHIFT, Key::Tab) {
                        page_delta -= 1;
                    } else if input.consume_key(Modifiers::CTRL, Key::Tab) {
                        page_delta += 1;
                    }
                    if input.consume_key(Modifiers::CTRL, Key::F) {
                        want_search_focus = true;
                    }
                    let list_focus = focused.is_none() || focused == Some(search_id);
                    if list_focus && !popup_open {
                        if input.consume_key(Modifiers::NONE, Key::ArrowDown) {
                            if results_mode { result_step += 1 } else { page_delta += 1 }
                        }
                        if input.consume_key(Modifiers::NONE, Key::ArrowUp) {
                            if results_mode { result_step -= 1 } else { page_delta -= 1 }
                        }
                        if results_mode && input.consume_key(Modifiers::NONE, Key::Enter) {
                            result_enter = true;
                        }
                    }
                });
            }
            if page_delta != 0 {
                d.section = PreferencesSection::from_index(prefs::step_page(d.section.index(), page_delta, PreferencesSection::ALL.len()));
            }
            let lang: Lang = i18n::language();
            let hits = if results_mode { prefs::search_settings(lang, SETTINGS, &PAGE_KEYS, &d.query) } else { Vec::new() };
            let selected_id = Id::NULL.with("ms-prefs-result-selected");
            let mut selected: usize = ctx.data(|data| data.get_temp::<usize>(selected_id)).unwrap_or(0);
            if hits.is_empty() {
                selected = 0;
            } else {
                selected = (selected as isize + result_step).clamp(0, hits.len() as isize - 1) as usize;
            }
            let mut activate: Option<usize> = (result_enter && !hits.is_empty()).then(|| hits[selected]);

            let out = modal::show(ctx, Id::NULL.with("ms-prefs"), ModalKind::Preferences, |ui, inner| {
                let width = inner.x;
                let nav_w = prefs::nav_width(width);
                let compact = prefs::nav_is_compact(width);
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
                    modal::left_panel(ui, nav_w, inner.y, |ui| {
                        ui.add_space(14.0);
                        if !compact {
                            ui.horizontal(|ui| {
                                ui.add_space(12.0);
                                prefs::search_field(ui, &mut d.query, want_search_focus, nav_w - 24.0 - 1.0);
                            });
                            ui.add_space(10.0);
                        }
                        ui.horizontal(|ui| {
                            ui.add_space(10.0);
                            ui.vertical(|ui| {
                                ui.spacing_mut().item_spacing.y = 2.0;
                                for candidate in PreferencesSection::ALL {
                                    let active = candidate == d.section && !results_mode;
                                    let response = prefs::nav_item(ui, candidate.icon(), candidate.label(), active, nav_w - 20.0 - 1.0, compact);
                                    if response.clicked() {
                                        d.section = candidate;
                                        d.query.clear();
                                    }
                                }
                            });
                        });
                        let tail = tr_args("prefs.version", &[("version", env!("CARGO_PKG_VERSION"))]);
                        let theme_tokens = monkeyshell_ui::theme::tokens(ui.ctx());
                        ui.painter().text(
                            egui::pos2(
                                ui.max_rect().left() + if compact { nav_w / 2.0 } else { 20.0 },
                                ui.max_rect().bottom() - 18.0,
                            ),
                            if compact { egui::Align2::CENTER_CENTER } else { egui::Align2::LEFT_CENTER },
                            if compact { format!("v{}", env!("CARGO_PKG_VERSION")) } else { tail },
                            fonts::body_sized(metrics::TEXT_CAPTION),
                            monkeyshell_ui::theme::color(theme_tokens.text3),
                        );
                    });
                    let content_w = width - nav_w;
                    ui.allocate_ui_with_layout(vec2(content_w, inner.y), egui::Layout::top_down(egui::Align::Min), |ui| {
                        let theme_tokens = monkeyshell_ui::theme::tokens(ui.ctx());
                        let area = ui.max_rect();
                        let header_h = 84.0;
                        let title = if results_mode { tr("prefs.search_results").to_string() } else { d.section.label().to_string() };
                        let subtitle = if results_mode {
                            tr_args("prefs.search_results_for", &[("query", d.query.trim())])
                        } else {
                            d.section.subtitle().to_string()
                        };
                        let mut head = ui.new_child(
                            UiBuilder::new()
                                .max_rect(Rect::from_min_max(
                                    egui::pos2(area.left() + prefs::PAGE_PAD, area.top()),
                                    egui::pos2(area.right() - prefs::PAGE_PAD - 36.0, area.top() + header_h),
                                ))
                                .layout(egui::Layout::top_down(egui::Align::Min)),
                        );
                        prefs::page_header(&mut head, &title, &subtitle);
                        let mut close_ui = ui.new_child(
                            UiBuilder::new()
                                .max_rect(Rect::from_min_size(egui::pos2(area.right() - 40.0, area.top() + 12.0), vec2(28.0, 28.0)))
                                .layout(egui::Layout::top_down(egui::Align::Min)),
                        );
                        if widgets::icon_button(&mut close_ui, Icon::X, tr("common.close")).clicked() {
                            should_close = true;
                        }
                        let line_y = area.top() + header_h;
                        ui.painter().hline(
                            area.x_range(),
                            line_y,
                            egui::Stroke::new(1.0, monkeyshell_ui::theme::color(theme_tokens.line)),
                        );
                        let body_rect = Rect::from_min_max(egui::pos2(area.left(), line_y + 1.0), area.max);
                        let mut body = ui.new_child(
                            UiBuilder::new().max_rect(body_rect).layout(egui::Layout::top_down(egui::Align::Min)),
                        );
                        let page_w = prefs::page_content_width(width);
                        egui::ScrollArea::vertical()
                            .id_salt(("ms-prefs-page", if results_mode { 99 } else { d.section.index() }))
                            .max_height(body_rect.height())
                            .min_scrolled_height(body_rect.height())
                            .auto_shrink([false, false])
                            .show(&mut body, |ui| {
                                ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
                                ui.horizontal_top(|ui| {
                                    ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
                                    ui.add_space(prefs::PAGE_PAD);
                                    ui.vertical(|ui| {
                                        ui.set_width(page_w);
                                        if results_mode {
                                            search_results_view(ui, &mut d, &hits, &mut selected, &mut activate);
                                        } else {
                                            render_page(ui, &mut d, ctx);
                                        }
                                    });
                                });
                            });
                    });
                });
            });
            ctx.data_mut(|data| data.insert_temp(selected_id, selected));
            if let Some(index) = activate {
                d.section = PreferencesSection::from_index(SETTINGS[index].page);
                d.query.clear();
            }
            if out.dismissed && !was_capturing && !popup_open {
                if results_mode && activate.is_none() {
                    d.query.clear();
                } else {
                    should_close = true;
                }
            }
        });
        renderer.egui_handle_platform_output(window, full_output.platform_output.clone());

        self.preferences_focus_search = false;
        self.preferences_query = d.query.clone();
        self.preferences_section = d.section;
        self.apply_preferences_draft(d, &mut should_close);
        if should_close {
            self.close_preferences();
        } else {
            self.preferences_dirty = true;
        }
        Some(full_output)
    }

    fn apply_preferences_draft(&mut self, d: Draft, _should_close: &mut bool) {
        self.profile_new_name = d.profile_new_name;
        self.profile_rename_target = d.profile_rename_target;
        self.profile_rename_name = d.profile_rename_name;
        self.keybinding_capture = d.keybinding_capture;
        self.keybinding_last_swap = d.keybinding_last_swap;
        if d.keybindings != self.config.keybindings {
            self.config.keybindings = d.keybindings;
        }
        if d.features != self.config.features {
            self.config.features = d.features;
        }
        let new_model = Some(d.assistant_model_text).filter(|m| !m.trim().is_empty());
        if new_model != self.config.assistant.model {
            self.config.assistant.model = new_model;
        }
        if d.assistant_show_usage != self.config.assistant.show_usage {
            self.config.assistant.show_usage = d.assistant_show_usage;
        }
        if d.assistant_confirm != self.config.assistant.confirm_before_send {
            self.config.assistant.confirm_before_send = d.assistant_confirm;
        }
        if d.assistant_ack_tools != self.config.assistant.acknowledge_tool_access {
            self.config.assistant.acknowledge_tool_access = d.assistant_ack_tools;
        }
        if let Some(provider) = ASSISTANT_PROVIDERS.get(d.assistant_provider_index)
            && *provider != self.config.assistant.provider
        {
            self.config.assistant.provider = (*provider).to_string();
        }
        if d.assistant_enabled != self.config.assistant.enabled {
            self.config.assistant.enabled = d.assistant_enabled;
        }
        if d.assistant_reply_language != self.config.assistant.reply_language {
            self.config.assistant.reply_language = d.assistant_reply_language;
        }
        let new_launcher = d.agent_launcher.trim().to_string();
        if new_launcher != self.config.agents.launcher {
            self.config.agents.launcher = new_launcher;
        }
        self.layout_name_input = d.layout_name_input;
        self.agent_branch_input = d.agent_branch_input;
        self.agent_task_input = d.agent_task_input;
        self.plugin_import_path = d.plugin_import_path;
        self.plugin_export_path = d.plugin_export_path.clone();

        if d.plugin_confirm {
            self.confirm_pending_plugin();
        }
        if d.plugin_cancel {
            self.cancel_pending_plugin();
        }
        if let Some((id, enabled)) = d.plugin_toggle {
            self.set_plugin_enabled(&id, enabled);
        }
        if let Some(id) = d.plugin_remove {
            self.remove_plugin(&id);
        }
        if let Some(id) = d.plugin_export {
            self.export_plugin(&id, &d.plugin_export_path);
        }
        if d.plugin_import_requested {
            let path = PathBuf::from(self.plugin_import_path.trim());
            self.plugin_import_path.clear();
            self.import_plugin(&path);
        }
        if d.save_layout_requested {
            let name = self.layout_name_input.trim().to_string();
            if !name.is_empty() {
                self.save_current_layout_as(name);
            }
        }
        if let Some(name) = d.load_layout_requested {
            self.load_saved_layout(&name);
        }
        if d.agent_create_requested {
            let branch = self.agent_branch_input.trim().to_string();
            let task = self.agent_task_input.trim().to_string();
            self.request_agent_worktree(&branch, &task);
        }
        if let Some(path) = d.agent_open_requested {
            self.open_pane_for_worktree(path, "");
        }

        self.palette_preset_selected = d.palette_preset_selected;
        let mut appearance = d.appearance;
        appearance.inactive_pane_dim = monkeyshell_config::clamp_inactive_pane_dim(appearance.inactive_pane_dim);
        appearance.cursor.blink_interval_ms = monkeyshell_config::clamp_blink_interval_ms(appearance.cursor.blink_interval_ms as i64);
        if appearance != self.config.appearance {
            self.config.appearance = appearance;
            self.apply_appearance_change();
        }

        if d.mcp != self.config.mcp {
            self.config.mcp = d.mcp;
        }
        if d.completion != self.config.completion {
            self.config.completion = d.completion;
            self.close_completion();
        }
        if d.session != self.config.session {
            self.config.session = d.session;
        }
        if d.terminal != self.config.terminal {
            self.config.terminal = d.terminal.sanitized();
            self.config.features.bell_flash = self.config.terminal.bell.visual;
            self.apply_terminal_change();
        }
        let new_font_size = monkeyshell_config::clamp_font_size(d.font_size);
        if new_font_size != self.config.font_size {
            self.apply_font_size_change(new_font_size);
        }

        if d.ligatures != self.config.font.ligatures {
            self.config.font.ligatures = d.ligatures;
            self.preferences_dirty = true;
        }

        let new_opacity = monkeyshell_config::clamp_opacity(d.opacity);
        let new_foreground = to_rgb(d.foreground);
        let new_background = to_rgb(d.background);
        let new_divider = to_rgb(d.divider);
        let new_focus_border = to_rgb(d.focus_border);
        let new_selection = d.selection.map(to_rgb);
        let colors_changed = new_opacity != self.config.colors.background_opacity
            || new_foreground != self.config.colors.foreground
            || new_background != self.config.colors.background
            || new_divider != self.config.colors.divider_color
            || new_focus_border != self.config.colors.focus_border_color
            || new_selection != self.config.colors.selection_background;
        if colors_changed {
            self.config.colors.background_opacity = new_opacity;
            self.config.colors.foreground = new_foreground;
            self.config.colors.background = new_background;
            self.config.colors.divider_color = new_divider;
            self.config.colors.focus_border_color = new_focus_border;
            self.config.colors.selection_background = new_selection;
            self.apply_colors_change();
        }

        if d.ssh_hosts != self.config.ssh.hosts {
            self.config.ssh.hosts = d.ssh_hosts;
            let _ = self.config.save(&self.config_path);
        }
        if let Some(action) = d.profile_action {
            self.handle_profile_action(action);
        }
        if d.updates_check != self.config.updates.check {
            self.config.updates.check = d.updates_check;
            self.preferences_dirty = true;
        }
        if d.ui_toasts != self.config.ui.toasts {
            self.config.ui.toasts = d.ui_toasts;
        }
        if d.ui_language != self.config.ui.language {
            self.set_ui_language(d.ui_language);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use monkeyshell_ui::i18n::catalog;

    #[test]
    fn every_search_entry_points_at_real_keys_in_both_languages() {
        for lang in Lang::ALL {
            for item in SETTINGS {
                assert!(catalog(lang).contains_key(item.label), "{lang:?} missing {}", item.label);
                if let Some(desc) = item.desc {
                    assert!(catalog(lang).contains_key(desc), "{lang:?} missing {desc}");
                }
                assert!(item.page < PAGE_KEYS.len());
            }
            for key in PAGE_KEYS {
                assert!(catalog(lang).contains_key(key), "{lang:?} missing {key}");
            }
        }
    }

    #[test]
    fn page_keys_follow_the_section_order() {
        for (index, section) in PreferencesSection::ALL.iter().enumerate() {
            assert_eq!(section.index(), index);
            assert_eq!(PreferencesSection::from_index(index), *section);
            assert_eq!(tr_dyn_key(PAGE_KEYS[index]), section.label());
        }
        assert_eq!(PreferencesSection::from_index(11), PreferencesSection::Global);
    }

    #[test]
    fn the_settings_index_finds_rows_in_both_languages() {
        let hits = prefs::search_settings(Lang::En, SETTINGS, &PAGE_KEYS, "font size");
        assert!(hits.iter().any(|i| SETTINGS[*i].label == "prefs.font_size"));
        let hits = prefs::search_settings(Lang::Es, SETTINGS, &PAGE_KEYS, "tamano fuente");
        assert!(hits.iter().any(|i| SETTINGS[*i].label == "prefs.font_size"));
        let hits = prefs::search_settings(Lang::Es, SETTINGS, &PAGE_KEYS, "campana");
        assert!(hits.iter().any(|i| SETTINGS[*i].page == 2));
        let hits = prefs::search_settings(Lang::En, SETTINGS, &PAGE_KEYS, "bell");
        assert!(hits.iter().any(|i| SETTINGS[*i].label == "prefs.play_the_system_bell_sound"));
    }

    #[test]
    fn the_provider_index_maps_known_providers_and_flags_any_other() {
        assert_eq!(assistant_provider_index("auto"), 0);
        assert_eq!(assistant_provider_index("opencode"), 2);
        assert_eq!(assistant_provider_index("custom"), 3);
        assert_eq!(assistant_provider_index("codex"), ASSISTANT_PROVIDERS.len());
    }

    #[test]
    fn the_in_window_notices_switch_is_searchable_on_the_features_page_in_both_languages() {
        for (lang, query) in [(Lang::En, "in-window notices"), (Lang::Es, "avisos dentro")] {
            let hits = prefs::search_settings(lang, SETTINGS, &PAGE_KEYS, query);
            assert!(hits.iter().any(|i| SETTINGS[*i].label == "prefs.in_window_notices" && SETTINGS[*i].page == 3));
        }
    }
}
