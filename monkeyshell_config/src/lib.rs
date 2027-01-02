use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};

use monkeyshell_vt::Rgb;
use serde::{Deserialize, Serialize};

mod agents;
mod appearance;
mod terminal;
mod check;
mod font;
pub use font::FontSettings;
mod ui;
pub use ui::{UiLanguage, UiSettings};
mod ssh;
pub use ssh::{
    Destination, MAX_EXTRA_ARGS, MAX_SSH_HOSTS, SshHost, SshIssue, SshSettings, check_extra_args_structure,
    dangerous_extra_args, format_extra_args_line, parse_destination, parse_extra_args_line, parse_port, sort_hosts,
    valid_host, valid_identity_path, valid_jump, valid_user, validate_host,
};
mod completion;
pub use completion::{
    CompletionMode, CompletionSettings, CompletionSources, DEFAULT_COMPLETION_RESULTS, MAX_COMPLETION_RESULTS,
    MIN_COMPLETION_RESULTS, clamp_completion_results,
};
use completion::RawCompletion;
mod mcp;
pub use mcp::McpSettings;
use mcp::RawMcp;
mod updates;
pub use updates::UpdatesSettings;
use updates::RawUpdates;
mod session;
pub use session::{RestoreMode, SessionSettings};
use session::RawSession;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LoadIssue {
    Unreadable { path: String, error: String },
    InvalidToml { path: String, detail: String },
    InvalidValue { path: String },
}

impl std::fmt::Display for LoadIssue {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            LoadIssue::Unreadable { path, error } => write!(f, "could not read {path}: {error}"),
            LoadIssue::InvalidToml { path, detail } => write!(f, "{path} is not valid TOML ({detail}); using defaults"),
            LoadIssue::InvalidValue { path } => write!(f, "{path} has an invalid value (e.g. a bad color); using defaults"),
        }
    }
}
use font::RawFont;
use ui::RawUi;
pub use appearance::{
    Appearance, CursorSettings, CursorShapeSetting, DEFAULT_BLINK_INTERVAL_MS, MAX_BLINK_INTERVAL_MS,
    MAX_INACTIVE_PANE_DIM, MIN_BLINK_INTERVAL_MS, PALETTE_PRESETS, PalettePreset, UnfocusedCursor,
    clamp_blink_interval_ms, clamp_inactive_pane_dim, resolve_palette,
};
pub use check::{Diagnostic, Problem, Severity, check_file, check_text, exit_code as check_exit_code};
pub use agents::{AgentProfile, AgentsSettings, MAX_AGENT_KEYS_LEN, default_known_agents, sanitize_agent_keys};
use agents::RawAgents;
use appearance::{RawAppearanceColors, RawCursor};
pub use terminal::{
    BellSettings, DEFAULT_SCROLLBACK_LINES, PasteImages, ScrollbarMode, DEFAULT_WORD_CHARS, ExitAction, FocusMode, MAX_SCROLLBACK_LINES, TerminalSettings,
    clamp_scrollback_lines,
};
use terminal::RawTerminal;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum KeyAction {
    CopySelection,
    PasteClipboard,
    ClosePane,
    OpenPreferences,
    SplitVertical,
    SplitHorizontal,
    ToggleZoom,
    NewTab,
    ToggleBroadcast,
    ToggleBroadcastGroupMember,
    OpenSearch,
    NextTab,
    PrevTab,
    RenameTab,
    MoveTabLeft,
    MoveTabRight,
    ClearScrollback,
    SelectAll,
    ZoomIn,
    ZoomOut,
    ZoomReset,
    AskAssistant,
    OpenPalette,
    ShowChanges,
    PrevPrompt,
    NextPrompt,
    CopyLastOutput,
    SelectLastOutput,
    ShowAgents,
    NextAttention,
    ToggleFullscreen,
    CompleteEnv,
}

impl KeyAction {
    pub const ALL: [KeyAction; 32] = [
        KeyAction::CopySelection,
        KeyAction::PasteClipboard,
        KeyAction::ClosePane,
        KeyAction::OpenPreferences,
        KeyAction::SplitVertical,
        KeyAction::SplitHorizontal,
        KeyAction::ToggleZoom,
        KeyAction::NewTab,
        KeyAction::ToggleBroadcast,
        KeyAction::ToggleBroadcastGroupMember,
        KeyAction::OpenSearch,
        KeyAction::NextTab,
        KeyAction::PrevTab,
        KeyAction::RenameTab,
        KeyAction::MoveTabLeft,
        KeyAction::MoveTabRight,
        KeyAction::ClearScrollback,
        KeyAction::SelectAll,
        KeyAction::ZoomIn,
        KeyAction::ZoomOut,
        KeyAction::ZoomReset,
        KeyAction::AskAssistant,
        KeyAction::OpenPalette,
        KeyAction::ShowChanges,
        KeyAction::PrevPrompt,
        KeyAction::NextPrompt,
        KeyAction::CopyLastOutput,
        KeyAction::SelectLastOutput,
        KeyAction::ShowAgents,
        KeyAction::NextAttention,
        KeyAction::ToggleFullscreen,
        KeyAction::CompleteEnv,
    ];

