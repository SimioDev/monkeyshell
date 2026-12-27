use serde_json::{Map, Value, json};

use monkeyshell_ui::tr_args;

pub const DEFAULT_READ_LINES: usize = 100;
pub const MAX_READ_LINES: usize = 2000;
pub const DEFAULT_READ_CHARS: usize = 20_000;
pub const MAX_READ_CHARS: usize = 100_000;
pub const MAX_COMMAND_CHARS: usize = 4096;
pub const MAX_TITLE_CHARS: usize = 100;
pub const MAX_MESSAGE_CHARS: usize = 500;
pub const MAX_QUESTION_CHARS: usize = 1000;
pub const MAX_OPTIONS: usize = 8;
pub const MAX_OPTION_CHARS: usize = 100;
pub const DEFAULT_ASK_SECONDS: u64 = 120;
pub const MIN_ASK_SECONDS: u64 = 5;
pub const MAX_ASK_SECONDS: u64 = 600;

pub const TOOL_NAMES: [&str; 5] =
    ["terminal_list_panes", "terminal_read", "terminal_run", "terminal_notify", "terminal_ask_user"];

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ToolCall {
    ListPanes { all: bool },
    Read { pane_id: Option<u64>, lines: usize, last_block: bool, max_chars: usize },
    Run { command: String, cwd: Option<String>, title: Option<String> },
    Notify { title: Option<String>, message: String },
    Ask { question: String, options: Vec<String>, allow_text: bool, timeout_secs: u64 },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ParseError {
    UnknownTool(String),
    Invalid(String),
}

impl ToolCall {
    pub fn wire(&self) -> (&'static str, Value) {
        match self {
            ToolCall::ListPanes { all } => ("terminal_list_panes", json!({"all": all})),
            ToolCall::Read { pane_id, lines, last_block, max_chars } => (
                "terminal_read",
                json!({"pane_id": pane_id, "lines": lines, "last_block": last_block, "max_chars": max_chars}),
            ),
            ToolCall::Run { command, cwd, title } => ("terminal_run", json!({"command": command, "cwd": cwd, "title": title})),
            ToolCall::Notify { title, message } => ("terminal_notify", json!({"title": title, "message": message})),
            ToolCall::Ask { question, options, allow_text, timeout_secs } => (
                "terminal_ask_user",
                json!({"question": question, "options": options, "allow_text": allow_text, "timeout_seconds": timeout_secs}),
            ),
        }
    }
}

pub fn tool_list() -> Value {
    json!([
        {
            "name": "terminal_list_panes",
            "title": "List terminal panes",
            "description": "List the MonkeyShell terminal panes this agent may see. By default only the pane the agent itself runs in (plus any panes it opened with terminal_run) are listed, with id, title, working directory, detected agent and agent state. Set all=true to list every pane of the window; the user is asked for permission the first time.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "all": {"type": "boolean", "description": "List every pane instead of only your own. Requires the user's permission."}
                },
                "additionalProperties": false
            },
            "annotations": {"readOnlyHint": true, "destructiveHint": false, "openWorldHint": false}
        },
        {
            "name": "terminal_read",
            "title": "Read terminal output",
            "description": "Read recent text from a terminal pane: the last N lines or the output of the last finished command block. Without pane_id it reads your own pane. Reading any other pane (except panes you opened with terminal_run) asks the user for permission. Output is plain text with control sequences removed and is capped in size; a truncated flag tells you when older text was cut.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "pane_id": {"type": "integer", "minimum": 1, "description": "Pane id from terminal_list_panes. Omit to read your own pane."},
                    "lines": {"type": "integer", "minimum": 1, "maximum": MAX_READ_LINES, "description": "How many of the most recent lines to return (default 100)."},
                    "last_block": {"type": "boolean", "description": "Return only the output of the last command block (needs shell integration) instead of the last lines."},
                    "max_chars": {"type": "integer", "minimum": 1, "maximum": MAX_READ_CHARS, "description": "Hard cap on returned characters; the most recent text is kept (default 20000)."}
                },
                "additionalProperties": false
            },
            "annotations": {"readOnlyHint": true, "destructiveHint": false, "openWorldHint": false}
        },
        {
            "name": "terminal_run",
            "title": "Run a command in a new tab",
            "description": "Run a shell command in a NEW MonkeyShell tab and return the new pane id. It never types into a pane where the user is working. The user always sees the full command and must approve it (once, for the session, or deny). The tab stays open after the command exits so you can read the result with terminal_read using the returned pane_id.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "command": {"type": "string", "minLength": 1, "maxLength": MAX_COMMAND_CHARS, "description": "Shell command line, run with the user's shell -c."},
                    "cwd": {"type": "string", "description": "Working directory; defaults to the directory of your own pane."},
                    "title": {"type": "string", "maxLength": MAX_TITLE_CHARS, "description": "Optional tab title."}
                },
                "required": ["command"],
                "additionalProperties": false
            },
            "annotations": {"readOnlyHint": false, "destructiveHint": true, "idempotentHint": false, "openWorldHint": false}
        },
        {
            "name": "terminal_notify",
            "title": "Notify the user",
            "description": "Show a short notice in the MonkeyShell window of the user, for example when a long task finishes. Does not wait for any answer and is rate limited.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "message": {"type": "string", "minLength": 1, "maxLength": MAX_MESSAGE_CHARS, "description": "The notice text."},
                    "title": {"type": "string", "maxLength": MAX_TITLE_CHARS, "description": "Optional short title."}
                },
                "required": ["message"],
                "additionalProperties": false
            },
            "annotations": {"readOnlyHint": false, "destructiveHint": false, "idempotentHint": false, "openWorldHint": false}
        },
        {
            "name": "terminal_ask_user",
            "title": "Ask the user a question",
            "description": "Show a question in the MonkeyShell window and wait for the user's answer. Offer a few options to choose from, free text, or both. Returns the chosen option or the typed text. Fails with a clear error if the user dismisses it with Esc or does not answer before the timeout.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "question": {"type": "string", "minLength": 1, "maxLength": MAX_QUESTION_CHARS, "description": "The question to show."},
                    "options": {"type": "array", "items": {"type": "string", "minLength": 1, "maxLength": MAX_OPTION_CHARS}, "maxItems": MAX_OPTIONS, "description": "Buttons to choose from."},
                    "allow_text": {"type": "boolean", "description": "Also let the user type a free answer (default true when there are no options)."},
                    "timeout_seconds": {"type": "integer", "minimum": MIN_ASK_SECONDS, "maximum": MAX_ASK_SECONDS, "description": "How long to wait (default 120)."}
                },
                "required": ["question"],
                "additionalProperties": false
            },
            "annotations": {"readOnlyHint": false, "destructiveHint": false, "idempotentHint": false, "openWorldHint": false}
        }
    ])
}

