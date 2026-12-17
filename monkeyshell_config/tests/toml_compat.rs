use monkeyshell_config::{Config, KeyAction, KeyCombo};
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
