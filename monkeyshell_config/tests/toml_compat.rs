use monkeyshell_config::{BellSettings, Config, ExitAction, KeyAction, KeyCombo, TerminalSettings};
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
    assert_eq!(config.claude.model.as_deref(), Some("opus"));
    assert!(!config.claude.show_usage);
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
    assert_eq!(written, GOLDEN_SAVED);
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
ask_claude = "ctrl+shift+y"
clear_scrollback = "ctrl+shift+k"
close_pane = "ctrl+shift+w"
copy_last_output = "ctrl+shift+l"
copy_selection = "ctrl+shift+c"
move_tab_left = "ctrl+shift+pageup"
move_tab_right = "ctrl+shift+pagedown"
new_tab = "ctrl+shift+t"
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
toggle_zoom = "ctrl+shift+x"
zoom_in = "ctrl+="
zoom_out = "ctrl+-"
zoom_reset = "ctrl+0"

[features]
agent_status_indicator = true
external_input_flash = true
bell_flash = false
agent_notifications = true
clickable_urls = true
control_socket = true
pane_titlebar = true
pane_branch = true
long_command_notifications = true
long_command_seconds = 45

[claude]
model = "opus"
show_usage = false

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
copy_on_selection = false
smart_copy = false
disable_mouse_paste = false
word_chars = "-,./?%&#:_=+@~"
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
    assert!(!terminal.login_shell);
    assert_eq!(terminal.command, "");
    assert_eq!(terminal.working_directory, "");
    assert_eq!(terminal.scrollback_lines, 10_000);
    assert!(!terminal.scroll_on_output);
    assert!(terminal.scroll_on_keystroke);
    assert_eq!(terminal.exit_action, ExitAction::Close);
    assert_eq!(terminal.bell, BellSettings { visual: true, audible: false, urgent: false });
    assert!(!terminal.copy_on_selection && !terminal.smart_copy && !terminal.disable_mouse_paste);
    assert_eq!(terminal.word_chars, "-,./?%&#:_=+@~");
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