    pub fn label(self) -> &'static str {
        match self {
            KeyAction::CopySelection => "Copy selection",
            KeyAction::PasteClipboard => "Paste from clipboard",
            KeyAction::ClosePane => "Close pane",
            KeyAction::OpenPreferences => "Open preferences",
            KeyAction::SplitVertical => "Split vertical",
            KeyAction::SplitHorizontal => "Split horizontal",
            KeyAction::ToggleZoom => "Toggle zoom",
            KeyAction::NewTab => "New tab",
            KeyAction::ToggleBroadcast => "Toggle broadcast input",
            KeyAction::ToggleBroadcastGroupMember => "Toggle broadcast group membership",
            KeyAction::OpenSearch => "Search scrollback",
            KeyAction::NextTab => "Next tab",
            KeyAction::PrevTab => "Previous tab",
            KeyAction::RenameTab => "Rename tab",
            KeyAction::MoveTabLeft => "Move tab left",
            KeyAction::MoveTabRight => "Move tab right",
            KeyAction::ClearScrollback => "Clear scrollback",
            KeyAction::SelectAll => "Select all",
            KeyAction::ZoomIn => "Zoom in (focused pane)",
            KeyAction::ZoomOut => "Zoom out (focused pane)",
            KeyAction::ZoomReset => "Reset zoom (focused pane)",
            KeyAction::AskAssistant => "Ask AI about the last command",
            KeyAction::OpenPalette => "Command palette",
            KeyAction::ShowChanges => "Git changes",
            KeyAction::PrevPrompt => "Jump to previous prompt",
            KeyAction::NextPrompt => "Jump to next prompt",
            KeyAction::CopyLastOutput => "Copy last command output",
            KeyAction::SelectLastOutput => "Select last command output",
            KeyAction::ShowAgents => "Agents overview",
            KeyAction::NextAttention => "Jump to the next agent that needs you",
            KeyAction::ToggleFullscreen => "Toggle fullscreen",
            KeyAction::CompleteEnv => "Complete from the environment",
        }
    }

    pub fn config_key(self) -> &'static str {
        match self {
            KeyAction::CopySelection => "copy_selection",
            KeyAction::PasteClipboard => "paste_clipboard",
            KeyAction::ClosePane => "close_pane",
            KeyAction::OpenPreferences => "open_preferences",
            KeyAction::SplitVertical => "split_vertical",
            KeyAction::SplitHorizontal => "split_horizontal",
            KeyAction::ToggleZoom => "toggle_zoom",
            KeyAction::NewTab => "new_tab",
            KeyAction::ToggleBroadcast => "toggle_broadcast",
            KeyAction::ToggleBroadcastGroupMember => "toggle_broadcast_group_member",
            KeyAction::OpenSearch => "open_search",
            KeyAction::NextTab => "next_tab",
            KeyAction::PrevTab => "prev_tab",
            KeyAction::RenameTab => "rename_tab",
            KeyAction::MoveTabLeft => "move_tab_left",
            KeyAction::MoveTabRight => "move_tab_right",
            KeyAction::ClearScrollback => "clear_scrollback",
            KeyAction::SelectAll => "select_all",
            KeyAction::ZoomIn => "zoom_in",
            KeyAction::ZoomOut => "zoom_out",
            KeyAction::ZoomReset => "zoom_reset",
            KeyAction::AskAssistant => "ask_assistant",
            KeyAction::OpenPalette => "open_palette",
            KeyAction::ShowChanges => "show_changes",
            KeyAction::PrevPrompt => "prev_prompt",
            KeyAction::NextPrompt => "next_prompt",
            KeyAction::CopyLastOutput => "copy_last_output",
            KeyAction::SelectLastOutput => "select_last_output",
            KeyAction::ShowAgents => "show_agents",
            KeyAction::NextAttention => "next_attention",
            KeyAction::ToggleFullscreen => "toggle_fullscreen",
            KeyAction::CompleteEnv => "complete_env",
        }
    }

    pub fn from_config_key(key: &str) -> Option<KeyAction> {
        let key = match key {
            "ask_claude" | "ask_ai" => "ask_assistant",
            other => other,
        };
        KeyAction::ALL.into_iter().find(|action| action.config_key() == key)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct KeyCombo {
    pub ctrl: bool,
    pub shift: bool,
    pub key: String,
}

impl KeyCombo {
    pub fn new(ctrl: bool, shift: bool, key: impl Into<String>) -> KeyCombo {
        KeyCombo {
            ctrl,
            shift,
            key: key.into().to_lowercase(),
        }
    }

    pub fn format(&self) -> String {
        let mut parts = Vec::with_capacity(3);
        if self.ctrl {
            parts.push("ctrl".to_string());
        }
        if self.shift {
            parts.push("shift".to_string());
        }
        parts.push(self.key.clone());
        parts.join("+")
    }

    pub fn parse(s: &str) -> Option<KeyCombo> {
        let mut ctrl = false;
        let mut shift = false;
        let mut key: Option<String> = None;
        for token in s.split('+') {
            let token = token.trim();
            if token.is_empty() {
                return None;
            }
            match token.to_lowercase().as_str() {
                "ctrl" | "control" => ctrl = true,
                "shift" => shift = true,
                other => {
                    if key.is_some() {
                        return None;
                    }
                    key = Some(other.to_string());
                }
            }
        }
        Some(KeyCombo { ctrl, shift, key: key? })
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Keybindings {
    bindings: Vec<(KeyAction, KeyCombo)>,
}

impl Keybindings {
    pub fn get(&self, action: KeyAction) -> &KeyCombo {
        self.bindings
            .iter()
            .find(|(candidate, _)| *candidate == action)
            .map(|(_, combo)| combo)
            .expect("Keybindings always holds every KeyAction::ALL entry")
    }

    pub fn action_for(&self, combo: &KeyCombo) -> Option<KeyAction> {
        self.bindings
            .iter()
            .find(|(_, candidate)| candidate == combo)
            .map(|(action, _)| *action)
    }

    pub fn iter(&self) -> impl Iterator<Item = (KeyAction, &KeyCombo)> {
        self.bindings.iter().map(|(action, combo)| (*action, combo))
    }

    pub fn set_exact(&mut self, action: KeyAction, combo: KeyCombo) {
        if let Some(entry) = self.bindings.iter_mut().find(|(candidate, _)| *candidate == action) {
            entry.1 = combo;
        }
    }

    pub fn set(&mut self, action: KeyAction, combo: KeyCombo) -> Option<KeyAction> {
        let displaced = self.action_for(&combo).filter(|&candidate| candidate != action);
        let previous = self.get(action).clone();
        self.set_exact(action, combo);
        if let Some(displaced_action) = displaced {
            self.set_exact(displaced_action, previous);
        }
        displaced
    }
}

impl Default for Keybindings {
    fn default() -> Self {
        Keybindings {
            bindings: vec![
                (KeyAction::SplitVertical, KeyCombo::new(true, true, "e")),
                (KeyAction::SplitHorizontal, KeyCombo::new(true, true, "o")),
                (KeyAction::ClosePane, KeyCombo::new(true, true, "w")),
                (KeyAction::NewTab, KeyCombo::new(true, true, "t")),
                (KeyAction::ToggleZoom, KeyCombo::new(true, true, "x")),
                (KeyAction::ToggleBroadcast, KeyCombo::new(true, true, "g")),
                (KeyAction::ToggleBroadcastGroupMember, KeyCombo::new(true, true, "b")),
                (KeyAction::OpenPreferences, KeyCombo::new(true, true, "p")),
                (KeyAction::CopySelection, KeyCombo::new(true, true, "c")),
                (KeyAction::PasteClipboard, KeyCombo::new(true, true, "v")),
                (KeyAction::OpenSearch, KeyCombo::new(true, true, "f")),
                (KeyAction::NextTab, KeyCombo::new(true, false, "pagedown")),
                (KeyAction::PrevTab, KeyCombo::new(true, false, "pageup")),
                (KeyAction::RenameTab, KeyCombo::new(true, true, "r")),
                (KeyAction::MoveTabLeft, KeyCombo::new(true, true, "pageup")),
                (KeyAction::MoveTabRight, KeyCombo::new(true, true, "pagedown")),
                (KeyAction::ClearScrollback, KeyCombo::new(true, true, "k")),
                (KeyAction::SelectAll, KeyCombo::new(true, true, "a")),
                (KeyAction::ZoomIn, KeyCombo::new(true, false, "=")),
                (KeyAction::ZoomOut, KeyCombo::new(true, false, "-")),
                (KeyAction::ZoomReset, KeyCombo::new(true, false, "0")),
                (KeyAction::AskAssistant, KeyCombo::new(true, true, "y")),
                (KeyAction::OpenPalette, KeyCombo::new(true, true, "space")),
                (KeyAction::ShowChanges, KeyCombo::new(true, true, "j")),
                (KeyAction::PrevPrompt, KeyCombo::new(true, true, "z")),
                (KeyAction::NextPrompt, KeyCombo::new(true, true, "n")),
                (KeyAction::CopyLastOutput, KeyCombo::new(true, true, "l")),
                (KeyAction::SelectLastOutput, KeyCombo::new(true, true, "s")),
                (KeyAction::ShowAgents, KeyCombo::new(true, true, "d")),
                (KeyAction::NextAttention, KeyCombo::new(true, true, "h")),
                (KeyAction::ToggleFullscreen, KeyCombo::new(false, false, "f11")),
                (KeyAction::CompleteEnv, KeyCombo::new(true, true, "i")),
            ],
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Theme {
    pub background: Rgb,
    pub foreground: Rgb,
    pub background_opacity: f32,
    pub selection_background: Option<Rgb>,
    pub divider_color: Rgb,
    pub focus_border_color: Rgb,
}

impl Default for Theme {
    fn default() -> Self {
        Theme {
            background: Rgb {
                r: 0x28,
                g: 0x2c,
                b: 0x34,
            },
            foreground: Rgb {
                r: 0xff,
                g: 0xff,
                b: 0xff,
            },
            background_opacity: 1.0,
            selection_background: None,
            divider_color: Rgb {
                r: 0x3a,
                g: 0x3a,
                b: 0x3a,
            },
            focus_border_color: Rgb {
                r: 0x5e,
                g: 0x9e,
                b: 0xff,
            },
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
pub struct Features {
    #[serde(default = "default_true")]
    pub agent_status_indicator: bool,
    #[serde(default = "default_true")]
    pub external_input_flash: bool,
    #[serde(default = "default_true")]
    pub bell_flash: bool,
    #[serde(default = "default_true")]
    pub agent_notifications: bool,
    #[serde(default = "default_true")]
    pub agent_notify_done: bool,
    #[serde(default = "default_true")]
    pub agent_notify_blocked: bool,
    #[serde(default = "default_true")]
    pub agent_notify_error: bool,
    #[serde(default = "default_true")]
    pub clickable_urls: bool,
    #[serde(default = "default_true")]
    pub control_socket: bool,
    #[serde(default = "default_true")]
    pub pane_titlebar: bool,
    #[serde(default = "default_true")]
    pub pane_branch: bool,
    #[serde(default = "default_true")]
    pub long_command_notifications: bool,
    #[serde(default = "default_long_command_seconds", deserialize_with = "deserialize_long_command_seconds")]
    pub long_command_seconds: u32,
    #[serde(default = "default_true")]
    pub config_hot_reload: bool,
}

fn default_true() -> bool {
    true
}

pub const MIN_LONG_COMMAND_SECONDS: u32 = 3;
pub const MAX_LONG_COMMAND_SECONDS: u32 = 3600;
pub const DEFAULT_LONG_COMMAND_SECONDS: u32 = 15;

fn default_long_command_seconds() -> u32 {
    DEFAULT_LONG_COMMAND_SECONDS
}

pub fn clamp_long_command_seconds(value: i64) -> u32 {
    value.clamp(MIN_LONG_COMMAND_SECONDS as i64, MAX_LONG_COMMAND_SECONDS as i64) as u32
}

#[derive(Deserialize)]
#[serde(untagged)]
enum LenientSeconds {
    Int(i64),
    Float(f64),
    Other(serde::de::IgnoredAny),
}

fn deserialize_long_command_seconds<'de, D>(deserializer: D) -> Result<u32, D::Error>
where
    D: serde::Deserializer<'de>,
{
    Ok(match LenientSeconds::deserialize(deserializer)? {
        LenientSeconds::Int(value) => clamp_long_command_seconds(value),
        LenientSeconds::Float(value) if value.is_finite() => clamp_long_command_seconds(value as i64),
        _ => DEFAULT_LONG_COMMAND_SECONDS,
    })
}

impl Default for Features {
    fn default() -> Self {
        Features {
            agent_status_indicator: true,
            external_input_flash: true,
            bell_flash: true,
            agent_notifications: true,
            agent_notify_done: true,
            agent_notify_blocked: true,
            agent_notify_error: true,
            clickable_urls: true,
            control_socket: true,
            pane_titlebar: true,
            pane_branch: true,
            long_command_notifications: true,
            long_command_seconds: DEFAULT_LONG_COMMAND_SECONDS,
            config_hot_reload: true,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize, Serialize)]
pub struct ProviderOverrides {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub binary: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub extra_args: Vec<String>,
}

fn default_custom_parser() -> String {
    "plain".to_string()
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct CustomCommand {
    #[serde(default)]
    pub command: Vec<String>,
    #[serde(default)]
    pub stdin: bool,
    #[serde(default = "default_custom_parser")]
    pub parser: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text_pointer: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AssistantSettings {
    pub provider: String,
    pub model: Option<String>,
    pub show_usage: bool,
    pub enabled: bool,
    pub reply_language: String,
    pub confirm_before_send: bool,
    pub acknowledge_tool_access: bool,
    pub providers: BTreeMap<String, ProviderOverrides>,
    pub custom: Option<CustomCommand>,
}

impl Default for AssistantSettings {
    fn default() -> Self {
        AssistantSettings {
            provider: "auto".to_string(),
            model: None,
            show_usage: true,
            enabled: false,
            reply_language: String::new(),
            confirm_before_send: true,
            acknowledge_tool_access: false,
            providers: BTreeMap::new(),
            custom: None,
        }
    }
}

impl AssistantSettings {
    pub fn effective_model(&self) -> Option<&str> {
        self.model.as_deref().map(str::trim).filter(|m| !m.is_empty())
    }

    pub fn overrides_for(&self, provider_id: &str) -> Option<&ProviderOverrides> {
        self.providers.get(provider_id)
    }

    fn resolve(assistant: Option<RawAssistant>, legacy: Option<RawAssistant>) -> AssistantSettings {
        let defaults = AssistantSettings::default();
        let present = assistant.is_some() || legacy.is_some();
        let had_legacy = legacy.is_some();
        let assistant = assistant.unwrap_or_default();
        let legacy = legacy.unwrap_or_default();
        let mut providers = BTreeMap::new();
        for (id, value) in [
            ("claude", assistant.claude),
            ("codex", assistant.codex),
            ("gemini", assistant.gemini),
            ("antigravity", assistant.antigravity),
            ("opencode", assistant.opencode),
            ("amp", assistant.amp),
        ] {
            if let Some(value) = value {
                providers.insert(id.to_string(), value);
            }
        }
        AssistantSettings {
            provider: assistant
                .provider
                .map(|p| p.trim().to_string())
                .filter(|p| !p.is_empty())
                .unwrap_or_else(|| if had_legacy { "claude".to_string() } else { defaults.provider.clone() }),
            model: assistant.model.or(legacy.model),
            show_usage: assistant.show_usage.or(legacy.show_usage).unwrap_or(defaults.show_usage),
            enabled: assistant.enabled.or(legacy.enabled).unwrap_or(present),
            reply_language: assistant.reply_language.or(legacy.reply_language).unwrap_or_default(),
            confirm_before_send: assistant
                .confirm_before_send
                .or(legacy.confirm_before_send)
                .unwrap_or(defaults.confirm_before_send),
            acknowledge_tool_access: assistant.acknowledge_tool_access.unwrap_or(false),
            providers,
            custom: assistant.custom,
        }
    }

    fn to_raw(&self) -> RawAssistant {
        let provider = |id: &str| self.providers.get(id).cloned();
        RawAssistant {
            provider: Some(self.provider.clone()),
            model: self.model.clone(),
            show_usage: Some(self.show_usage),
            enabled: Some(self.enabled),
            reply_language: Some(self.reply_language.clone()).filter(|l| !l.is_empty()),
            confirm_before_send: Some(self.confirm_before_send),
            acknowledge_tool_access: Some(self.acknowledge_tool_access),
            claude: provider("claude"),
            codex: provider("codex"),
            gemini: provider("gemini"),
            antigravity: provider("antigravity"),
            opencode: provider("opencode"),
            amp: provider("amp"),
            custom: self.custom.clone(),
        }
    }
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
struct RawAssistant {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    provider: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    show_usage: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    enabled: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    reply_language: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    confirm_before_send: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    acknowledge_tool_access: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    claude: Option<ProviderOverrides>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    codex: Option<ProviderOverrides>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    gemini: Option<ProviderOverrides>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    antigravity: Option<ProviderOverrides>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    opencode: Option<ProviderOverrides>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    amp: Option<ProviderOverrides>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    custom: Option<CustomCommand>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Config {
    pub font_family: String,
    pub font_size: f32,
    pub font: FontSettings,
    pub colors: Theme,
    pub active_profile: Option<String>,
    pub keybindings: Keybindings,
    pub features: Features,
    pub assistant: AssistantSettings,
    pub agents: AgentsSettings,
    pub terminal: TerminalSettings,
    pub appearance: Appearance,
    pub ui: UiSettings,
    pub ssh: SshSettings,
    pub completion: CompletionSettings,
    pub mcp: McpSettings,
    pub updates: UpdatesSettings,
    pub session: SessionSettings,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            font_family: "JetBrainsMono Nerd Font Mono".to_string(),
            font_size: 13.0,
            font: FontSettings::default(),
            colors: Theme::default(),
            active_profile: None,
            keybindings: Keybindings::default(),
            features: Features::default(),
            assistant: AssistantSettings::default(),
            agents: AgentsSettings::default(),
            terminal: TerminalSettings::default(),
            appearance: Appearance::default(),
            ui: UiSettings::default(),
            ssh: SshSettings::default(),
            completion: CompletionSettings::default(),
            mcp: McpSettings::default(),
            updates: UpdatesSettings::default(),
            session: SessionSettings::default(),
        }
    }
}

/// Raw TOML shape. Colors are hex strings ("#rrggbb") in the file;
/// `TryFrom` below converts them to `Rgb` and is where a malformed file
/// (bad hex, missing `#`) turns into a parse error instead of a panic.
#[derive(Deserialize, Serialize)]
struct RawConfig {
    #[serde(default = "default_font_family")]
    font_family: String,
    #[serde(default = "default_font_size")]
    font_size: f32,
    #[serde(default, deserialize_with = "terminal::lenient", skip_serializing_if = "Option::is_none")]
    font: Option<RawFont>,
    #[serde(default)]
    colors: RawTheme,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    active_profile: Option<String>,
    #[serde(default)]
    keybindings: BTreeMap<String, String>,
    #[serde(default)]
    features: Features,
    #[serde(default)]
    assistant: Option<RawAssistant>,
    #[serde(default, skip_serializing)]
    claude: Option<RawAssistant>,
    #[serde(default, deserialize_with = "terminal::lenient", skip_serializing_if = "Option::is_none")]
    agents: Option<RawAgents>,
    #[serde(default)]
    terminal: RawTerminal,
    #[serde(default, deserialize_with = "terminal::lenient", skip_serializing_if = "Option::is_none")]
    cursor: Option<RawCursor>,
    #[serde(default, deserialize_with = "terminal::lenient", skip_serializing_if = "Option::is_none")]
    ui: Option<RawUi>,
    #[serde(default, deserialize_with = "terminal::lenient", skip_serializing_if = "Option::is_none")]
    ssh: Option<ssh::RawSsh>,
    #[serde(default, deserialize_with = "terminal::lenient", skip_serializing_if = "Option::is_none")]
    completion: Option<RawCompletion>,
    #[serde(default, deserialize_with = "terminal::lenient", skip_serializing_if = "Option::is_none")]
    mcp: Option<RawMcp>,
    #[serde(default, deserialize_with = "terminal::lenient", skip_serializing_if = "Option::is_none")]
    updates: Option<RawUpdates>,
    #[serde(default, deserialize_with = "terminal::lenient", skip_serializing_if = "Option::is_none")]
    session: Option<RawSession>,
}

fn default_font_family() -> String {
    "JetBrainsMono Nerd Font Mono".to_string()
}

fn default_font_size() -> f32 {
    13.0
}

#[derive(Deserialize, Serialize)]
struct RawTheme {
    #[serde(default = "default_background")]
    background: String,
    #[serde(default = "default_foreground")]
    foreground: String,
    #[serde(default = "default_background_opacity")]
    background_opacity: f32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    selection_background: Option<String>,
    #[serde(default = "default_divider_color")]
    divider_color: String,
    #[serde(default = "default_focus_border_color")]
    focus_border_color: String,
    #[serde(flatten)]
    appearance: RawAppearanceColors,
}

fn default_background() -> String {
    "#282c34".to_string()
}

fn default_foreground() -> String {
    "#ffffff".to_string()
}

fn default_divider_color() -> String {
    "#3a3a3a".to_string()
}

fn default_focus_border_color() -> String {
    "#5e9eff".to_string()
}

fn default_background_opacity() -> f32 {
    1.0
}

pub fn clamp_opacity(value: f32) -> f32 {
    if value.is_finite() {
        value.clamp(0.0, 1.0)
    } else {
        default_background_opacity()
    }
}

pub const MIN_FONT_SIZE: f32 = 4.0;
pub const MAX_FONT_SIZE: f32 = 200.0;

pub fn clamp_font_size(value: f32) -> f32 {
    if value.is_finite() {
        value.clamp(MIN_FONT_SIZE, MAX_FONT_SIZE)
    } else {
        default_font_size()
    }
}

impl Default for RawTheme {
    fn default() -> Self {
        RawTheme {
            background: default_background(),
            foreground: default_foreground(),
            background_opacity: default_background_opacity(),
            selection_background: None,
            divider_color: default_divider_color(),
            focus_border_color: default_focus_border_color(),
            appearance: RawAppearanceColors::default(),
        }
    }
}

#[derive(Debug)]
struct HexColorError;

pub(crate) fn parse_hex_color(s: &str) -> Result<Rgb, HexColorError> {
    let hex = s.strip_prefix('#').ok_or(HexColorError)?;
    // `.is_ascii()` must be checked before byte-slicing below: a non-ASCII
    // string can have `.len() == 6` in bytes while containing fewer than 6
    // chars (e.g. "aébcd" is 5 chars / 6 bytes), which would slice through
    // the middle of a multi-byte char and panic instead of erroring.
    if hex.len() != 6 || !hex.is_ascii() {
        return Err(HexColorError);
    }
    let r = u8::from_str_radix(&hex[0..2], 16).map_err(|_| HexColorError)?;
    let g = u8::from_str_radix(&hex[2..4], 16).map_err(|_| HexColorError)?;
    let b = u8::from_str_radix(&hex[4..6], 16).map_err(|_| HexColorError)?;
    Ok(Rgb { r, g, b })
}

impl TryFrom<RawConfig> for Config {
    type Error = HexColorError;

    fn try_from(raw: RawConfig) -> Result<Self, Self::Error> {
        let mut keybindings = Keybindings::default();
        for (config_key, combo_str) in &raw.keybindings {
            let (Some(action), Some(combo)) =
                (KeyAction::from_config_key(config_key), KeyCombo::parse(combo_str))
            else {
                continue;
            };
            keybindings.set_exact(action, combo);
        }

        let terminal = raw.terminal.resolve(raw.features.bell_flash);
        let appearance = Appearance::resolve(raw.colors.appearance, raw.cursor);
        Ok(Config {
            font_family: raw.font_family,
            font_size: clamp_font_size(raw.font_size),
            font: FontSettings::resolve(raw.font),
            colors: Theme {
                background: parse_hex_color(&raw.colors.background)?,
                foreground: parse_hex_color(&raw.colors.foreground)?,
                background_opacity: clamp_opacity(raw.colors.background_opacity),
                selection_background: raw
                    .colors
                    .selection_background
                    .as_deref()
                    .map(parse_hex_color)
                    .transpose()?,
                divider_color: parse_hex_color(&raw.colors.divider_color)?,
                focus_border_color: parse_hex_color(&raw.colors.focus_border_color)?,
            },
            active_profile: raw.active_profile,
            keybindings,
            features: Features {
                long_command_seconds: clamp_long_command_seconds(raw.features.long_command_seconds as i64),
                bell_flash: terminal.bell.visual,
                ..raw.features
            },
            assistant: AssistantSettings::resolve(raw.assistant, raw.claude),
            agents: AgentsSettings::resolve(raw.agents),
            terminal,
            appearance,
            ui: UiSettings::resolve(raw.ui),
            ssh: SshSettings::resolve(raw.ssh),
            completion: CompletionSettings::resolve(raw.completion),
            mcp: McpSettings::resolve(raw.mcp),
            updates: UpdatesSettings::resolve(raw.updates),
            session: SessionSettings::resolve(raw.session),
        })
    }
}

pub(crate) fn rgb_to_hex(rgb: Rgb) -> String {
    format!("#{:02x}{:02x}{:02x}", rgb.r, rgb.g, rgb.b)
}

impl Config {
    /// Loads config from `path`. Any failure (missing file, unreadable,
    /// malformed TOML, bad color string) falls back to `Config::default()`
    /// rather than panicking — a broken config file must never stop the
    /// terminal from starting.
    pub fn load_or_default(path: &Path) -> Config {
        Config::load_with_status(path).0
    }

    /// Same fallback behavior as `load_or_default`, but also reports why the
    /// defaults were used when the file existed and couldn't be applied. A
    /// missing file is the normal first-run case and reports nothing.
    pub fn load_with_status(path: &Path) -> (Config, Option<String>) {
        let (config, issue) = Config::load_with_issue(path);
        (config, issue.map(|issue| issue.to_string()))
    }

    pub fn load_with_issue(path: &Path) -> (Config, Option<LoadIssue>) {
        let shown = path.display().to_string();
        let text = match std::fs::read_to_string(path) {
            Ok(text) => text,
            Err(err) if err.kind() == io::ErrorKind::NotFound => return (Config::default(), None),
            Err(err) => {
                return (Config::default(), Some(LoadIssue::Unreadable { path: shown, error: err.to_string() }));
            }
        };
        let raw = match toml::from_str::<RawConfig>(&text) {
            Ok(raw) => raw,
            Err(err) => {
                return (
                    Config::default(),
                    Some(LoadIssue::InvalidToml { path: shown, detail: err.message().to_string() }),
                );
            }
        };
        match Config::try_from(raw) {
            Ok(config) => (config, None),
            Err(_) => (Config::default(), Some(LoadIssue::InvalidValue { path: shown })),
        }
    }

    fn to_raw(&self) -> RawConfig {
        let (appearance_colors, cursor) = self.appearance.raw_form();
        RawConfig {
            font_family: self.font_family.clone(),
            font_size: self.font_size,
            font: self.font.raw_form(),
            colors: RawTheme {
                background: rgb_to_hex(self.colors.background),
                foreground: rgb_to_hex(self.colors.foreground),
                background_opacity: self.colors.background_opacity,
                selection_background: self.colors.selection_background.map(rgb_to_hex),
                divider_color: rgb_to_hex(self.colors.divider_color),
                focus_border_color: rgb_to_hex(self.colors.focus_border_color),
                appearance: appearance_colors,
            },
            active_profile: self.active_profile.clone(),
            keybindings: self
                .keybindings
                .iter()
                .map(|(action, combo)| (action.config_key().to_string(), combo.format()))
                .collect(),
            features: Features { bell_flash: self.terminal.bell.visual, ..self.features },
            assistant: Some(self.assistant.to_raw()),
            claude: None,
            agents: self.agents.to_raw(),
            terminal: RawTerminal::from_settings(&self.terminal),
            cursor,
            ui: self.ui.raw_form(),
            ssh: self.ssh.to_raw(),
            completion: self.completion.raw_form(),
            mcp: self.mcp.raw_form(),
            updates: self.updates.raw_form(),
            session: self.session.raw_form(),
        }
    }

    pub fn save(&self, path: &Path) -> io::Result<()> {
        let text = toml::to_string_pretty(&self.to_raw())
            .map_err(|err| io::Error::new(io::ErrorKind::InvalidData, err))?;

        let dir = path
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new("."));
        std::fs::create_dir_all(dir)?;

        let file_name = path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_else(|| "monkeyshell.toml".to_string());
        let tmp_path = dir.join(format!(".{file_name}.tmp-{}", std::process::id()));

        let mut options = std::fs::OpenOptions::new();
        let write_result = monkeyshell_platform::fs_private::with_mode(options.write(true).create_new(true), 0o600)
            .open(&tmp_path)
            .and_then(|mut file| {
                use std::io::Write;
                file.write_all(text.as_bytes())
            });
        if let Err(err) = write_result {
            let _ = std::fs::remove_file(&tmp_path);
            return Err(err);
        }
        std::fs::rename(&tmp_path, path)
    }
}

pub fn profiles_dir(config_path: &Path) -> PathBuf {
    config_path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .map(|parent| parent.join("profiles"))
        .unwrap_or_else(|| PathBuf::from("profiles"))
}

pub fn sanitize_profile_name(name: &str) -> Option<String> {
    let trimmed = name.trim();
    if trimmed.is_empty() || trimmed == "." || trimmed == ".." {
        return None;
    }
    if trimmed.contains('/') || trimmed.contains('\\') || trimmed.contains('\0') {
        return None;
    }
    Some(trimmed.to_string())
}

fn profile_file_path(profiles_dir: &Path, sanitized_name: &str) -> PathBuf {
    profiles_dir.join(format!("{sanitized_name}.toml"))
}

pub fn list_profiles(profiles_dir: &Path) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(profiles_dir) else {
        return Vec::new();
    };
    let mut names: Vec<String> = entries
        .filter_map(Result::ok)
        .filter(|entry| entry.path().extension().and_then(|ext| ext.to_str()) == Some("toml"))
        .filter_map(|entry| entry.path().file_stem().map(|stem| stem.to_string_lossy().into_owned()))
        .collect();
    names.sort();
    names
}

pub fn load_profile(profiles_dir: &Path, name: &str) -> Option<Config> {
    let name = sanitize_profile_name(name)?;
    let path = profile_file_path(profiles_dir, &name);
    if !path.is_file() {
        return None;
    }
    let mut config = Config::load_or_default(&path);
    config.active_profile = None;
    Some(config)
}

pub fn save_profile(profiles_dir: &Path, name: &str, config: &Config) -> io::Result<()> {
    let name = sanitize_profile_name(name)
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "invalid profile name"))?;
    let mut to_save = config.clone();
    to_save.active_profile = None;
    to_save.save(&profile_file_path(profiles_dir, &name))
}

pub fn delete_profile(profiles_dir: &Path, name: &str) -> io::Result<()> {
    let name = sanitize_profile_name(name)
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "invalid profile name"))?;
    match std::fs::remove_file(profile_file_path(profiles_dir, &name)) {
        Ok(()) => Ok(()),
        Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(err) => Err(err),
    }
}

pub fn rename_profile(profiles_dir: &Path, old_name: &str, new_name: &str) -> io::Result<()> {
    let old_name = sanitize_profile_name(old_name)
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "invalid profile name"))?;
    let new_name = sanitize_profile_name(new_name)
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "invalid profile name"))?;
    let old_path = profile_file_path(profiles_dir, &old_name);
    let new_path = profile_file_path(profiles_dir, &new_name);
    if new_path == old_path {
        return Ok(());
    }
    if new_path.exists() {
        return Err(io::Error::new(
            io::ErrorKind::AlreadyExists,
            "a profile with that name already exists",
        ));
    }
    std::fs::rename(&old_path, &new_path)
}

#[cfg(test)]
mod features_tests {
    use super::*;

    #[test]
    fn features_default_is_all_true() {
        let features = Features::default();
        assert!(features.agent_status_indicator);
        assert!(features.external_input_flash);
        assert!(features.bell_flash);
        assert!(features.agent_notifications);
        assert!(features.clickable_urls);
        assert!(features.control_socket);
        assert!(features.pane_titlebar);
        assert!(features.pane_branch);
    }

    #[test]
    fn config_hot_reload_defaults_to_on_and_can_be_switched_off() {
        assert!(Features::default().config_hot_reload);
        let features: Features = toml::from_str("config_hot_reload = false").unwrap();
        assert!(!features.config_hot_reload);
        let features: Features = toml::from_str("pane_branch = false").unwrap();
        assert!(features.config_hot_reload);
    }

    #[test]
    fn config_default_has_all_features_enabled() {
        assert_eq!(Config::default().features, Features::default());
    }

    #[test]
    fn loading_a_config_with_no_features_table_at_all_defaults_every_flag_to_true() {
        let dir = std::env::temp_dir().join(format!(
            "monkeyshell_config_features_missing_table_{}",
            std::process::id()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("monkeyshell.toml");
        std::fs::write(
            &path,
            "font_family = \"x\"\n[colors]\nbackground = \"#1e1e2e\"\nforeground = \"#cdd6f4\"\n",
        )
        .unwrap();

        let cfg = Config::load_or_default(&path);
        assert_eq!(cfg.features, Features::default());

        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn loading_a_config_with_a_partial_features_table_keeps_the_other_flags_true() {
        let dir = std::env::temp_dir().join(format!(
            "monkeyshell_config_features_partial_table_{}",
            std::process::id()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("monkeyshell.toml");
        std::fs::write(
            &path,
            "font_family = \"x\"\n[colors]\nbackground = \"#1e1e2e\"\nforeground = \"#cdd6f4\"\n\
             [features]\nbell_flash = false\n",
        )
        .unwrap();

        let cfg = Config::load_or_default(&path);
        assert!(!cfg.features.bell_flash);
        assert!(cfg.features.agent_status_indicator);
        assert!(cfg.features.external_input_flash);
        assert!(cfg.features.agent_notifications);
        assert!(cfg.features.clickable_urls);
        assert!(cfg.features.control_socket);
        assert!(cfg.features.pane_titlebar);
        assert!(cfg.features.pane_branch);

        std::fs::remove_dir_all(&dir).ok();
    }

    fn load_features(tag: &str, features_toml: &str) -> Features {
        let dir = std::env::temp_dir().join(format!("monkeyshell_config_longcmd_{tag}_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("monkeyshell.toml");
        std::fs::write(&path, format!("[features]\n{features_toml}\n")).unwrap();
        let loaded = Config::load_or_default(&path).features;
        std::fs::remove_dir_all(&dir).ok();
        loaded
    }

    #[test]
    fn pane_branch_defaults_to_on_and_can_be_switched_off_in_the_file() {
        assert!(load_features("branch-default", "bell_flash = false").pane_branch);
        let off = load_features("branch-off", "pane_branch = false\nbell_flash = false");
        assert!(!off.pane_branch);
        assert!(!off.bell_flash);
    }

    #[test]
    fn agent_notification_states_default_to_on_and_load_independently() {
        let features = Features::default();
        assert!(features.agent_notify_done && features.agent_notify_blocked && features.agent_notify_error);
        let loaded = load_features("states", "agent_notify_done = false\nagent_notify_error = false");
        assert!(!loaded.agent_notify_done);
        assert!(loaded.agent_notify_blocked);
        assert!(!loaded.agent_notify_error);
    }

    #[test]
    fn agent_notification_states_round_trip_through_save_and_load() {
        let dir = std::env::temp_dir().join(format!("monkeyshell_config_notify_states_rt_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("monkeyshell.toml");
        let mut config = Config::default();
        config.features.agent_notify_done = false;
        config.features.agent_notify_error = false;
        config.save(&path).expect("save should succeed");
        assert_eq!(Config::load_or_default(&path), config);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn long_command_notifications_default_to_on_with_fifteen_seconds() {
        let features = Features::default();
        assert!(features.long_command_notifications);
        assert_eq!(features.long_command_seconds, 15);
        let loaded = load_features("defaults", "bell_flash = false");
        assert!(loaded.long_command_notifications);
        assert_eq!(loaded.long_command_seconds, 15);
    }

    #[test]
    fn long_command_seconds_is_clamped_on_load() {
        assert_eq!(load_features("low", "long_command_seconds = 0").long_command_seconds, 3);
        assert_eq!(load_features("neg", "long_command_seconds = -50").long_command_seconds, 3);
        assert_eq!(load_features("high", "long_command_seconds = 99999999999").long_command_seconds, 3600);
        assert_eq!(load_features("ok", "long_command_seconds = 90").long_command_seconds, 90);
        assert_eq!(load_features("float", "long_command_seconds = 7.9").long_command_seconds, 7);
    }

    #[test]
    fn a_garbage_long_command_seconds_value_falls_back_without_losing_other_settings() {
        let loaded = load_features("garbage", "long_command_seconds = \"soon\"\nbell_flash = false");
        assert_eq!(loaded.long_command_seconds, 15);
        assert!(!loaded.bell_flash);
    }

    #[test]
    fn long_command_settings_round_trip_through_save_and_load() {
        let dir = std::env::temp_dir().join(format!("monkeyshell_config_longcmd_rt_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("monkeyshell.toml");
        let mut config = Config::default();
        config.features.long_command_notifications = false;
        config.features.long_command_seconds = 120;
        config.save(&path).expect("save should succeed");
        assert_eq!(Config::load_or_default(&path), config);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn config_save_then_load_round_trips_disabled_features() {
        let dir = std::env::temp_dir().join(format!(
            "monkeyshell_config_features_roundtrip_{}",
            std::process::id()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("monkeyshell.toml");

        let mut config = Config::default();
        config.features.control_socket = false;
        config.features.agent_notifications = false;
        config.features.pane_titlebar = false;
        config.features.pane_branch = false;
        config.save(&path).expect("save should succeed");

        let loaded = Config::load_or_default(&path);
        assert_eq!(loaded, config);
        assert!(!loaded.features.control_socket);
        assert!(!loaded.features.agent_notifications);
        assert!(!loaded.features.pane_titlebar);
        assert!(!loaded.features.pane_branch);
        assert!(loaded.features.bell_flash);

        std::fs::remove_dir_all(&dir).ok();
    }
}

#[cfg(test)]
mod claude_settings_tests {
    use super::*;

    fn temp_toml(tag: &str, body: &str) -> (std::path::PathBuf, std::path::PathBuf) {
        let dir = std::env::temp_dir().join(format!("monkeyshell_config_claude_{tag}_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("monkeyshell.toml");
        std::fs::write(&path, body).unwrap();
        (dir, path)
    }

    #[test]
    fn claude_defaults_to_no_model_and_visible_usage() {
        let settings = AssistantSettings::default();
        assert_eq!(settings.model, None);
        assert!(settings.show_usage);
        assert_eq!(Config::default().assistant, settings);
        assert_eq!(settings.effective_model(), None);
    }

    #[test]
    fn a_missing_claude_table_loads_the_defaults() {
        let (dir, path) = temp_toml("missing", "font_family = \"x\"\n");
        assert_eq!(Config::load_or_default(&path).assistant, AssistantSettings::default());
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn a_partial_claude_table_keeps_the_other_default() {
        let (dir, path) = temp_toml("partial", "[claude]\nmodel = \"haiku\"\n");
        let claude = Config::load_or_default(&path).assistant;
        assert_eq!(claude.model.as_deref(), Some("haiku"));
        assert!(claude.show_usage);
        let (dir2, path2) = temp_toml("partial2", "[claude]\nshow_usage = false\n");
        let claude = Config::load_or_default(&path2).assistant;
        assert_eq!(claude.model, None);
        assert!(!claude.show_usage);
        std::fs::remove_dir_all(&dir).ok();
        std::fs::remove_dir_all(&dir2).ok();
    }

    #[test]
    fn a_blank_model_means_the_cli_default() {
        let settings = AssistantSettings { model: Some("   ".to_string()), ..AssistantSettings::default() };
        assert_eq!(settings.effective_model(), None);
        let named = AssistantSettings { model: Some(" opus ".to_string()), ..AssistantSettings::default() };
        assert_eq!(named.effective_model(), Some("opus"));
    }

    #[test]
    fn broken_claude_values_fall_back_without_panicking() {
        let (dir, path) = temp_toml("broken", "[claude]\nmodel = 5\nshow_usage = \"maybe\"\n");
        let (config, status) = Config::load_with_status(&path);
        assert_eq!(config, Config::default());
        assert!(status.is_some());
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn claude_settings_round_trip_through_save_and_load() {
        let (dir, path) = temp_toml("roundtrip", "");
        let mut config = Config::default();
        config.assistant.model = Some("claude-haiku-4-5".to_string());
        config.assistant.show_usage = false;
        config.assistant.enabled = true;
        config.assistant.reply_language = "Spanish".to_string();
        config.assistant.confirm_before_send = false;
        config.save(&path).unwrap();
        assert_eq!(Config::load_or_default(&path), config);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn ask_claude_is_off_by_default() {
        let settings = AssistantSettings::default();
        assert!(!settings.enabled);
        assert!(settings.reply_language.is_empty());
        assert!(!Config::default().assistant.enabled);
    }

    #[test]
    fn confirm_before_send_defaults_to_true_and_tolerates_bad_values() {
        assert!(AssistantSettings::default().confirm_before_send);
        let (dir, path) = temp_toml("confirm_absent", "[claude]\nenabled = true\n");
        assert!(Config::load_or_default(&path).assistant.confirm_before_send);
        std::fs::write(&path, "[claude]\nenabled = true\nconfirm_before_send = false\n").unwrap();
        let loaded = Config::load_or_default(&path);
        assert!(!loaded.assistant.confirm_before_send);
        assert!(loaded.assistant.enabled);
        std::fs::write(&path, "[claude]\nenabled = true\nconfirm_before_send = \"maybe\"\n").unwrap();
        let broken = Config::load_or_default(&path);
        assert!(broken.assistant.confirm_before_send);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn an_absent_claude_table_leaves_it_disabled() {
        let (dir, path) = temp_toml("absent_enabled", "font_size = 14.0\n");
        assert!(!Config::load_or_default(&path).assistant.enabled);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn a_claude_table_without_the_key_counts_as_enabled() {
        let (dir, path) = temp_toml("legacy_enabled", "[claude]\nmodel = \"haiku\"\n");
        assert!(Config::load_or_default(&path).assistant.enabled);
        let (dir2, path2) = temp_toml("legacy_enabled_empty", "[claude]\n");
        assert!(Config::load_or_default(&path2).assistant.enabled);
        std::fs::remove_dir_all(&dir).ok();
        std::fs::remove_dir_all(&dir2).ok();
    }

    #[test]
    fn an_explicit_enabled_value_wins() {
        let (dir, path) = temp_toml("explicit_false", "[claude]\nenabled = false\nmodel = \"haiku\"\n");
        assert!(!Config::load_or_default(&path).assistant.enabled);
        let (dir2, path2) = temp_toml("explicit_true", "[claude]\nenabled = true\n");
        assert!(Config::load_or_default(&path2).assistant.enabled);
        std::fs::remove_dir_all(&dir).ok();
        std::fs::remove_dir_all(&dir2).ok();
    }

    #[test]
    fn a_wrongly_typed_enabled_does_not_panic() {
        let (dir, path) = temp_toml("bad_enabled", "[claude]\nenabled = \"yes\"\n");
        let (config, status) = Config::load_with_status(&path);
        assert!(!config.assistant.enabled);
        assert!(status.is_some());
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn a_disabled_config_saves_enabled_false_and_reloads_disabled() {
        let (dir, path) = temp_toml("save_disabled", "");
        Config::default().save(&path).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("enabled = false"));
        assert!(!Config::load_or_default(&path).assistant.enabled);
        std::fs::remove_dir_all(&dir).ok();
    }
}

#[cfg(test)]
mod assistant_settings_tests {
    use super::*;

    fn temp_toml(tag: &str, body: &str) -> (std::path::PathBuf, std::path::PathBuf) {
        let dir = std::env::temp_dir().join(format!("monkeyshell_config_assistant_{tag}_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("monkeyshell.toml");
        std::fs::write(&path, body).unwrap();
        (dir, path)
    }

    fn load(tag: &str, body: &str) -> Config {
        let (dir, path) = temp_toml(tag, body);
        let config = Config::load_or_default(&path);
        std::fs::remove_dir_all(&dir).ok();
        config
    }

    #[test]
    fn the_default_provider_is_auto() {
        assert_eq!(AssistantSettings::default().provider, "auto");
        assert_eq!(load("default", "").assistant.provider, "auto");
        assert!(!AssistantSettings::default().acknowledge_tool_access);
    }

    #[test]
    fn a_legacy_claude_table_converts_to_the_claude_provider_with_the_same_values() {
        let settings = load("legacy", "[claude]\nmodel = \"opus\"\nshow_usage = false\nreply_language = \"Spanish\"\n").assistant;
        assert_eq!(settings.provider, "claude");
        assert_eq!(settings.model.as_deref(), Some("opus"));
        assert!(!settings.show_usage);
        assert!(settings.enabled);
        assert_eq!(settings.reply_language, "Spanish");
        assert!(settings.confirm_before_send);
    }

    #[test]
    fn the_assistant_table_wins_over_the_claude_table_field_by_field() {
        let settings = load(
            "both",
            "[claude]\nmodel = \"opus\"\nshow_usage = false\nconfirm_before_send = false\n[assistant]\nmodel = \"haiku\"\nprovider = \"opencode\"\n",
        )
        .assistant;
        assert_eq!(settings.model.as_deref(), Some("haiku"));
        assert_eq!(settings.provider, "opencode");
        assert!(!settings.show_usage);
        assert!(!settings.confirm_before_send);
        assert!(settings.enabled);
    }

    #[test]
    fn an_assistant_table_without_a_provider_next_to_a_claude_table_keeps_claude() {
        let settings = load("both_noprov", "[claude]\nenabled = true\n[assistant]\nshow_usage = false\n").assistant;
        assert_eq!(settings.provider, "claude");
        let alone = load("alone_noprov", "[assistant]\nshow_usage = false\n").assistant;
        assert_eq!(alone.provider, "auto");
        assert!(alone.enabled);
    }

    #[test]
    fn a_legacy_enabled_value_survives_the_migration() {
        assert!(load("legacy_on", "[claude]\nenabled = true\n").assistant.enabled);
        assert!(!load("legacy_off", "[claude]\nenabled = false\nmodel = \"x\"\n").assistant.enabled);
        assert!(!load("legacy_absent", "").assistant.enabled);
    }

    #[test]
    fn saving_writes_assistant_and_omits_claude() {
        let (dir, path) = temp_toml("save", "[claude]\nmodel = \"opus\"\nenabled = true\n");
        let config = Config::load_or_default(&path);
        config.save(&path).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("[assistant]"));
        assert!(!text.contains("[claude]"));
        assert!(text.contains("provider = \"claude\""));
        assert!(text.contains("ask_assistant"));
        assert_eq!(Config::load_or_default(&path), config);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn provider_tables_and_the_custom_command_round_trip() {
        let (dir, path) = temp_toml(
            "providers",
            "[assistant]\nprovider = \"codex\"\nacknowledge_tool_access = true\n[assistant.codex]\nbinary = \"/opt/codex\"\nextra_args = [\"--x\"]\n[assistant.custom]\ncommand = [\"my-agent\", \"--ask\"]\nstdin = true\nparser = \"ndjson_text\"\ntext_pointer = \"/a/b\"\n",
        );
        let config = Config::load_or_default(&path);
        let settings = &config.assistant;
        assert!(settings.acknowledge_tool_access);
        let codex = settings.overrides_for("codex").unwrap();
        assert_eq!(codex.binary.as_deref(), Some("/opt/codex"));
        assert_eq!(codex.extra_args, vec!["--x".to_string()]);
        let custom = settings.custom.as_ref().unwrap();
        assert_eq!(custom.command, vec!["my-agent".to_string(), "--ask".to_string()]);
        assert!(custom.stdin);
        assert_eq!(custom.text_pointer.as_deref(), Some("/a/b"));
        config.save(&path).unwrap();
        assert_eq!(Config::load_or_default(&path), config);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn broken_assistant_values_fall_back_without_panicking() {
        for (tag, body) in [
            ("b1", "[assistant]\nprovider = 5\n"),
            ("b2", "[assistant]\nacknowledge_tool_access = \"yes\"\n"),
            ("b3", "[assistant.codex]\nextra_args = 7\n"),
            ("b4", "[assistant.custom]\ncommand = \"x\"\n"),
            ("b5", "assistant = 3\n"),
        ] {
            let (dir, path) = temp_toml(tag, body);
            let (config, status) = Config::load_with_status(&path);
            assert_eq!(config, Config::default(), "{tag}");
            assert!(status.is_some(), "{tag}");
            std::fs::remove_dir_all(&dir).ok();
        }
    }

    #[test]
    fn a_blank_provider_falls_back_to_auto() {
        assert_eq!(load("blank", "[assistant]\nprovider = \"  \"\n").assistant.provider, "auto");
    }

    #[test]
    fn the_ask_shortcut_accepts_every_alias_and_saves_the_canonical_key() {
        for key in ["ask_claude", "ask_ai", "ask_assistant"] {
            assert_eq!(KeyAction::from_config_key(key), Some(KeyAction::AskAssistant), "{key}");
        }
        assert_eq!(KeyAction::AskAssistant.config_key(), "ask_assistant");
        for key in ["ask_claude", "ask_ai", "ask_assistant"] {
            let config = load(key, &format!("[keybindings]\n{key} = \"ctrl+shift+u\"\n"));
            assert_eq!(config.keybindings.get(KeyAction::AskAssistant).format(), "ctrl+shift+u", "{key}");
        }
    }
}

#[cfg(test)]
mod keybindings_tests {
    use super::*;

    #[test]
    fn default_tab_management_shortcuts_do_not_collide_with_each_other() {
        let defaults = Keybindings::default();
        let mut seen = std::collections::HashSet::new();
        for action in KeyAction::ALL {
            let combo = defaults.get(action);
            assert!(seen.insert((combo.ctrl, combo.shift, combo.key.clone())), "{action:?} collides");
        }
    }

    #[test]
    fn default_tab_navigation_uses_ctrl_page_up_and_down() {
        let defaults = Keybindings::default();
        let next = defaults.get(KeyAction::NextTab);
        let prev = defaults.get(KeyAction::PrevTab);
        assert!(next.ctrl && !next.shift && next.key == "pagedown");
        assert!(prev.ctrl && !prev.shift && prev.key == "pageup");
    }

    #[test]
    fn default_keybindings_match_the_legacy_hardcoded_shortcuts() {
        let defaults = Keybindings::default();
        let expected = [
            (KeyAction::SplitVertical, "e"),
            (KeyAction::SplitHorizontal, "o"),
            (KeyAction::ClosePane, "w"),
            (KeyAction::NewTab, "t"),
            (KeyAction::ToggleZoom, "x"),
            (KeyAction::ToggleBroadcast, "g"),
            (KeyAction::ToggleBroadcastGroupMember, "b"),
            (KeyAction::OpenPreferences, "p"),
            (KeyAction::CopySelection, "c"),
            (KeyAction::PasteClipboard, "v"),
        ];
        for (action, key) in expected {
            let combo = defaults.get(action);
            assert!(combo.ctrl, "{action:?} should default to ctrl held");
            assert!(combo.shift, "{action:?} should default to shift held");
            assert_eq!(combo.key, key, "{action:?} should default to key {key:?}");
        }
    }

    #[test]
    fn open_search_defaults_to_ctrl_shift_f_and_does_not_collide_with_any_other_default() {
        let defaults = Keybindings::default();
        let combo = defaults.get(KeyAction::OpenSearch);
        assert!(combo.ctrl);
        assert!(combo.shift);
        assert_eq!(combo.key, "f");
        assert_eq!(defaults.action_for(combo), Some(KeyAction::OpenSearch));
    }

    #[test]
    fn open_palette_defaults_to_ctrl_shift_space_and_does_not_collide_with_any_other_default() {
        let defaults = Keybindings::default();
        let combo = defaults.get(KeyAction::OpenPalette);
        assert!(combo.ctrl);
        assert!(combo.shift);
        assert_eq!(combo.key, "space");
        assert_eq!(defaults.action_for(combo), Some(KeyAction::OpenPalette));
        assert_eq!(KeyCombo::parse("ctrl+shift+space").as_ref(), Some(combo));
        assert_eq!(KeyAction::from_config_key("open_palette"), Some(KeyAction::OpenPalette));
    }

    #[test]
    fn toggle_fullscreen_defaults_to_f11_without_modifiers_and_does_not_collide() {
        let defaults = Keybindings::default();
        let combo = defaults.get(KeyAction::ToggleFullscreen);
        assert!(!combo.ctrl && !combo.shift);
        assert_eq!(combo.key, "f11");
        assert_eq!(defaults.action_for(combo), Some(KeyAction::ToggleFullscreen));
        assert_eq!(KeyCombo::parse("F11").as_ref(), Some(combo));
        assert_eq!(KeyAction::from_config_key("toggle_fullscreen"), Some(KeyAction::ToggleFullscreen));
        assert_eq!(KeyAction::ToggleFullscreen.label(), "Toggle fullscreen");
        assert_eq!(defaults.iter().filter(|(_, other)| *other == combo).count(), 1);
    }

    #[test]
    fn complete_env_defaults_to_ctrl_shift_i_and_does_not_collide_with_any_other_default() {
        let defaults = Keybindings::default();
        let combo = defaults.get(KeyAction::CompleteEnv);
        assert!(combo.ctrl && combo.shift);
        assert_eq!(combo.key, "i");
        assert_eq!(defaults.action_for(combo), Some(KeyAction::CompleteEnv));
        assert_eq!(KeyAction::from_config_key("complete_env"), Some(KeyAction::CompleteEnv));
        assert_eq!(defaults.iter().filter(|(_, other)| *other == combo).count(), 1);
    }

    #[test]
    fn show_agents_defaults_to_ctrl_shift_d_and_does_not_collide_with_any_other_default() {
        let defaults = Keybindings::default();
        let combo = defaults.get(KeyAction::ShowAgents);
        assert!(combo.ctrl && combo.shift);
        assert_eq!(combo.key, "d");
        assert_eq!(defaults.action_for(combo), Some(KeyAction::ShowAgents));
        assert_eq!(KeyCombo::parse("ctrl+shift+d").as_ref(), Some(combo));
        assert_eq!(KeyAction::from_config_key("show_agents"), Some(KeyAction::ShowAgents));
        assert_eq!(KeyAction::ShowAgents.label(), "Agents overview");
        assert!(KeyAction::ALL.contains(&KeyAction::ShowAgents));
        assert_eq!(defaults.iter().filter(|(_, other)| *other == combo).count(), 1);
    }

    #[test]
    fn every_default_shortcut_is_unique() {
        let defaults = Keybindings::default();
        let combos: Vec<_> = defaults.iter().map(|(_, combo)| combo.clone()).collect();
        for (i, a) in combos.iter().enumerate() {
            assert!(!combos[i + 1..].contains(a), "duplicate default {}", a.format());
        }
        assert_eq!(combos.len(), KeyAction::ALL.len());
    }

    #[test]
    fn show_changes_defaults_to_ctrl_shift_j_and_does_not_collide_with_any_other_default() {
        let defaults = Keybindings::default();
        let combo = defaults.get(KeyAction::ShowChanges);
        assert!(combo.ctrl);
        assert!(combo.shift);
        assert_eq!(combo.key, "j");
        assert_eq!(defaults.action_for(combo), Some(KeyAction::ShowChanges));
        assert_eq!(KeyCombo::parse("ctrl+shift+j").as_ref(), Some(combo));
        assert_eq!(KeyAction::from_config_key("show_changes"), Some(KeyAction::ShowChanges));
        assert_eq!(KeyAction::ShowChanges.label(), "Git changes");
        let same = defaults.iter().filter(|(_, other)| *other == combo).count();
        assert_eq!(same, 1);
    }

    #[test]
    fn prompt_navigation_and_last_output_actions_have_unique_ctrl_shift_defaults() {
        let defaults = Keybindings::default();
        let expected = [
            (KeyAction::PrevPrompt, "z", "prev_prompt"),
            (KeyAction::NextPrompt, "n", "next_prompt"),
            (KeyAction::CopyLastOutput, "l", "copy_last_output"),
            (KeyAction::SelectLastOutput, "s", "select_last_output"),
        ];
        for (action, key, config_key) in expected {
            let combo = defaults.get(action);
            assert!(combo.ctrl && combo.shift);
            assert_eq!(combo.key, key);
            assert_eq!(defaults.action_for(combo), Some(action));
            assert_eq!(KeyAction::from_config_key(config_key), Some(action));
            assert!(KeyAction::ALL.contains(&action));
            assert_eq!(defaults.iter().filter(|(_, other)| *other == combo).count(), 1);
            assert!(!action.label().is_empty());
        }
    }

    #[test]
    fn every_key_action_has_a_distinct_config_key() {
        let mut keys: Vec<&str> = KeyAction::ALL.iter().map(|action| action.config_key()).collect();
        let before = keys.len();
        keys.sort_unstable();
        keys.dedup();
        assert_eq!(keys.len(), before);
    }

    #[test]
    fn config_key_round_trips_through_from_config_key() {
        for action in KeyAction::ALL {
            assert_eq!(KeyAction::from_config_key(action.config_key()), Some(action));
        }
    }

    #[test]
    fn unknown_config_key_returns_none() {
        assert_eq!(KeyAction::from_config_key("not_a_real_action"), None);
    }

    #[test]
    fn key_combo_format_and_parse_round_trip() {
        let combo = KeyCombo::new(true, true, "e");
        assert_eq!(combo.format(), "ctrl+shift+e");
        assert_eq!(KeyCombo::parse(&combo.format()), Some(combo));
    }

    #[test]
    fn key_combo_parse_is_case_insensitive_and_normalizes_the_key_to_lowercase() {
        assert_eq!(KeyCombo::parse("CTRL+SHIFT+E"), Some(KeyCombo::new(true, true, "e")));
    }

    #[test]
    fn key_combo_parse_accepts_a_bare_key_with_no_modifiers() {
        assert_eq!(KeyCombo::parse("f1"), Some(KeyCombo::new(false, false, "f1")));
    }

    #[test]
    fn key_combo_parse_rejects_an_empty_string() {
        assert_eq!(KeyCombo::parse(""), None);
    }

    #[test]
    fn key_combo_parse_rejects_two_keys_with_no_recognizable_modifier_between_them() {
        assert_eq!(KeyCombo::parse("e+o"), None);
    }

    #[test]
    fn keybindings_get_returns_the_combo_for_an_action() {
        let bindings = Keybindings::default();
        assert_eq!(bindings.get(KeyAction::NewTab), &KeyCombo::new(true, true, "t"));
    }

    #[test]
    fn keybindings_action_for_finds_the_action_bound_to_a_combo() {
        let bindings = Keybindings::default();
        assert_eq!(
            bindings.action_for(&KeyCombo::new(true, true, "t")),
            Some(KeyAction::NewTab)
        );
        assert_eq!(bindings.action_for(&KeyCombo::new(true, true, "q")), None);
    }

    #[test]
    fn keybindings_set_rebinds_without_a_collision() {
        let mut bindings = Keybindings::default();
        let displaced = bindings.set(KeyAction::NewTab, KeyCombo::new(true, false, "n"));
        assert_eq!(displaced, None);
        assert_eq!(bindings.get(KeyAction::NewTab), &KeyCombo::new(true, false, "n"));
    }

    #[test]
    fn keybindings_set_on_a_colliding_combo_swaps_the_two_actions_bindings() {
        let mut bindings = Keybindings::default();
        let new_tab_was = bindings.get(KeyAction::NewTab).clone();
        let close_pane_was = bindings.get(KeyAction::ClosePane).clone();

        let displaced = bindings.set(KeyAction::NewTab, close_pane_was.clone());

        assert_eq!(displaced, Some(KeyAction::ClosePane));
        assert_eq!(bindings.get(KeyAction::NewTab), &close_pane_was);
        assert_eq!(bindings.get(KeyAction::ClosePane), &new_tab_was);
    }

    #[test]
    fn keybindings_set_to_its_own_current_combo_is_a_no_op_not_a_self_collision() {
        let mut bindings = Keybindings::default();
        let current = bindings.get(KeyAction::NewTab).clone();
        let displaced = bindings.set(KeyAction::NewTab, current.clone());
        assert_eq!(displaced, None);
        assert_eq!(bindings.get(KeyAction::NewTab), &current);
    }

    #[test]
    fn config_default_keybindings_equal_keybindings_default() {
        assert_eq!(Config::default().keybindings, Keybindings::default());
    }

    #[test]
    fn config_save_then_load_round_trips_a_remapped_keybinding() {
        let dir = std::env::temp_dir().join(format!(
            "monkeyshell_config_keybindings_roundtrip_{}",
            std::process::id()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("monkeyshell.toml");

        let mut config = Config::default();
        config.keybindings.set_exact(KeyAction::NewTab, KeyCombo::new(true, false, "n"));
        config.save(&path).expect("save should succeed");

        let loaded = Config::load_or_default(&path);
        assert_eq!(loaded, config);
        assert_eq!(loaded.keybindings.get(KeyAction::NewTab), &KeyCombo::new(true, false, "n"));

        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn config_load_ignores_an_unknown_keybindings_action_instead_of_failing() {
        let dir = std::env::temp_dir().join(format!(
            "monkeyshell_config_keybindings_unknown_action_{}",
            std::process::id()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("monkeyshell.toml");
        std::fs::write(
            &path,
            "font_family = \"x\"\n[colors]\nbackground = \"#1e1e2e\"\nforeground = \"#cdd6f4\"\n\
             [keybindings]\nnot_a_real_action = \"ctrl+shift+q\"\n",
        )
        .unwrap();

        let cfg = Config::load_or_default(&path);
        assert_eq!(cfg.keybindings, Keybindings::default());

        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn config_load_ignores_an_unparseable_keybinding_value_instead_of_failing() {
        let dir = std::env::temp_dir().join(format!(
            "monkeyshell_config_keybindings_unparseable_{}",
            std::process::id()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("monkeyshell.toml");
        std::fs::write(
            &path,
            "font_family = \"x\"\n[colors]\nbackground = \"#1e1e2e\"\nforeground = \"#cdd6f4\"\n\
             [keybindings]\nnew_tab = \"\"\n",
        )
        .unwrap();

        let cfg = Config::load_or_default(&path);
        assert_eq!(cfg.keybindings.get(KeyAction::NewTab), Keybindings::default().get(KeyAction::NewTab));

        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn config_load_applies_a_valid_custom_keybinding_from_toml() {
        let dir = std::env::temp_dir().join(format!(
            "monkeyshell_config_keybindings_custom_{}",
            std::process::id()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("monkeyshell.toml");
        std::fs::write(
            &path,
            "font_family = \"x\"\n[colors]\nbackground = \"#1e1e2e\"\nforeground = \"#cdd6f4\"\n\
             [keybindings]\nnew_tab = \"ctrl+shift+n\"\n",
        )
        .unwrap();

        let cfg = Config::load_or_default(&path);
        assert_eq!(cfg.keybindings.get(KeyAction::NewTab), &KeyCombo::new(true, true, "n"));

        std::fs::remove_dir_all(&dir).ok();
    }
}

#[cfg(test)]
mod load_status_tests {
    use super::*;

    fn temp_path(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("monkeyshell_config_status_{tag}_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir.join("monkeyshell.toml")
    }

    #[test]
    fn a_missing_file_is_a_normal_first_run_with_no_issue() {
        let path = temp_path("missing");
        let (config, issue) = Config::load_with_status(&path);
        assert_eq!(config, Config::default());
        assert_eq!(issue, None);
    }

    #[test]
    fn malformed_toml_falls_back_to_defaults_and_says_so() {
        let path = temp_path("malformed");
        std::fs::write(&path, "font_size = [[[ nope").unwrap();
        let (config, issue) = Config::load_with_status(&path);
        assert_eq!(config, Config::default());
        let issue = issue.expect("a broken file must be reported");
        assert!(issue.contains("not valid TOML"), "{issue}");
    }

    #[test]
    fn a_bad_color_falls_back_to_defaults_and_says_so() {
        let path = temp_path("badcolor");
        std::fs::write(
            &path,
            "font_family = \"x\"\n[colors]\nbackground = \"not-a-color\"\nforeground = \"#cdd6f4\"\n",
        )
        .unwrap();
        let (_, issue) = Config::load_with_status(&path);
        assert!(issue.expect("a bad color must be reported").contains("invalid value"));
    }

    #[test]
    fn a_valid_file_reports_no_issue() {
        let path = temp_path("valid");
        Config::default().save(&path).unwrap();
        let (_, issue) = Config::load_with_status(&path);
        assert_eq!(issue, None);
    }
}

#[cfg(test)]
pub(crate) fn test_unique() -> usize {
    static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    NEXT.fetch_add(1, std::sync::atomic::Ordering::SeqCst)
}
