use serde::{Deserialize, Serialize};

pub const MAX_SCROLLBACK_LINES: u32 = 100_000;
pub const DEFAULT_SCROLLBACK_LINES: u32 = 10_000;
pub const DEFAULT_WORD_CHARS: &str = "-,./?%&#:_=+@~";
const MAX_TEXT_LEN: usize = 4096;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum ExitAction {
    #[default]
    Close,
    Hold,
    Restart,
}

impl ExitAction {
    pub const ALL: [ExitAction; 3] = [ExitAction::Close, ExitAction::Hold, ExitAction::Restart];

    pub fn label(self) -> &'static str {
        match self {
            ExitAction::Close => "Close the pane",
            ExitAction::Hold => "Keep the pane open",
            ExitAction::Restart => "Restart the shell",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum FocusMode {
    #[default]
    Click,
    Sloppy,
}

impl FocusMode {
    pub const ALL: [FocusMode; 2] = [FocusMode::Click, FocusMode::Sloppy];

    pub fn label(self) -> &'static str {
        match self {
            FocusMode::Click => "Click to focus",
            FocusMode::Sloppy => "Focus follows the mouse",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum PasteImages {
    #[default]
    Path,
    Off,
}

impl PasteImages {
    pub const ALL: [PasteImages; 2] = [PasteImages::Path, PasteImages::Off];

    pub fn label(self) -> &'static str {
        match self {
            PasteImages::Path => "Paste the path of the saved image",
            PasteImages::Off => "Do not paste images",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum ScrollbarMode {
    #[default]
    Auto,
    Always,
    Never,
}

impl ScrollbarMode {
    pub const ALL: [ScrollbarMode; 3] = [ScrollbarMode::Auto, ScrollbarMode::Always, ScrollbarMode::Never];

    pub fn label(self) -> &'static str {
        match self {
            ScrollbarMode::Auto => "Show when scrolling or hovering",
            ScrollbarMode::Always => "Always show",
            ScrollbarMode::Never => "Never show",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct BellSettings {
    pub visual: bool,
    pub audible: bool,
    pub urgent: bool,
}

impl BellSettings {
    pub const NONE: BellSettings = BellSettings { visual: false, audible: false, urgent: false };

    pub fn parse<'a>(tokens: impl IntoIterator<Item = &'a str>) -> BellSettings {
        let mut bell = BellSettings::NONE;
        for token in tokens {
            match token.trim().to_lowercase().as_str() {
                "visual" => bell.visual = true,
                "audible" => bell.audible = true,
                "urgent" => bell.urgent = true,
                _ => {}
            }
        }
        bell
    }

    pub fn to_tokens(self) -> Vec<String> {
        let mut tokens = Vec::new();
        if self.visual {
            tokens.push("visual".to_string());
        }
        if self.audible {
            tokens.push("audible".to_string());
        }
        if self.urgent {
            tokens.push("urgent".to_string());
        }
        if tokens.is_empty() {
            tokens.push("none".to_string());
        }
        tokens
    }

    pub fn is_none(self) -> bool {
        self == BellSettings::NONE
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TerminalSettings {
    pub shell: String,
    pub login_shell: bool,
    pub command: String,
    pub working_directory: String,
    pub scrollback_lines: u32,
    pub scroll_on_output: bool,
    pub scroll_on_keystroke: bool,
    pub exit_action: ExitAction,
    pub bell: BellSettings,
    pub copy_on_selection: bool,
    pub smart_copy: bool,
    pub disable_mouse_paste: bool,
    pub word_chars: String,
    pub confirm_close_running: bool,
    pub focus: FocusMode,
    pub ime: bool,
    pub paste_images: PasteImages,
    pub scrollbar: ScrollbarMode,
}

impl Default for TerminalSettings {
    fn default() -> Self {
        TerminalSettings {
            shell: String::new(),
            login_shell: cfg!(target_os = "macos"),
            command: String::new(),
            working_directory: String::new(),
            scrollback_lines: DEFAULT_SCROLLBACK_LINES,
            scroll_on_output: false,
            scroll_on_keystroke: true,
            exit_action: ExitAction::Close,
            bell: BellSettings { visual: true, audible: false, urgent: false },
            copy_on_selection: true,
            smart_copy: false,
            disable_mouse_paste: false,
            word_chars: DEFAULT_WORD_CHARS.to_string(),
            confirm_close_running: true,
            focus: FocusMode::Click,
            ime: true,
            paste_images: PasteImages::Path,
            scrollbar: ScrollbarMode::Auto,
        }
    }
}

pub fn clamp_scrollback_lines(value: i64) -> u32 {
    value.clamp(0, MAX_SCROLLBACK_LINES as i64) as u32
}

pub fn sanitize_text(value: &str) -> String {
    let cleaned: String = value.chars().filter(|c| *c != '\0').take(MAX_TEXT_LEN).collect();
    cleaned.trim().to_string()
}

fn sanitize_word_chars(value: &str) -> String {
    value.chars().filter(|c| !c.is_control()).take(MAX_TEXT_LEN).collect()
}

impl TerminalSettings {
    pub fn sanitized(mut self) -> TerminalSettings {
        self.shell = sanitize_text(&self.shell);
        self.command = sanitize_text(&self.command);
        self.working_directory = sanitize_text(&self.working_directory);
        self.scrollback_lines = self.scrollback_lines.min(MAX_SCROLLBACK_LINES);
        self.word_chars = sanitize_word_chars(&self.word_chars);
        self
    }
}

#[derive(Deserialize)]
#[serde(untagged)]
pub(crate) enum Lenient<T> {
    Value(T),
    Other(serde::de::IgnoredAny),
}

pub(crate) fn lenient<'de, D, T>(deserializer: D) -> Result<Option<T>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: Deserialize<'de>,
{
    Ok(match Lenient::<T>::deserialize(deserializer)? {
        Lenient::Value(value) => Some(value),
        Lenient::Other(_) => None,
    })
}

#[derive(Deserialize)]
#[serde(untagged)]
enum LenientInt {
    Int(i64),
    Float(f64),
    Other(serde::de::IgnoredAny),
}

pub(crate) fn lenient_int<'de, D>(deserializer: D) -> Result<Option<i64>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    Ok(match LenientInt::deserialize(deserializer)? {
        LenientInt::Int(value) => Some(value),
        LenientInt::Float(value) if value.is_finite() => Some(value as i64),
        _ => None,
    })
}

#[derive(Deserialize)]
#[serde(untagged)]
enum LenientBell {
    One(String),
    Many(Vec<String>),
    Other(serde::de::IgnoredAny),
}

fn lenient_bell<'de, D>(deserializer: D) -> Result<Option<Vec<String>>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    Ok(match LenientBell::deserialize(deserializer)? {
        LenientBell::One(token) => Some(vec![token]),
        LenientBell::Many(tokens) => Some(tokens),
        LenientBell::Other(_) => None,
    })
}

#[derive(Deserialize, Serialize, Default)]
pub(crate) struct RawTerminal {
    #[serde(default, deserialize_with = "lenient", skip_serializing_if = "Option::is_none")]
    shell: Option<String>,
    #[serde(default, deserialize_with = "lenient", skip_serializing_if = "Option::is_none")]
    login_shell: Option<bool>,
    #[serde(default, deserialize_with = "lenient", skip_serializing_if = "Option::is_none")]
    command: Option<String>,
    #[serde(default, deserialize_with = "lenient", skip_serializing_if = "Option::is_none")]
    working_directory: Option<String>,
    #[serde(default, deserialize_with = "lenient_int", skip_serializing_if = "Option::is_none")]
    scrollback_lines: Option<i64>,
    #[serde(default, deserialize_with = "lenient", skip_serializing_if = "Option::is_none")]
    scroll_on_output: Option<bool>,
    #[serde(default, deserialize_with = "lenient", skip_serializing_if = "Option::is_none")]
    scroll_on_keystroke: Option<bool>,
    #[serde(default, deserialize_with = "lenient", skip_serializing_if = "Option::is_none")]
    exit_action: Option<ExitAction>,
    #[serde(default, deserialize_with = "lenient_bell", skip_serializing_if = "Option::is_none")]
    bell: Option<Vec<String>>,
    #[serde(default, deserialize_with = "lenient", skip_serializing_if = "Option::is_none")]
    copy_on_selection: Option<bool>,
    #[serde(default, deserialize_with = "lenient", skip_serializing_if = "Option::is_none")]
    smart_copy: Option<bool>,
    #[serde(default, deserialize_with = "lenient", skip_serializing_if = "Option::is_none")]
    disable_mouse_paste: Option<bool>,
    #[serde(default, deserialize_with = "lenient", skip_serializing_if = "Option::is_none")]
    word_chars: Option<String>,
    #[serde(default, deserialize_with = "lenient", skip_serializing_if = "Option::is_none")]
    confirm_close_running: Option<bool>,
    #[serde(default, deserialize_with = "lenient", skip_serializing_if = "Option::is_none")]
    focus: Option<FocusMode>,
    #[serde(default, deserialize_with = "lenient", skip_serializing_if = "Option::is_none")]
    ime: Option<bool>,
    #[serde(default, deserialize_with = "lenient", skip_serializing_if = "Option::is_none")]
    paste_images: Option<PasteImages>,
    #[serde(default, deserialize_with = "lenient", skip_serializing_if = "Option::is_none")]
    scrollbar: Option<ScrollbarMode>,
}

impl RawTerminal {
    pub(crate) fn resolve(self, legacy_bell_flash: bool) -> TerminalSettings {
        let defaults = TerminalSettings::default();
        let bell = match self.bell {
            Some(tokens) => BellSettings::parse(tokens.iter().map(String::as_str)),
            None => BellSettings { visual: legacy_bell_flash, ..BellSettings::NONE },
        };
        TerminalSettings {
            shell: self.shell.unwrap_or(defaults.shell),
            login_shell: self.login_shell.unwrap_or(defaults.login_shell),
            command: self.command.unwrap_or(defaults.command),
            working_directory: self.working_directory.unwrap_or(defaults.working_directory),
            scrollback_lines: self.scrollback_lines.map_or(defaults.scrollback_lines, clamp_scrollback_lines),
            scroll_on_output: self.scroll_on_output.unwrap_or(defaults.scroll_on_output),
            scroll_on_keystroke: self.scroll_on_keystroke.unwrap_or(defaults.scroll_on_keystroke),
            exit_action: self.exit_action.unwrap_or(defaults.exit_action),
            bell,
            copy_on_selection: self.copy_on_selection.unwrap_or(defaults.copy_on_selection),
            smart_copy: self.smart_copy.unwrap_or(defaults.smart_copy),
            disable_mouse_paste: self.disable_mouse_paste.unwrap_or(defaults.disable_mouse_paste),
            word_chars: self.word_chars.unwrap_or(defaults.word_chars),
            confirm_close_running: self.confirm_close_running.unwrap_or(defaults.confirm_close_running),
            focus: self.focus.unwrap_or(defaults.focus),
            ime: self.ime.unwrap_or(defaults.ime),
            paste_images: self.paste_images.unwrap_or(defaults.paste_images),
            scrollbar: self.scrollbar.unwrap_or(defaults.scrollbar),
        }
        .sanitized()
    }

    pub(crate) fn from_settings(settings: &TerminalSettings) -> RawTerminal {
        RawTerminal {
            shell: Some(settings.shell.clone()),
            login_shell: Some(settings.login_shell),
            command: Some(settings.command.clone()),
            working_directory: Some(settings.working_directory.clone()),
            scrollback_lines: Some(settings.scrollback_lines as i64),
            scroll_on_output: Some(settings.scroll_on_output),
            scroll_on_keystroke: Some(settings.scroll_on_keystroke),
            exit_action: Some(settings.exit_action),
            bell: Some(settings.bell.to_tokens()),
            copy_on_selection: Some(settings.copy_on_selection),
            smart_copy: Some(settings.smart_copy),
            disable_mouse_paste: Some(settings.disable_mouse_paste),
            word_chars: Some(settings.word_chars.clone()),
            confirm_close_running: Some(settings.confirm_close_running),
            focus: Some(settings.focus),
            ime: Some(settings.ime),
            paste_images: Some(settings.paste_images),
            scrollbar: Some(settings.scrollbar),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(text: &str) -> TerminalSettings {
        #[derive(Deserialize)]
        struct Wrapper {
            #[serde(default)]
            terminal: RawTerminal,
        }
        toml::from_str::<Wrapper>(text).unwrap().terminal.resolve(true)
    }

    #[test]
    fn missing_section_yields_defaults() {
        assert_eq!(parse(""), TerminalSettings::default());
    }

    #[test]
    fn wrong_types_fall_back_per_field_without_discarding_the_rest() {
        let settings = parse(
            "[terminal]\nshell = 5\nlogin_shell = \"yes\"\nscrollback_lines = \"lots\"\nexit_action = \"explode\"\nbell = 3\nsmart_copy = true\n",
        );
        let defaults = TerminalSettings::default();
        assert_eq!(settings.shell, defaults.shell);
        assert_eq!(settings.login_shell, defaults.login_shell);
        assert_eq!(settings.scrollback_lines, defaults.scrollback_lines);
        assert_eq!(settings.exit_action, ExitAction::Close);
        assert_eq!(settings.bell, defaults.bell);
        assert!(settings.smart_copy);
    }

    #[test]
    fn confirm_close_running_defaults_to_true_and_tolerates_wrong_types() {
        assert!(parse("").confirm_close_running);
        assert!(!parse("[terminal]\nconfirm_close_running = false").confirm_close_running);
        assert!(parse("[terminal]\nconfirm_close_running = \"no\"").confirm_close_running);
        assert!(parse("[terminal]\nconfirm_close_running = 0").confirm_close_running);
    }

    #[test]
    fn focus_defaults_to_click_and_ignores_unknown_values() {
        assert_eq!(parse("").focus, FocusMode::Click);
        assert_eq!(parse("[terminal]\nfocus = \"sloppy\"").focus, FocusMode::Sloppy);
        assert_eq!(parse("[terminal]\nfocus = \"click\"").focus, FocusMode::Click);
        assert_eq!(parse("[terminal]\nfocus = \"hover\"").focus, FocusMode::Click);
        assert_eq!(parse("[terminal]\nfocus = 3").focus, FocusMode::Click);
    }

    #[test]
    fn ime_defaults_to_true_and_tolerates_wrong_types() {
        assert!(parse("").ime);
        assert!(!parse("[terminal]\nime = false").ime);
        assert!(parse("[terminal]\nime = \"off\"").ime);
    }

    #[test]
    fn paste_images_defaults_to_path_and_ignores_unknown_values() {
        assert_eq!(parse("").paste_images, PasteImages::Path);
        assert_eq!(parse("[terminal]\npaste_images = \"off\"").paste_images, PasteImages::Off);
        assert_eq!(parse("[terminal]\npaste_images = \"path\"").paste_images, PasteImages::Path);
        assert_eq!(parse("[terminal]\npaste_images = \"inline\"").paste_images, PasteImages::Path);
        assert_eq!(parse("[terminal]\npaste_images = false").paste_images, PasteImages::Path);
    }

    #[test]
    fn paste_images_round_trips_through_the_raw_form() {
        let settings = TerminalSettings { paste_images: PasteImages::Off, ..TerminalSettings::default() };
        let text = toml::to_string(&RawTerminal::from_settings(&settings)).unwrap();
        assert_eq!(parse(&format!("[terminal]\n{text}")), settings);
    }

    #[test]
    fn scrollbar_defaults_to_auto_and_ignores_unknown_values() {
        assert_eq!(parse("").scrollbar, ScrollbarMode::Auto);
        assert_eq!(parse("[terminal]\nscrollbar = \"always\"").scrollbar, ScrollbarMode::Always);
        assert_eq!(parse("[terminal]\nscrollbar = \"never\"").scrollbar, ScrollbarMode::Never);
        assert_eq!(parse("[terminal]\nscrollbar = \"auto\"").scrollbar, ScrollbarMode::Auto);
        assert_eq!(parse("[terminal]\nscrollbar = \"sometimes\"").scrollbar, ScrollbarMode::Auto);
        assert_eq!(parse("[terminal]\nscrollbar = 7").scrollbar, ScrollbarMode::Auto);
        assert_eq!(parse("[terminal]\nscrollbar = true").scrollbar, ScrollbarMode::Auto);
    }

    #[test]
    fn scrollbar_round_trips_through_the_raw_form() {
        for mode in ScrollbarMode::ALL {
            let settings = TerminalSettings { scrollbar: mode, ..TerminalSettings::default() };
            let text = toml::to_string(&RawTerminal::from_settings(&settings)).unwrap();
            assert_eq!(parse(&format!("[terminal]\n{text}")), settings);
        }
    }

    #[test]
    fn focus_and_ime_round_trip_through_the_raw_form() {
        let settings = TerminalSettings { focus: FocusMode::Sloppy, ime: false, ..TerminalSettings::default() };
        let text = toml::to_string(&RawTerminal::from_settings(&settings)).unwrap();
        assert_eq!(parse(&format!("[terminal]\n{text}")), settings);
    }

    #[test]
    fn scrollback_is_clamped_to_the_documented_range() {
        assert_eq!(parse("[terminal]\nscrollback_lines = -5").scrollback_lines, 0);
        assert_eq!(parse("[terminal]\nscrollback_lines = 0").scrollback_lines, 0);
        assert_eq!(parse("[terminal]\nscrollback_lines = 999999999").scrollback_lines, MAX_SCROLLBACK_LINES);
        assert_eq!(parse("[terminal]\nscrollback_lines = 2500.7").scrollback_lines, 2500);
    }

    #[test]
    fn bell_accepts_a_string_a_list_and_ignores_unknown_entries() {
        assert_eq!(parse("[terminal]\nbell = \"audible\"").bell, BellSettings { visual: false, audible: true, urgent: false });
        assert_eq!(
            parse("[terminal]\nbell = [\"Visual\", \"urgent\", \"nope\"]").bell,
            BellSettings { visual: true, audible: false, urgent: true }
        );
        assert!(parse("[terminal]\nbell = \"none\"").bell.is_none());
        assert!(parse("[terminal]\nbell = []").bell.is_none());
    }

    #[test]
    fn text_fields_are_trimmed_and_stripped_of_nul_and_bounded() {
        let settings = parse("[terminal]\nshell = \"  /bin/zsh \\u0000 \"\nword_chars = \"a\\nb\"");
        assert_eq!(settings.shell, "/bin/zsh");
        assert_eq!(settings.word_chars, "ab");
        let long = sanitize_text(&"x".repeat(MAX_TEXT_LEN * 2));
        assert_eq!(long.len(), MAX_TEXT_LEN);
    }

    #[test]
    fn exit_action_parses_every_variant() {
        assert_eq!(parse("[terminal]\nexit_action = \"hold\"").exit_action, ExitAction::Hold);
        assert_eq!(parse("[terminal]\nexit_action = \"restart\"").exit_action, ExitAction::Restart);
        assert_eq!(parse("[terminal]\nexit_action = \"close\"").exit_action, ExitAction::Close);
    }

    #[test]
    fn legacy_bell_flash_false_disables_visual_when_no_bell_key() {
        #[derive(Deserialize)]
        struct Wrapper {
            #[serde(default)]
            terminal: RawTerminal,
        }
        let settings = toml::from_str::<Wrapper>("").unwrap().terminal.resolve(false);
        assert!(settings.bell.is_none());
    }
}
