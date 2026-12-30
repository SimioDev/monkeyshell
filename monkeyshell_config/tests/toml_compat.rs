use monkeyshell_config::{
    Appearance, BellSettings, Config, CursorSettings, CursorShapeSetting, ExitAction, FocusMode, KeyAction, KeyCombo,
    PALETTE_PRESETS, TerminalSettings, UnfocusedCursor, load_profile, save_profile,
};
use monkeyshell_vt::{DEFAULT_PALETTE, Rgb};
use std::time::{SystemTime, UNIX_EPOCH};

const USER_FILE: &str = r##"# my terminal
font_family = 'Fira Code'
font_size = 15
active_profile = "work"

[colors]
background = "#1e1e2e"
foreground = "#cdd6f4"
background_opacity = 0.85
selection_background = "#44475a"
divider_color = "#585b70"
focus_border_color = "#89b4fa"

[keybindings]
new_tab = "ctrl+shift+t"
close_tab = "Ctrl+Shift+W"

[features]
bell_flash = false
long_command_seconds = 45
pane_branch = true

[claude]
model = "opus"
show_usage = false
"##;

fn tmp_path(tag: &str) -> std::path::PathBuf {
    let nanos = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
    let dir = std::env::temp_dir().join(format!("monkeyshell_toml_compat_{tag}_{nanos}"));
    std::fs::create_dir_all(&dir).unwrap();
    dir.join("monkeyshell.toml")
}

#[test]
fn a_config_written_by_an_older_release_loads_with_every_section_intact() {
    let path = tmp_path("user_file");
    std::fs::write(&path, USER_FILE).unwrap();
    let (config, status) = Config::load_with_status(&path);
    assert_eq!(status, None);
    assert_eq!(config.font_family, "Fira Code");
    assert_eq!(config.font_size, 15.0);
    assert_eq!(config.active_profile.as_deref(), Some("work"));
    assert_eq!(config.colors.background_opacity, 0.85);
    assert_eq!(config.colors.selection_background.map(|c| (c.r, c.g, c.b)), Some((0x44, 0x47, 0x5a)));
    assert!(!config.features.bell_flash);
    assert!(config.features.pane_branch);
    assert_eq!(config.features.long_command_seconds, 45);
    assert_eq!(config.assistant.model.as_deref(), Some("opus"));
    assert!(!config.assistant.show_usage);
    assert!(config.assistant.enabled);
    assert_eq!(
        config.keybindings.get(KeyAction::NewTab).format(),
        KeyCombo::parse("ctrl+shift+t").unwrap().format()
    );
    std::fs::remove_dir_all(path.parent().unwrap()).ok();
}

#[test]
fn saved_output_is_byte_for_byte_stable_and_reloads_to_the_same_config() {
    let path = tmp_path("stable");
    std::fs::write(&path, USER_FILE).unwrap();
    let config = Config::load_or_default(&path);
    config.save(&path).unwrap();
    let written = std::fs::read_to_string(&path).unwrap();
    assert_eq!(written, golden_saved());
    assert_eq!(Config::load_or_default(&path), config);
    std::fs::remove_dir_all(path.parent().unwrap()).ok();
}

#[test]
fn malformed_files_still_fall_back_to_defaults_with_a_message() {
    let path = tmp_path("malformed");
    for text in ["font_size = = 3", "[colors\nbackground = \"x\"", "font_size = \"big\"", "\u{0}\u{1}"] {
        std::fs::write(&path, text).unwrap();
        let (config, status) = Config::load_with_status(&path);
        assert_eq!(config, Config::default());
        assert!(status.is_some(), "{text:?}");
    }
    std::fs::remove_dir_all(path.parent().unwrap()).ok();
}

fn golden_saved() -> String {
    GOLDEN_SAVED.replace("login_shell = false", &format!("login_shell = {}", cfg!(target_os = "macos")))
}

const GOLDEN_SAVED: &str = r##"font_family = "Fira Code"
font_size = 15.0
active_profile = "work"

[colors]
background = "#1e1e2e"
foreground = "#cdd6f4"
background_opacity = 0.85
selection_background = "#44475a"
divider_color = "#585b70"
focus_border_color = "#89b4fa"

