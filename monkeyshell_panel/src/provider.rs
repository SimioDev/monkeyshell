use crate::{
    ASK_ENV, AssistantEvent, ClaudeStreamParser, CommandSpec, OutputParser, ask_args, binary_is_available,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ProviderKind {
    Claude,
    Codex,
    Gemini,
    Antigravity,
    OpenCode,
    Amp,
    Custom,
}

pub const AUTO_ORDER: [ProviderKind; 6] = [
    ProviderKind::Claude,
    ProviderKind::Codex,
    ProviderKind::Antigravity,
    ProviderKind::Gemini,
    ProviderKind::OpenCode,
    ProviderKind::Amp,
];

impl ProviderKind {
    pub const ALL: [ProviderKind; 7] = [
        ProviderKind::Claude,
        ProviderKind::Codex,
        ProviderKind::Gemini,
        ProviderKind::Antigravity,
        ProviderKind::OpenCode,
        ProviderKind::Amp,
        ProviderKind::Custom,
    ];

    pub fn id(self) -> &'static str {
        match self {
            ProviderKind::Claude => "claude",
            ProviderKind::Codex => "codex",
            ProviderKind::Gemini => "gemini",
            ProviderKind::Antigravity => "antigravity",
            ProviderKind::OpenCode => "opencode",
            ProviderKind::Amp => "amp",
            ProviderKind::Custom => "custom",
        }
    }

    pub fn from_id(id: &str) -> Option<ProviderKind> {
        let id = id.trim().to_ascii_lowercase();
        ProviderKind::ALL.into_iter().find(|kind| kind.id() == id)
    }

    pub fn label(self) -> &'static str {
        match self {
            ProviderKind::Claude => "Claude",
            ProviderKind::Codex => "Codex",
            ProviderKind::Gemini => "Gemini",
            ProviderKind::Antigravity => "Antigravity",
            ProviderKind::OpenCode => "OpenCode",
            ProviderKind::Amp => "Amp",
            ProviderKind::Custom => "Custom",
        }
    }

    pub fn default_binary(self) -> &'static str {
        match self {
            ProviderKind::Claude => "claude",
            ProviderKind::Codex => "codex",
            ProviderKind::Gemini => "gemini",
            ProviderKind::Antigravity => "agy",
            ProviderKind::OpenCode => "opencode",
            ProviderKind::Amp => "amp",
            ProviderKind::Custom => "",
        }
    }

    pub fn is_verified(self) -> bool {
        matches!(self, ProviderKind::Claude | ProviderKind::OpenCode | ProviderKind::Custom)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Guarantees {
    pub no_tools: bool,
    pub no_writes: bool,
    pub note: &'static str,
}

impl Guarantees {
    pub fn is_restricted(&self) -> bool {
        self.no_tools && self.no_writes
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProviderError {
    Unverified(&'static str),
    Misconfigured,
}

impl ProviderError {
    pub fn failure_code(&self) -> String {
        match self {
            ProviderError::Unverified(label) => format!("{}provider_unverified:{label}", crate::FAILURE_CODE_PREFIX),
            ProviderError::Misconfigured => format!("{}provider_misconfigured", crate::FAILURE_CODE_PREFIX),
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CustomCommand {
    pub command: Vec<String>,
    pub stdin: bool,
    pub parser: String,
    pub text_pointer: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProviderConfig {
    pub kind: ProviderKind,
    pub binary: Option<String>,
    pub model: Option<String>,
    pub extra_args: Vec<String>,
    pub custom: Option<CustomCommand>,
}

impl ProviderConfig {
    pub fn new(kind: ProviderKind) -> ProviderConfig {
        ProviderConfig { kind, binary: None, model: None, extra_args: Vec::new(), custom: None }
    }

    pub fn label(&self) -> &'static str {
        self.kind.label()
    }

    pub fn binary_name(&self) -> String {
        match (&self.kind, &self.custom) {
            (ProviderKind::Custom, Some(custom)) => custom.command.first().cloned().unwrap_or_default(),
            _ => self
                .binary
                .as_deref()
                .map(str::trim)
                .filter(|b| !b.is_empty())
                .unwrap_or(self.kind.default_binary())
                .to_string(),
        }
    }

    fn model_arg(&self) -> Option<&str> {
        self.model.as_deref().map(str::trim).filter(|m| !m.is_empty())
    }

    pub fn command(&self, prompt: &str) -> Result<CommandSpec, ProviderError> {
        let env = vec![(ASK_ENV.to_string(), "1".to_string())];
        match self.kind {
            ProviderKind::Claude => {
                let mut args = ask_args(prompt, self.model_arg());
                args.extend(self.extra_args.iter().cloned());
                Ok(CommandSpec { program: self.binary_name(), args, env, ..CommandSpec::default() })
            }
            ProviderKind::OpenCode => {
                let mut args = vec!["run".to_string()];
                if let Some(model) = self.model_arg() {
                    args.push("--model".to_string());
                    args.push(model.to_string());
                }
                args.extend(self.extra_args.iter().cloned());
                args.push(prompt.to_string());
                Ok(CommandSpec { program: self.binary_name(), args, env, ..CommandSpec::default() })
            }
            ProviderKind::Custom => {
                let custom = self.custom.as_ref().ok_or(ProviderError::Misconfigured)?;
                let (program, fixed) = custom.command.split_first().ok_or(ProviderError::Misconfigured)?;
                if program.trim().is_empty() {
                    return Err(ProviderError::Misconfigured);
                }
                let mut args: Vec<String> = fixed.to_vec();
                args.extend(self.extra_args.iter().cloned());
                let stdin = if custom.stdin {
                    Some(prompt.to_string())
                } else {
                    args.push(prompt.to_string());
                    None
                };
                Ok(CommandSpec { program: program.clone(), args, stdin, env, ..CommandSpec::default() })
            }
            ProviderKind::Codex | ProviderKind::Gemini | ProviderKind::Antigravity | ProviderKind::Amp => {
                Err(ProviderError::Unverified(self.kind.label()))
            }
        }
    }

    pub fn parser(&self) -> Box<dyn OutputParser> {
        match self.kind {
            ProviderKind::Claude => Box::new(ClaudeStreamParser::new()),
            ProviderKind::Custom => match self.custom.as_ref().map(|c| c.parser.as_str()) {
                Some("claude_stream") => Box::new(ClaudeStreamParser::new()),
                Some("ndjson_text") => {
                    let pointer = self.custom.as_ref().and_then(|c| c.text_pointer.clone()).unwrap_or_default();
                    Box::new(NdjsonTextParser::new(pointer))
                }
                _ => Box::new(PlainParser::new()),
            },
            _ => Box::new(PlainParser::new()),
        }
    }

    pub fn guarantees(&self) -> Guarantees {
        match self.kind {
            ProviderKind::Claude => Guarantees {
                no_tools: true,
                no_writes: true,
                note: "Tools, MCP, user settings and session persistence are disabled.",
            },
            ProviderKind::Custom => Guarantees {
                no_tools: false,
                no_writes: false,
                note: "Runs a command you configured; MonkeyShell cannot vouch for what it does.",
            },
            _ => Guarantees {
                no_tools: false,
                no_writes: false,
                note: "Not verified: this agent may use tools and read or write files.",
            },
        }
    }
}

pub fn resolve_auto(detected: Option<ProviderKind>, available: impl Fn(&str) -> bool) -> Option<ProviderKind> {
    let usable = |kind: &ProviderKind| *kind != ProviderKind::Custom && available(kind.default_binary());
    let verified_detected = detected.filter(|kind| kind.is_verified() && *kind != ProviderKind::Custom);
    if let Some(kind) = verified_detected.filter(usable) {
        return Some(kind);
    }
    if let Some(kind) = AUTO_ORDER.iter().copied().filter(|k| k.is_verified()).find(usable) {
        return Some(kind);
    }
    if let Some(kind) = detected.filter(|k| *k != ProviderKind::Custom).filter(usable) {
        return Some(kind);
    }
    AUTO_ORDER.iter().copied().find(usable)
}

pub fn binary_for(kind: ProviderKind) -> bool {
    binary_is_available(kind.default_binary())
}

pub struct PlainParser {
    state: AnsiState,
    pending: Vec<u8>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum AnsiState {
    Text,
    Escape,
    EscapeIntermediate,
    Csi,
    Osc,
    OscEscape,
}

impl PlainParser {
    pub fn new() -> PlainParser {
        PlainParser { state: AnsiState::Text, pending: Vec::new() }
    }

    fn strip(&mut self, bytes: &[u8]) {
        for &byte in bytes {
            self.state = match (self.state, byte) {
                (AnsiState::Text, 0x1b) => AnsiState::Escape,
                (AnsiState::Text, _) => {
                    self.pending.push(byte);
                    AnsiState::Text
                }
                (AnsiState::Escape, b'[') => AnsiState::Csi,
                (AnsiState::Escape, b']') => AnsiState::Osc,
                (AnsiState::Escape, 0x20..=0x2f) => AnsiState::EscapeIntermediate,
                (AnsiState::Escape, 0x1b) => AnsiState::Escape,
                (AnsiState::Escape, _) => AnsiState::Text,
                (AnsiState::EscapeIntermediate, 0x20..=0x2f) => AnsiState::EscapeIntermediate,
                (AnsiState::EscapeIntermediate, _) => AnsiState::Text,
                (AnsiState::Csi, 0x40..=0x7e) => AnsiState::Text,
                (AnsiState::Csi, 0x1b) => AnsiState::Escape,
                (AnsiState::Csi, _) => AnsiState::Csi,
                (AnsiState::Osc, 0x07) => AnsiState::Text,
                (AnsiState::Osc, 0x1b) => AnsiState::OscEscape,
                (AnsiState::Osc, _) => AnsiState::Osc,
                (AnsiState::OscEscape, b'\\') => AnsiState::Text,
                (AnsiState::OscEscape, 0x1b) => AnsiState::OscEscape,
                (AnsiState::OscEscape, _) => AnsiState::Osc,
            };
        }
    }

    fn drain_valid(&mut self) -> Vec<AssistantEvent> {
        let mut events = Vec::new();
        match std::str::from_utf8(&self.pending) {
            Ok(text) => {
                if !text.is_empty() {
                    events.push(AssistantEvent::Chunk(text.to_string()));
                }
                self.pending.clear();
            }
            Err(err) => {
                let valid = err.valid_up_to();
                if valid > 0 {
                    events.push(AssistantEvent::Chunk(String::from_utf8_lossy(&self.pending[..valid]).into_owned()));
                    self.pending.drain(..valid);
                }
                if err.error_len().is_some() {
                    events.push(AssistantEvent::Chunk(String::from_utf8_lossy(&self.pending).into_owned()));
                    self.pending.clear();
                }
            }
        }
        events
    }
}

impl Default for PlainParser {
    fn default() -> Self {
        PlainParser::new()
    }
}

impl OutputParser for PlainParser {
    fn feed(&mut self, bytes: &[u8]) -> Vec<AssistantEvent> {
        self.strip(bytes);
        self.drain_valid()
    }

    fn finish(&mut self) -> Vec<AssistantEvent> {
        let rest = std::mem::take(&mut self.pending);
        if rest.is_empty() {
            Vec::new()
        } else {
            vec![AssistantEvent::Chunk(String::from_utf8_lossy(&rest).into_owned())]
        }
    }
}

pub struct NdjsonTextParser {
    pointer: String,
    buffer: Vec<u8>,
}

impl NdjsonTextParser {
    pub fn new(pointer: String) -> NdjsonTextParser {
        NdjsonTextParser { pointer, buffer: Vec::new() }
    }

    fn line_event(&self, raw: &[u8], events: &mut Vec<AssistantEvent>) {
        let line = String::from_utf8_lossy(raw);
        let line = line.trim();
        if line.is_empty() {
            return;
        }
        if let Ok(value) = serde_json::from_str::<serde_json::Value>(line)
            && let Some(text) = value.pointer(&self.pointer).and_then(|t| t.as_str())
            && !text.is_empty()
        {
            events.push(AssistantEvent::Chunk(text.to_string()));
        }
    }
}

impl OutputParser for NdjsonTextParser {
    fn feed(&mut self, bytes: &[u8]) -> Vec<AssistantEvent> {
        self.buffer.extend_from_slice(bytes);
        let mut events = Vec::new();
        while let Some(newline) = self.buffer.iter().position(|b| *b == b'\n') {
            let line: Vec<u8> = self.buffer.drain(..=newline).collect();
            self.line_event(&line, &mut events);
        }
        events
    }

    fn finish(&mut self) -> Vec<AssistantEvent> {
        let rest = std::mem::take(&mut self.buffer);
        let mut events = Vec::new();
        self.line_event(&rest, &mut events);
        events
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text_of(events: &[AssistantEvent]) -> String {
        events
            .iter()
            .filter_map(|e| if let AssistantEvent::Chunk(t) = e { Some(t.as_str()) } else { None })
            .collect()
    }

    fn config(kind: ProviderKind) -> ProviderConfig {
        ProviderConfig::new(kind)
    }

    #[test]
    fn provider_ids_round_trip_and_unknown_ids_are_rejected() {
        for kind in ProviderKind::ALL {
            assert_eq!(ProviderKind::from_id(kind.id()), Some(kind));
        }
        assert_eq!(ProviderKind::from_id(" Claude "), Some(ProviderKind::Claude));
        assert_eq!(ProviderKind::from_id("auto"), None);
        assert_eq!(ProviderKind::from_id(""), None);
    }

    #[test]
    fn claude_command_is_the_hardened_ask_args_with_the_ask_env() {
        let mut claude = config(ProviderKind::Claude);
        claude.model = Some(" haiku ".to_string());
        let spec = claude.command("question").unwrap();
        assert_eq!(spec.program, "claude");
        assert_eq!(spec.args, ask_args("question", Some("haiku")));
        assert_eq!(spec.env, vec![("MONKEYSHELL_ASK".to_string(), "1".to_string())]);
        claude.binary = Some("/opt/claude".to_string());
        assert_eq!(claude.command("q").unwrap().program, "/opt/claude");
    }

    #[test]
    fn claude_guarantees_are_the_only_restricted_ones() {
        assert!(config(ProviderKind::Claude).guarantees().is_restricted());
        for kind in [
            ProviderKind::Codex,
            ProviderKind::Gemini,
            ProviderKind::Antigravity,
            ProviderKind::OpenCode,
            ProviderKind::Amp,
            ProviderKind::Custom,
        ] {
            let guarantees = config(kind).guarantees();
            assert!(!guarantees.no_tools && !guarantees.no_writes, "{kind:?}");
            assert!(!guarantees.note.is_empty());
        }
    }

    #[test]
    fn opencode_runs_in_plain_text_without_auto_or_json() {
        let mut opencode = config(ProviderKind::OpenCode);
        let spec = opencode.command("why did it fail").unwrap();
        assert_eq!(spec.program, "opencode");
        assert_eq!(spec.args, vec!["run", "why did it fail"]);
        opencode.model = Some("provider/model".to_string());
        let spec = opencode.command("hi").unwrap();
        assert_eq!(spec.args, vec!["run", "--model", "provider/model", "hi"]);
        assert!(!spec.args.iter().any(|a| a == "--auto" || a == "--format"));
    }

    #[test]
    fn unverified_providers_refuse_to_build_a_command() {
        for kind in [ProviderKind::Codex, ProviderKind::Gemini, ProviderKind::Antigravity, ProviderKind::Amp] {
            let error = config(kind).command("x").unwrap_err();
            assert_eq!(error, ProviderError::Unverified(kind.label()));
            assert!(error.failure_code().starts_with("@code:provider_unverified:"));
            assert!(!kind.is_verified());
        }
    }

    #[test]
    fn custom_commands_pass_the_prompt_by_stdin_or_as_the_last_argument() {
        let mut custom = config(ProviderKind::Custom);
        assert_eq!(custom.command("x").unwrap_err(), ProviderError::Misconfigured);
        custom.custom = Some(CustomCommand { command: vec![], ..CustomCommand::default() });
        assert_eq!(custom.command("x").unwrap_err(), ProviderError::Misconfigured);
        custom.custom = Some(CustomCommand {
            command: vec!["my-agent".to_string(), "--ask".to_string()],
            stdin: false,
            parser: "plain".to_string(),
            text_pointer: None,
        });
        let spec = custom.command("hello").unwrap();
        assert_eq!(spec.program, "my-agent");
        assert_eq!(spec.args, vec!["--ask", "hello"]);
        assert_eq!(spec.stdin, None);
        custom.custom.as_mut().unwrap().stdin = true;
        let spec = custom.command("hello").unwrap();
        assert_eq!(spec.args, vec!["--ask"]);
        assert_eq!(spec.stdin.as_deref(), Some("hello"));
    }

    #[test]
    fn auto_prefers_a_verified_detected_agent_then_path_order() {
        let only = |names: &'static [&'static str]| move |bin: &str| names.contains(&bin);
        assert_eq!(resolve_auto(None, only(&["claude", "opencode"])), Some(ProviderKind::Claude));
        assert_eq!(resolve_auto(Some(ProviderKind::OpenCode), only(&["claude", "opencode"])), Some(ProviderKind::OpenCode));
        assert_eq!(resolve_auto(Some(ProviderKind::OpenCode), only(&["claude"])), Some(ProviderKind::Claude));
        assert_eq!(resolve_auto(Some(ProviderKind::Codex), only(&["codex", "claude"])), Some(ProviderKind::Claude));
        assert_eq!(resolve_auto(None, only(&["codex"])), Some(ProviderKind::Codex));
        assert_eq!(resolve_auto(None, only(&["agy", "gemini"])), Some(ProviderKind::Antigravity));
        assert_eq!(resolve_auto(None, only(&[])), None);
        assert_eq!(resolve_auto(Some(ProviderKind::Custom), only(&[])), None);
    }

    #[test]
    fn plain_parser_strips_ansi_across_chunk_boundaries() {
        let mut parser = PlainParser::new();
        let mut events = parser.feed(b"he\x1b[3");
        events.extend(parser.feed(b"1mllo\x1b[0m \x1b]0;title\x07wor"));
        events.extend(parser.feed(b"ld\x1b]8;;http://x\x1b"));
        events.extend(parser.feed(b"\\!\x1b(B"));
        events.extend(parser.finish());
        assert_eq!(text_of(&events), "hello world!");
    }

    #[test]
    fn plain_parser_keeps_utf8_split_across_chunks() {
        let mut parser = PlainParser::new();
        let bytes = "caf\u{e9} \u{1f600}".as_bytes();
        let mut events = parser.feed(&bytes[..4]);
        events.extend(parser.feed(&bytes[4..9]));
        events.extend(parser.feed(&bytes[9..]));
        events.extend(parser.finish());
        assert_eq!(text_of(&events), "caf\u{e9} \u{1f600}");
    }

    #[test]
    fn plain_parser_survives_garbage_and_an_unterminated_escape() {
        let mut parser = PlainParser::new();
        let mut events = parser.feed(&[0xff, 0xfe, b'a', 0x1b, b'[']);
        events.extend(parser.finish());
        assert!(text_of(&events).ends_with('a'));
        assert!(parser.feed(b"").is_empty());
    }

    #[test]
    fn plain_parser_passes_the_captured_opencode_error_event_through_as_text() {
        let line = "{\"type\":\"error\",\"error\":{\"name\":\"UnknownError\"}}\n";
        let mut parser = PlainParser::new();
        let mut events = parser.feed(line.as_bytes());
        events.extend(parser.finish());
        assert_eq!(text_of(&events), line);
    }

    #[test]
    fn ndjson_text_extracts_the_pointer_and_tolerates_junk() {
        let mut parser = NdjsonTextParser::new("/message/text".to_string());
        let mut events = parser.feed(b"{\"message\":{\"text\":\"one\"}}\nnot json\n{\"message\":{\"te");
        events.extend(parser.feed(b"xt\":\"two\"}}\n{\"other\":1}\n{\"message\":{\"text\":\"three\"}}"));
        events.extend(parser.finish());
        assert_eq!(text_of(&events), "onetwothree");
        let mut bad = NdjsonTextParser::new("not-a-pointer".to_string());
        assert!(bad.feed(b"{\"a\":1}\n").is_empty());
    }

    #[test]
    fn provider_parser_choice_follows_the_custom_parser_name() {
        let mut custom = config(ProviderKind::Custom);
        custom.custom = Some(CustomCommand {
            command: vec!["x".to_string()],
            stdin: false,
            parser: "claude_stream".to_string(),
            text_pointer: None,
        });
        let mut parser = custom.parser();
        let events = parser.feed(
            b"{\"type\":\"stream_event\",\"event\":{\"type\":\"content_block_delta\",\"delta\":{\"type\":\"text_delta\",\"text\":\"hi\"}}}\n",
        );
        assert_eq!(text_of(&events), "hi");
        custom.custom.as_mut().unwrap().parser = "anything".to_string();
        assert_eq!(text_of(&custom.parser().feed(b"raw")), "raw");
    }
}