fn invalid(name: &str, reason: String) -> ParseError {
    ParseError::Invalid(tr_args("mcp.err.invalid_arg", &[("name", name), ("reason", &reason)]))
}

fn reason(key: &'static str, args: &[(&str, &str)]) -> String {
    tr_args(key, args)
}

fn opt_bool(args: &Map<String, Value>, name: &str) -> Result<Option<bool>, ParseError> {
    match args.get(name) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Bool(value)) => Ok(Some(*value)),
        Some(_) => Err(invalid(name, reason("mcp.arg.boolean", &[]))),
    }
}

fn opt_uint(args: &Map<String, Value>, name: &str, min: u64, max: u64) -> Result<Option<u64>, ParseError> {
    match args.get(name) {
        None | Some(Value::Null) => Ok(None),
        Some(value) => {
            let number = value.as_u64().or_else(|| value.as_f64().filter(|f| f.fract() == 0.0 && *f >= 0.0).map(|f| f as u64));
            let range = || reason("mcp.arg.range", &[("min", &min.to_string()), ("max", &max.to_string())]);
            match number {
                Some(n) if (min..=max).contains(&n) => Ok(Some(n)),
                Some(_) => Err(invalid(name, range())),
                None if value.is_number() => Err(invalid(name, range())),
                None => Err(invalid(name, reason("mcp.arg.integer", &[]))),
            }
        }
    }
}

fn opt_string(args: &Map<String, Value>, name: &str, max: usize) -> Result<Option<String>, ParseError> {
    match args.get(name) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(text)) => {
            if text.chars().count() > max {
                return Err(invalid(name, reason("mcp.arg.too_long", &[("max", &max.to_string())])));
            }
            Ok(Some(text.clone()))
        }
        Some(_) => Err(invalid(name, reason("mcp.arg.string", &[]))),
    }
}

fn required_string(args: &Map<String, Value>, name: &str, max: usize) -> Result<String, ParseError> {
    let text = opt_string(args, name, max)?.ok_or_else(|| invalid(name, reason("mcp.arg.required", &[])))?;
    if text.trim().is_empty() {
        return Err(invalid(name, reason("mcp.arg.empty", &[])));
    }
    Ok(text)
}