[keybindings]
ask_assistant = "ctrl+shift+y"
clear_scrollback = "ctrl+shift+k"
close_pane = "ctrl+shift+w"
complete_env = "ctrl+shift+i"
copy_last_output = "ctrl+shift+l"
copy_selection = "ctrl+shift+c"
move_tab_left = "ctrl+shift+pageup"
move_tab_right = "ctrl+shift+pagedown"
new_tab = "ctrl+shift+t"
next_attention = "ctrl+shift+h"
next_prompt = "ctrl+shift+n"
next_tab = "ctrl+pagedown"
open_palette = "ctrl+shift+space"
open_preferences = "ctrl+shift+p"
open_search = "ctrl+shift+f"
paste_clipboard = "ctrl+shift+v"
prev_prompt = "ctrl+shift+z"
prev_tab = "ctrl+pageup"
rename_tab = "ctrl+shift+r"
select_all = "ctrl+shift+a"
select_last_output = "ctrl+shift+s"
show_agents = "ctrl+shift+d"
show_changes = "ctrl+shift+j"
split_horizontal = "ctrl+shift+o"
split_vertical = "ctrl+shift+e"
toggle_broadcast = "ctrl+shift+g"
toggle_broadcast_group_member = "ctrl+shift+b"
toggle_fullscreen = "f11"
toggle_zoom = "ctrl+shift+x"
zoom_in = "ctrl+="
zoom_out = "ctrl+-"
zoom_reset = "ctrl+0"

[features]
agent_status_indicator = true
external_input_flash = true
bell_flash = false
agent_notifications = true
agent_notify_done = true
agent_notify_blocked = true
agent_notify_error = true
clickable_urls = true
control_socket = true
pane_titlebar = true
pane_branch = true
long_command_notifications = true
long_command_seconds = 45
config_hot_reload = true

[assistant]
provider = "claude"
model = "opus"
show_usage = false
enabled = true
confirm_before_send = true
acknowledge_tool_access = false

[terminal]
shell = ""
login_shell = false
command = ""
working_directory = ""
scrollback_lines = 10000
scroll_on_output = false
scroll_on_keystroke = true
exit_action = "close"
bell = ["none"]
copy_on_selection = true
smart_copy = false
disable_mouse_paste = false
word_chars = "-,./?%&#:_=+@~"
confirm_close_running = true
focus = "click"
ime = true
paste_images = "path"
scrollbar = "auto"
"##;

#[test]
fn floats_written_in_the_widened_f32_form_of_older_releases_load_to_the_same_value() {
    let path = tmp_path("widened");
    std::fs::write(&path, GOLDEN_SAVED.replace("0.85", "0.8500000238418579")).unwrap();
    let old = Config::load_or_default(&path);
    std::fs::write(&path, GOLDEN_SAVED).unwrap();
    let new = Config::load_or_default(&path);
    assert_eq!(old, new);
    assert_eq!(new.colors.background_opacity, 0.85);
    std::fs::remove_dir_all(path.parent().unwrap()).ok();
}

#[test]
fn an_old_file_without_the_terminal_section_gets_the_documented_defaults() {
    let path = tmp_path("old_no_terminal");
    std::fs::write(&path, "font_size = 14\n").unwrap();
    let (config, status) = Config::load_with_status(&path);
    assert_eq!(status, None);
    assert_eq!(config.terminal, TerminalSettings::default());
    let terminal = &config.terminal;
    assert_eq!(terminal.shell, "");
    assert_eq!(terminal.login_shell, cfg!(target_os = "macos"));
    assert_eq!(terminal.command, "");
    assert_eq!(terminal.working_directory, "");
    assert_eq!(terminal.scrollback_lines, 10_000);
    assert!(!terminal.scroll_on_output);
    assert!(terminal.scroll_on_keystroke);
    assert_eq!(terminal.exit_action, ExitAction::Close);
    assert_eq!(terminal.bell, BellSettings { visual: true, audible: false, urgent: false });
    assert!(terminal.copy_on_selection && !terminal.smart_copy && !terminal.disable_mouse_paste);
    assert_eq!(terminal.word_chars, "-,./?%&#:_=+@~");
    assert!(terminal.confirm_close_running);
    assert_eq!(terminal.focus, FocusMode::Click);
    assert!(terminal.ime);
    std::fs::remove_dir_all(path.parent().unwrap()).ok();
}

#[test]
fn legacy_bell_flash_false_without_a_bell_key_keeps_the_flash_off() {
    let path = tmp_path("legacy_bell");
    std::fs::write(&path, "[features]\nbell_flash = false\n").unwrap();
    let config = Config::load_or_default(&path);
    assert!(config.terminal.bell.is_none());
    assert!(!config.features.bell_flash);
    std::fs::remove_dir_all(path.parent().unwrap()).ok();
}

#[test]
fn an_explicit_bell_list_wins_over_the_legacy_flag() {
    let path = tmp_path("bell_list");
    std::fs::write(&path, "[features]\nbell_flash = false\n[terminal]\nbell = [\"visual\", \"audible\"]\n").unwrap();
    let config = Config::load_or_default(&path);
    assert_eq!(config.terminal.bell, BellSettings { visual: true, audible: true, urgent: false });
    assert!(config.features.bell_flash);
    std::fs::remove_dir_all(path.parent().unwrap()).ok();
}

#[test]
fn a_fully_customised_terminal_section_round_trips() {
    let path = tmp_path("terminal_round_trip");
    let config = Config {
        terminal: TerminalSettings {
        shell: "/bin/zsh".into(),
        login_shell: true,
        command: "htop".into(),
        working_directory: "~/work".into(),
        scrollback_lines: 0,
        scroll_on_output: true,
        scroll_on_keystroke: false,
        exit_action: ExitAction::Restart,
        bell: BellSettings { visual: false, audible: true, urgent: true },
        copy_on_selection: true,
        smart_copy: true,
        disable_mouse_paste: true,
        word_chars: "-_".into(),
        confirm_close_running: false,
        focus: FocusMode::Sloppy,
        ime: false,
        paste_images: monkeyshell_config::PasteImages::Off,
        scrollbar: monkeyshell_config::ScrollbarMode::Always,
        },
        ..Config::default()
    };
    config.save(&path).unwrap();
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(text.contains("\"audible\"") && text.contains("\"urgent\""));
    assert_eq!(Config::load_or_default(&path), {
        let mut expected = config.clone();
        expected.features.bell_flash = false;
        expected
    });
    std::fs::remove_dir_all(path.parent().unwrap()).ok();
}

#[test]
fn a_malformed_terminal_section_never_discards_the_rest_of_the_file() {
    let path = tmp_path("terminal_malformed");
    std::fs::write(&path, "font_size = 16\n[terminal]\nscrollback_lines = \"x\"\nexit_action = 7\nword_chars = false\nsmart_copy = true\n").unwrap();
    let (config, status) = Config::load_with_status(&path);
    assert_eq!(status, None);
    assert_eq!(config.font_size, 16.0);
    assert_eq!(config.terminal.scrollback_lines, 10_000);
    assert_eq!(config.terminal.exit_action, ExitAction::Close);
    assert_eq!(config.terminal.word_chars, "-,./?%&#:_=+@~");
    assert!(config.terminal.smart_copy);
    std::fs::remove_dir_all(path.parent().unwrap()).ok();
}

fn load_text(tag: &str, text: &str) -> Config {
    let path = tmp_path(tag);
    std::fs::write(&path, text).unwrap();
    let (config, status) = Config::load_with_status(&path);
    assert_eq!(status, None);
    std::fs::remove_dir_all(path.parent().unwrap()).ok();
    config
}

fn rgb(r: u8, g: u8, b: u8) -> Rgb {
    Rgb { r, g, b }
}

#[test]
fn an_old_file_without_appearance_keys_gets_the_current_look() {
    let config = load_text("old_appearance", USER_FILE);
    assert_eq!(config.appearance, Appearance::default());
    assert_eq!(config.appearance.palette, DEFAULT_PALETTE);
    assert!(!config.appearance.bold_is_bright);
    assert!(config.appearance.allow_bold);
    assert_eq!(config.appearance.inactive_pane_dim, 0.0);
    assert_eq!(config.appearance.title_active_color, None);
    assert_eq!(config.appearance.cursor.shape, CursorShapeSetting::Block);
    assert!(!config.appearance.cursor.blink);
    assert_eq!(config.appearance.cursor.blink_interval_ms, 530);
    assert_eq!(config.appearance.cursor.color, None);
    assert_eq!(config.appearance.cursor.unfocused, UnfocusedCursor::Hollow);
}