pub fn parse_call(name: &str, arguments: &Value) -> Result<ToolCall, ParseError> {
    if !TOOL_NAMES.contains(&name) {
        return Err(ParseError::UnknownTool(name.to_string()));
    }
    let empty = Map::new();
    let args = match arguments {
        Value::Object(map) => map,
        Value::Null => &empty,
        _ => return Err(invalid("arguments", reason("mcp.arg.object", &[]))),
    };
    match name {
        "terminal_list_panes" => Ok(ToolCall::ListPanes { all: opt_bool(args, "all")?.unwrap_or(false) }),
        "terminal_read" => Ok(ToolCall::Read {
            pane_id: opt_uint(args, "pane_id", 1, u64::MAX)?,
            lines: opt_uint(args, "lines", 1, MAX_READ_LINES as u64)?.map_or(DEFAULT_READ_LINES, |n| n as usize),
            last_block: opt_bool(args, "last_block")?.unwrap_or(false),
            max_chars: opt_uint(args, "max_chars", 1, MAX_READ_CHARS as u64)?.map_or(DEFAULT_READ_CHARS, |n| n as usize),
        }),
        "terminal_run" => {
            let command = required_string(args, "command", MAX_COMMAND_CHARS)?;
            if command.contains('\0') {
                return Err(invalid("command", reason("mcp.arg.nul", &[])));
            }
            let cwd = opt_string(args, "cwd", 4096)?.filter(|text| !text.is_empty());
            if cwd.as_deref().is_some_and(|text| text.contains('\0')) {
                return Err(invalid("cwd", reason("mcp.arg.nul", &[])));
            }
            Ok(ToolCall::Run { command, cwd, title: opt_string(args, "title", MAX_TITLE_CHARS)?.filter(|t| !t.trim().is_empty()) })
        }
        "terminal_notify" => Ok(ToolCall::Notify {
            message: required_string(args, "message", MAX_MESSAGE_CHARS)?,
            title: opt_string(args, "title", MAX_TITLE_CHARS)?.filter(|t| !t.trim().is_empty()),
        }),
        _ => {
            let question = required_string(args, "question", MAX_QUESTION_CHARS)?;
            let options = match args.get("options") {
                None | Some(Value::Null) => Vec::new(),
                Some(Value::Array(items)) => {
                    if items.len() > MAX_OPTIONS {
                        return Err(invalid("options", reason("mcp.arg.too_many", &[("max", &MAX_OPTIONS.to_string())])));
                    }
                    let mut options = Vec::with_capacity(items.len());
                    for item in items {
                        let Value::String(text) = item else {
                            return Err(invalid("options", reason("mcp.arg.string", &[])));
                        };
                        if text.trim().is_empty() || text.chars().count() > MAX_OPTION_CHARS {
                            return Err(invalid("options", reason("mcp.arg.too_long", &[("max", &MAX_OPTION_CHARS.to_string())])));
                        }
                        options.push(text.clone());
                    }
                    options
                }
                Some(_) => return Err(invalid("options", reason("mcp.arg.array", &[]))),
            };
            let allow_text = opt_bool(args, "allow_text")?.unwrap_or(options.is_empty());
            Ok(ToolCall::Ask {
                question,
                options,
                allow_text,
                timeout_secs: opt_uint(args, "timeout_seconds", MIN_ASK_SECONDS, MAX_ASK_SECONDS)?.unwrap_or(DEFAULT_ASK_SECONDS),
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_list_has_the_five_tools_with_object_schemas_and_english_descriptions() {
        let list = tool_list();
        let tools = list.as_array().unwrap();
        let names: Vec<&str> = tools.iter().map(|tool| tool["name"].as_str().unwrap()).collect();
        assert_eq!(names, TOOL_NAMES);
        for tool in tools {
            assert_eq!(tool["inputSchema"]["type"], "object");
            assert!(tool["description"].as_str().unwrap().len() > 60);
            assert!(tool["name"].as_str().unwrap().chars().all(|c| c.is_ascii_alphanumeric() || c == '_'));
        }
    }

    #[test]
    fn defaults_apply_when_arguments_are_missing_or_null() {
        assert_eq!(parse_call("terminal_list_panes", &json!({})).unwrap(), ToolCall::ListPanes { all: false });
        assert_eq!(parse_call("terminal_list_panes", &Value::Null).unwrap(), ToolCall::ListPanes { all: false });
        assert_eq!(
            parse_call("terminal_read", &json!({})).unwrap(),
            ToolCall::Read { pane_id: None, lines: DEFAULT_READ_LINES, last_block: false, max_chars: DEFAULT_READ_CHARS }
        );
    }

    #[test]
    fn read_arguments_are_range_checked() {
        assert!(matches!(parse_call("terminal_read", &json!({"lines": 0})), Err(ParseError::Invalid(_))));
        assert!(matches!(parse_call("terminal_read", &json!({"lines": 999999})), Err(ParseError::Invalid(_))));
        assert!(matches!(parse_call("terminal_read", &json!({"lines": -4})), Err(ParseError::Invalid(_))));
        assert!(matches!(parse_call("terminal_read", &json!({"lines": "ten"})), Err(ParseError::Invalid(_))));
        assert!(matches!(parse_call("terminal_read", &json!({"pane_id": 0})), Err(ParseError::Invalid(_))));
        assert!(matches!(parse_call("terminal_read", &json!({"max_chars": 10_000_000})), Err(ParseError::Invalid(_))));
        assert!(matches!(parse_call("terminal_read", &json!({"last_block": "yes"})), Err(ParseError::Invalid(_))));
        assert_eq!(
            parse_call("terminal_read", &json!({"pane_id": 3, "lines": 5.0, "last_block": true, "max_chars": 50})).unwrap(),
            ToolCall::Read { pane_id: Some(3), lines: 5, last_block: true, max_chars: 50 }
        );
    }

    #[test]
    fn run_requires_a_bounded_non_empty_command_without_nul() {
        assert!(matches!(parse_call("terminal_run", &json!({})), Err(ParseError::Invalid(_))));
        assert!(matches!(parse_call("terminal_run", &json!({"command": "   "})), Err(ParseError::Invalid(_))));
        assert!(matches!(parse_call("terminal_run", &json!({"command": 5})), Err(ParseError::Invalid(_))));
        assert!(matches!(parse_call("terminal_run", &json!({"command": "a\u{0}b"})), Err(ParseError::Invalid(_))));
        let long = "x".repeat(MAX_COMMAND_CHARS + 1);
        assert!(matches!(parse_call("terminal_run", &json!({"command": long})), Err(ParseError::Invalid(_))));
        assert_eq!(
            parse_call("terminal_run", &json!({"command": "ls -la", "cwd": "/tmp", "title": "t"})).unwrap(),
            ToolCall::Run { command: "ls -la".into(), cwd: Some("/tmp".into()), title: Some("t".into()) }
        );
    }

    #[test]
    fn ask_validates_options_and_timeout() {
        assert!(matches!(parse_call("terminal_ask_user", &json!({"question": "q", "options": "a"})), Err(ParseError::Invalid(_))));
        assert!(matches!(parse_call("terminal_ask_user", &json!({"question": "q", "options": [1]})), Err(ParseError::Invalid(_))));
        let many: Vec<String> = (0..9).map(|i| i.to_string()).collect();
        assert!(matches!(parse_call("terminal_ask_user", &json!({"question": "q", "options": many})), Err(ParseError::Invalid(_))));
        assert!(matches!(parse_call("terminal_ask_user", &json!({"question": "q", "timeout_seconds": 1})), Err(ParseError::Invalid(_))));
        let call = parse_call("terminal_ask_user", &json!({"question": "q", "options": ["a", "b"]})).unwrap();
        assert_eq!(
            call,
            ToolCall::Ask { question: "q".into(), options: vec!["a".into(), "b".into()], allow_text: false, timeout_secs: DEFAULT_ASK_SECONDS }
        );
        let free = parse_call("terminal_ask_user", &json!({"question": "q"})).unwrap();
        assert!(matches!(free, ToolCall::Ask { allow_text: true, .. }));
    }

    #[test]
    fn notify_requires_a_message() {
        assert!(matches!(parse_call("terminal_notify", &json!({"title": "x"})), Err(ParseError::Invalid(_))));
        assert_eq!(
            parse_call("terminal_notify", &json!({"message": "done"})).unwrap(),
            ToolCall::Notify { title: None, message: "done".into() }
        );
    }

    #[test]
    fn unknown_tools_and_non_object_arguments_are_rejected() {
        assert_eq!(parse_call("rm_rf", &json!({})), Err(ParseError::UnknownTool("rm_rf".into())));
        assert!(matches!(parse_call("terminal_read", &json!([1, 2])), Err(ParseError::Invalid(_))));
        assert!(matches!(parse_call("terminal_read", &json!("x")), Err(ParseError::Invalid(_))));
    }

    #[test]
    fn every_call_survives_a_round_trip_through_its_wire_form() {
        let calls = [
            ToolCall::ListPanes { all: true },
            ToolCall::Read { pane_id: Some(4), lines: 9, last_block: true, max_chars: 77 },
            ToolCall::Read { pane_id: None, lines: 9, last_block: false, max_chars: 77 },
            ToolCall::Run { command: "ls".into(), cwd: None, title: Some("x".into()) },
            ToolCall::Notify { title: None, message: "m".into() },
            ToolCall::Ask { question: "q".into(), options: vec!["a".into()], allow_text: true, timeout_secs: 30 },
        ];
        for call in calls {
            let (name, arguments) = call.wire();
            assert_eq!(parse_call(name, &arguments).unwrap(), call);
        }
    }

    #[test]
    fn unknown_extra_properties_are_ignored_not_fatal() {
        assert!(parse_call("terminal_list_panes", &json!({"all": true, "bogus": 1})).is_ok());
    }
}