#[test]
fn saving_a_default_appearance_writes_no_new_keys() {
    let path = tmp_path("no_new_keys");
    Config::default().save(&path).unwrap();
    let written = std::fs::read_to_string(&path).unwrap();
    for key in ["\npalette =", "bold_is_bright", "allow_bold", "inactive_pane_dim", "title_active_color", "title_inactive_color", "title_broadcast_color", "[cursor]"] {
        assert!(!written.contains(key), "{key} leaked into {written}");
    }
    std::fs::remove_dir_all(path.parent().unwrap()).ok();
}

#[test]
fn a_bad_palette_entry_falls_back_to_the_default_of_that_position_only() {
    let config = load_text(
        "palette_bad_entry",
        "[colors]\npalette = [\"#010203\", \"nope\", \"#040506\", 7, \"#12345\", \"#0a0b0c\"]\n",
    );
    let palette = config.appearance.palette;
    assert_eq!(palette[0], rgb(1, 2, 3));
    assert_eq!(palette[1], DEFAULT_PALETTE[1]);
    assert_eq!(palette[2], rgb(4, 5, 6));
    assert_eq!(palette[3], DEFAULT_PALETTE[3]);
    assert_eq!(palette[4], DEFAULT_PALETTE[4]);
    assert_eq!(palette[5], rgb(10, 11, 12));
    assert_eq!(&palette[6..], &DEFAULT_PALETTE[6..]);
}

#[test]
fn a_short_palette_keeps_defaults_and_a_long_one_is_truncated() {
    let short = load_text("palette_short", "[colors]\npalette = [\"#ffffff\"]\n");
    assert_eq!(short.appearance.palette[0], rgb(255, 255, 255));
    assert_eq!(&short.appearance.palette[1..], &DEFAULT_PALETTE[1..]);
    let entries: Vec<String> = (0..40).map(|_| "\"#102030\"".to_string()).collect();
    let long = load_text("palette_long", &format!("[colors]\npalette = [{}]\n", entries.join(",")));
    assert!(long.appearance.palette.iter().all(|c| *c == rgb(16, 32, 48)));
}

#[test]
fn a_palette_of_the_wrong_type_is_ignored_without_discarding_the_file() {
    let config = load_text("palette_wrong_type", "font_size = 17\n[colors]\npalette = \"#ffffff\"\nbold_is_bright = true\n");
    assert_eq!(config.font_size, 17.0);
    assert_eq!(config.appearance.palette, DEFAULT_PALETTE);
    assert!(config.appearance.bold_is_bright);
}

#[test]
fn bold_and_dim_keys_are_lenient_and_clamped() {
    let config = load_text(
        "bold_dim",
        "[colors]\nbold_is_bright = \"yes\"\nallow_bold = false\ninactive_pane_dim = 5\n",
    );
    assert!(!config.appearance.bold_is_bright);
    assert!(!config.appearance.allow_bold);
    assert_eq!(config.appearance.inactive_pane_dim, 0.8);
    assert_eq!(load_text("dim_neg", "[colors]\ninactive_pane_dim = -1.5\n").appearance.inactive_pane_dim, 0.0);
    assert_eq!(load_text("dim_mid", "[colors]\ninactive_pane_dim = 0.35\n").appearance.inactive_pane_dim, 0.35);
    assert_eq!(load_text("dim_str", "[colors]\ninactive_pane_dim = \"x\"\n").appearance.inactive_pane_dim, 0.0);
}

#[test]
fn the_cursor_section_is_tolerant_field_by_field() {
    let config = load_text(
        "cursor_tolerant",
        "[cursor]\nshape = \"beam\"\nblink = \"often\"\nblink_interval_ms = 99999\ncolor = \"zzz\"\nunfocused = \"none\"\n",
    );
    let cursor = config.appearance.cursor;
    assert_eq!(cursor.shape, CursorShapeSetting::Beam);
    assert!(!cursor.blink);
    assert_eq!(cursor.blink_interval_ms, 2000);
    assert_eq!(cursor.color, None);
    assert_eq!(cursor.unfocused, UnfocusedCursor::None);
    let low = load_text("cursor_low", "[cursor]\nblink_interval_ms = 5\nshape = \"star\"\ncolor = \"#ff8800\"\n");
    assert_eq!(low.appearance.cursor.blink_interval_ms, 100);
    assert_eq!(low.appearance.cursor.shape, CursorShapeSetting::Block);
    assert_eq!(low.appearance.cursor.color, Some(rgb(255, 136, 0)));
    let broken = load_text("cursor_not_table", "font_size = 18\ncursor = 3\n");
    assert_eq!(broken.font_size, 18.0);
    assert_eq!(broken.appearance.cursor, CursorSettings::default());
}

#[test]
fn title_colors_parse_and_invalid_ones_fall_back_to_the_built_in_look() {
    let config = load_text(
        "title_colors",
        "[colors]\ntitle_active_color = \"#112233\"\ntitle_inactive_color = \"bad\"\ntitle_broadcast_color = \"#aabbcc\"\n",
    );
    assert_eq!(config.appearance.title_active_color, Some(rgb(0x11, 0x22, 0x33)));
    assert_eq!(config.appearance.title_inactive_color, None);
    assert_eq!(config.appearance.title_broadcast_color, Some(rgb(0xaa, 0xbb, 0xcc)));
}

fn customised() -> Config {
    let mut palette = DEFAULT_PALETTE;
    palette[1] = rgb(1, 2, 3);
    palette[15] = rgb(250, 251, 252);
    Config {
        appearance: Appearance {
            palette,
            bold_is_bright: true,
            allow_bold: false,
            cursor: CursorSettings {
                shape: CursorShapeSetting::Underline,
                blink: true,
                blink_interval_ms: 800,
                color: Some(rgb(9, 8, 7)),
                unfocused: UnfocusedCursor::Same,
            },
            inactive_pane_dim: 0.4,
            title_active_color: Some(rgb(10, 20, 30)),
            title_inactive_color: Some(rgb(40, 50, 60)),
            title_broadcast_color: Some(rgb(70, 80, 90)),
        },
        ..Config::default()
    }
}

#[test]
fn a_fully_customised_appearance_round_trips_through_the_config_file() {
    let path = tmp_path("appearance_round_trip");
    let config = customised();
    config.save(&path).unwrap();
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(text.contains("[cursor]") && text.contains("palette"));
    assert_eq!(Config::load_or_default(&path), config);
    std::fs::remove_dir_all(path.parent().unwrap()).ok();
}

#[test]
fn profiles_store_and_restore_the_whole_appearance_and_old_profiles_still_load() {
    let path = tmp_path("appearance_profiles");
    let dir = path.parent().unwrap().join("profiles");
    let config = customised();
    save_profile(&dir, "neon", &config).unwrap();
    let loaded = load_profile(&dir, "neon").unwrap();
    assert_eq!(loaded.appearance, config.appearance);
    std::fs::write(dir.join("legacy.toml"), USER_FILE).unwrap();
    let legacy = load_profile(&dir, "legacy").unwrap();
    assert_eq!(legacy.appearance, Appearance::default());
    assert_eq!(legacy.font_family, "Fira Code");
    std::fs::remove_dir_all(path.parent().unwrap()).ok();
}

#[test]
fn builtin_palette_presets_are_named_distinct_and_start_with_the_current_default() {
    let names: Vec<&str> = PALETTE_PRESETS.iter().map(|preset| preset.name).collect();
    assert_eq!(names, ["Default (current)", "Solarized Dark", "Dracula", "Gruvbox Dark", "Tango"]);
    assert_eq!(PALETTE_PRESETS[0].colors, DEFAULT_PALETTE);
    for preset in &PALETTE_PRESETS {
        assert_ne!(preset.colors[1], preset.colors[2], "{}", preset.name);
    }
    assert_eq!(PALETTE_PRESETS[1].colors[4], rgb(0x26, 0x8b, 0xd2));
    assert_eq!(PALETTE_PRESETS[2].colors[1], rgb(0xff, 0x55, 0x55));
    assert_eq!(PALETTE_PRESETS[3].colors[3], rgb(0xd7, 0x99, 0x21));
    assert_eq!(PALETTE_PRESETS[4].colors[2], rgb(0x4e, 0x9a, 0x06));
}

const UI_FILE: &str = "[ui]\naccent = \"#81a2be\"\nshow_toolbar_icons = false\ntoasts = false\nlanguage = \"es\"\n";

#[test]
fn the_ui_table_is_absent_from_saved_output_by_default_and_stable_when_set() {
    let path = tmp_path("ui_table");
    std::fs::write(&path, USER_FILE).unwrap();
    let default_ui = Config::load_or_default(&path);
    assert_eq!(default_ui.ui, monkeyshell_config::UiSettings::default());
    default_ui.save(&path).unwrap();
    assert!(!std::fs::read_to_string(&path).unwrap().contains("[ui]"));

    std::fs::write(&path, format!("{USER_FILE}{UI_FILE}")).unwrap();
    let config = Config::load_or_default(&path);
    assert_eq!(config.ui.accent, Some(Rgb { r: 0x81, g: 0xa2, b: 0xbe }));
    assert!(!config.ui.show_toolbar_icons);
    assert!(!config.ui.toasts);
    assert_eq!(config.ui.language, monkeyshell_config::UiLanguage::Es);
    config.save(&path).unwrap();
    let written = std::fs::read_to_string(&path).unwrap();
    assert_eq!(written, format!("{}\n{UI_FILE}", golden_saved()));
    assert_eq!(Config::load_or_default(&path), config);
    std::fs::remove_dir_all(path.parent().unwrap()).ok();
}

#[test]
fn the_font_table_is_absent_from_saved_output_by_default_and_stable_when_set() {
    let path = tmp_path("font_table");
    std::fs::write(&path, USER_FILE).unwrap();
    let default_font = Config::load_or_default(&path);
    assert_eq!(default_font.font, monkeyshell_config::FontSettings::default());
    default_font.save(&path).unwrap();
    let default_written = std::fs::read_to_string(&path).unwrap();
    assert!(!default_written.contains("[font]"));
    assert_eq!(default_written, golden_saved());

    std::fs::write(&path, format!("{USER_FILE}[font]\nligatures = true\n")).unwrap();
    let config = Config::load_or_default(&path);
    assert!(config.font.ligatures);
    config.save(&path).unwrap();
    let written = std::fs::read_to_string(&path).unwrap();
    assert!(written.contains("[font]\nligatures = true\n"));
    assert_eq!(written.replace("[font]\nligatures = true\n\n", ""), default_written);
    assert_eq!(Config::load_or_default(&path), config);
    std::fs::remove_dir_all(path.parent().unwrap()).ok();
}

const COMPLETION_FILE: &str = "[completion]\nmode = \"auto\"\nmax_results = 20\n\n[completion.sources]\ngit = false\nssh = false\n";

#[test]
fn the_completion_table_is_absent_from_saved_output_by_default_and_stable_when_set() {
    let path = tmp_path("completion_table");
    std::fs::write(&path, USER_FILE).unwrap();
    let default_completion = Config::load_or_default(&path);
    assert_eq!(default_completion.completion, monkeyshell_config::CompletionSettings::default());
    default_completion.save(&path).unwrap();
    assert!(!std::fs::read_to_string(&path).unwrap().contains("[completion"));

    std::fs::write(&path, format!("{USER_FILE}\n{COMPLETION_FILE}")).unwrap();
    let config = Config::load_or_default(&path);
    assert_eq!(config.completion.mode, monkeyshell_config::CompletionMode::Auto);
    assert_eq!(config.completion.max_results, 20);
    assert!(!config.completion.sources.git && !config.completion.sources.ssh && config.completion.sources.npm);
    config.save(&path).unwrap();
    let written = std::fs::read_to_string(&path).unwrap();
    assert_eq!(written, format!("{}\n{COMPLETION_FILE}", golden_saved()));
    assert_eq!(Config::load_or_default(&path), config);
    std::fs::remove_dir_all(path.parent().unwrap()).ok();
}

const MCP_FILE: &str = "[mcp]\nenabled = false\nallow_remember = false\n";

#[test]
fn the_mcp_table_is_absent_from_saved_output_by_default_and_stable_when_set() {
    let path = tmp_path("mcp_table");
    std::fs::write(&path, USER_FILE).unwrap();
    let default_mcp = Config::load_or_default(&path);
    assert_eq!(default_mcp.mcp, monkeyshell_config::McpSettings::default());
    default_mcp.save(&path).unwrap();
    assert!(!std::fs::read_to_string(&path).unwrap().contains("[mcp"));

    std::fs::write(&path, format!("{USER_FILE}\n{MCP_FILE}")).unwrap();
    let config = Config::load_or_default(&path);
    assert!(!config.mcp.enabled && !config.mcp.allow_remember);
    config.save(&path).unwrap();
    let written = std::fs::read_to_string(&path).unwrap();
    assert_eq!(written, format!("{}\n{MCP_FILE}", golden_saved()));
    assert_eq!(Config::load_or_default(&path), config);
    std::fs::remove_dir_all(path.parent().unwrap()).ok();
}
