use serde_json::{Value, json};

use monkeyshell_ui::tr_args;

use super::sanitize::one_line;
use super::tools::{self, ParseError, ToolCall};

pub const PROTOCOL_MODERN: &str = "2026-07-28";
pub const PROTOCOLS_LEGACY: [&str; 4] = ["2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05"];
pub const MAX_LINE_BYTES: usize = 1 << 20;

const META_VERSION: &str = "io.modelcontextprotocol/protocolVersion";
const META_CLIENT: &str = "io.modelcontextprotocol/clientInfo";

pub const ERR_PARSE: i64 = -32700;
pub const ERR_INVALID_REQUEST: i64 = -32600;
pub const ERR_METHOD_NOT_FOUND: i64 = -32601;
pub const ERR_INVALID_PARAMS: i64 = -32602;
pub const ERR_UNSUPPORTED_VERSION: i64 = -32022;

#[derive(Debug, PartialEq)]
pub enum Action {
    Respond(Value),
    Ignore,
    Call { id: Value, modern: bool, client: String, call: ToolCall },
    Cancel { id: Value },
}

#[derive(Debug, Default)]
pub struct Session {
    legacy_client: Option<String>,
}

pub fn error_response(id: Value, code: i64, message: &str) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": message}})
}

fn result_response(id: Value, mut result: Value, modern: bool) -> Value {
    if modern && let Some(object) = result.as_object_mut() {
        object.insert("resultType".into(), json!("complete"));
    }
    json!({"jsonrpc": "2.0", "id": id, "result": result})
}

pub fn tool_result(id: Value, modern: bool, text: &str, is_error: bool) -> Value {
    result_response(id, json!({"content": [{"type": "text", "text": text}], "isError": is_error}), modern)
}

pub fn negotiate_legacy(requested: &str) -> &'static str {
    PROTOCOLS_LEGACY.iter().find(|version| **version == requested).copied().unwrap_or(PROTOCOLS_LEGACY[0])
}

fn server_info() -> Value {
    json!({"name": "monkeyshell", "title": "MonkeyShell", "version": env!("CARGO_PKG_VERSION")})
}

fn instructions() -> &'static str {
    "Tools to work with the MonkeyShell terminal that launched you. By default you only see your own pane. Running commands and reading other panes always asks the user for permission."
}

fn capabilities() -> Value {
    json!({"tools": {"listChanged": false}})
}

fn client_name(raw: Option<&Value>) -> String {
    raw.and_then(|info| info.get("name")).and_then(Value::as_str).map(|name| one_line(name, 64)).filter(|name| !name.is_empty()).unwrap_or_default()
}

impl Session {
    pub fn handle_line(&mut self, line: &str) -> Action {
        let value: Value = match serde_json::from_str(line) {
            Ok(value) => value,
            Err(_) => return Action::Respond(error_response(Value::Null, ERR_PARSE, "Parse error")),
        };
        let Some(object) = value.as_object() else {
            return Action::Respond(error_response(Value::Null, ERR_INVALID_REQUEST, "Invalid Request"));
        };
        if object.contains_key("result") || object.contains_key("error") {
            return Action::Ignore;
        }
        let Some(method) = object.get("method").and_then(Value::as_str) else {
            return Action::Respond(error_response(
                object.get("id").filter(|id| id.is_string() || id.is_number()).cloned().unwrap_or(Value::Null),
                ERR_INVALID_REQUEST,
                "Invalid Request",
            ));
        };
        let params = object.get("params").cloned().unwrap_or(Value::Null);
        let id = match object.get("id") {
            None => return self.handle_notification(method, &params),
            Some(id) if id.is_string() || id.is_number() => id.clone(),
            Some(_) => return Action::Respond(error_response(Value::Null, ERR_INVALID_REQUEST, "Invalid Request")),
        };
        self.handle_request(id, method, &params)
    }

    fn handle_notification(&mut self, method: &str, params: &Value) -> Action {
        if method == "notifications/cancelled"
            && let Some(id) = params.get("requestId").filter(|id| id.is_string() || id.is_number())
        {
            return Action::Cancel { id: id.clone() };
        }
        Action::Ignore
    }

    fn handle_request(&mut self, id: Value, method: &str, params: &Value) -> Action {
        if method == "initialize" {
            let Some(requested) = params.get("protocolVersion").and_then(Value::as_str) else {
                return Action::Respond(error_response(id, ERR_INVALID_PARAMS, "initialize requires params.protocolVersion"));
            };
            self.legacy_client = Some(client_name(params.get("clientInfo"))).filter(|name| !name.is_empty());
            return Action::Respond(result_response(
                id,
                json!({
                    "protocolVersion": negotiate_legacy(requested),
                    "capabilities": capabilities(),
                    "serverInfo": server_info(),
                    "instructions": instructions(),
                }),
                false,
            ));
        }
        let meta = params.get("_meta");
        let modern = match meta.and_then(|meta| meta.get(META_VERSION)) {
            None => false,
            Some(Value::String(version)) if version == PROTOCOL_MODERN => true,
            Some(other) => {
                let requested = other.as_str().map(str::to_string).unwrap_or_else(|| other.to_string());
                return Action::Respond(json!({
                    "jsonrpc": "2.0",
                    "id": id,
                    "error": {
                        "code": ERR_UNSUPPORTED_VERSION,
                        "message": "Unsupported protocol version",
                        "data": {"supported": [PROTOCOL_MODERN], "requested": one_line(&requested, 40)}
                    }
                }));
            }
        };
        let client = if modern {
            client_name(meta.and_then(|meta| meta.get(META_CLIENT)))
        } else {
            self.legacy_client.clone().unwrap_or_default()
        };
        match method {
            "ping" => Action::Respond(result_response(id, json!({}), modern)),
            "server/discover" => Action::Respond(result_response(
                id,
                json!({
                    "supportedVersions": [PROTOCOL_MODERN],
                    "capabilities": capabilities(),
                    "_meta": {"io.modelcontextprotocol/serverInfo": server_info()},
                    "instructions": instructions(),
                }),
                true,
            )),
            "tools/list" => Action::Respond(result_response(id, json!({"tools": tools::tool_list()}), modern)),
            "tools/call" => {
                let Some(name) = params.get("name").and_then(Value::as_str) else {
                    return Action::Respond(error_response(id, ERR_INVALID_PARAMS, "tools/call requires params.name"));
                };
                let arguments = params.get("arguments").cloned().unwrap_or(Value::Null);
                match tools::parse_call(name, &arguments) {
                    Ok(call) => Action::Call { id, modern, client, call },
                    Err(ParseError::UnknownTool(name)) => Action::Respond(error_response(
                        id,
                        ERR_INVALID_PARAMS,
                        &tr_args("mcp.err.unknown_tool", &[("name", &one_line(&name, 64))]),
                    )),
                    Err(ParseError::Invalid(message)) => Action::Respond(tool_result(id, modern, &message, true)),
                }
            }
            _ => Action::Respond(error_response(id, ERR_METHOD_NOT_FOUND, &format!("Method not found: {}", one_line(method, 64)))),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn respond(session: &mut Session, line: &str) -> Value {
        match session.handle_line(line) {
            Action::Respond(value) => value,
            other => panic!("expected a response, got {other:?}"),
        }
    }

    #[test]
    fn initialize_echoes_every_supported_legacy_version() {
        for version in PROTOCOLS_LEGACY {
            let mut session = Session::default();
            let reply = respond(
                &mut session,
                &json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":version,"capabilities":{},"clientInfo":{"name":"c","version":"1"}}}).to_string(),
            );
            assert_eq!(reply["result"]["protocolVersion"], version);
            assert_eq!(reply["id"], 1);
            assert_eq!(reply["result"]["serverInfo"]["name"], "monkeyshell");
            assert!(reply["result"]["capabilities"]["tools"].is_object());
            assert!(reply["result"].get("resultType").is_none());
        }
    }

    #[test]
    fn initialize_with_an_unknown_version_answers_with_the_latest_legacy_one() {
        let mut session = Session::default();
        for requested in ["1999-01-01", "2030-01-01", "", "2026-07-28"] {
            let reply = respond(&mut session, &json!({"jsonrpc":"2.0","id":"a","method":"initialize","params":{"protocolVersion":requested}}).to_string());
            assert_eq!(reply["result"]["protocolVersion"], PROTOCOLS_LEGACY[0]);
            assert_eq!(reply["id"], "a");
        }
    }

    #[test]
    fn initialize_without_a_version_is_an_invalid_params_error() {
        let mut session = Session::default();
        let reply = respond(&mut session, r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}"#);
        assert_eq!(reply["error"]["code"], ERR_INVALID_PARAMS);
        let reply = respond(&mut session, r#"{"jsonrpc":"2.0","id":1,"method":"initialize"}"#);
        assert_eq!(reply["error"]["code"], ERR_INVALID_PARAMS);
    }

    #[test]
    fn notifications_never_get_a_reply_even_when_unknown() {
        let mut session = Session::default();
        assert_eq!(session.handle_line(r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#), Action::Ignore);
        assert_eq!(session.handle_line(r#"{"jsonrpc":"2.0","method":"nope/nothing","params":{}}"#), Action::Ignore);
        assert_eq!(session.handle_line(r#"{"jsonrpc":"2.0","method":"tools/list"}"#), Action::Ignore);
    }

    #[test]
    fn cancel_notifications_name_the_request() {
        let mut session = Session::default();
        assert_eq!(
            session.handle_line(r#"{"jsonrpc":"2.0","method":"notifications/cancelled","params":{"requestId":7}}"#),
            Action::Cancel { id: json!(7) }
        );
        assert_eq!(session.handle_line(r#"{"jsonrpc":"2.0","method":"notifications/cancelled","params":{}}"#), Action::Ignore);
    }

    #[test]
    fn ping_answers_with_an_empty_result() {
        let mut session = Session::default();
        let reply = respond(&mut session, r#"{"jsonrpc":"2.0","id":9,"method":"ping"}"#);
        assert_eq!(reply, json!({"jsonrpc":"2.0","id":9,"result":{}}));
    }

    #[test]
    fn unknown_methods_get_method_not_found_with_the_request_id() {
        let mut session = Session::default();
        for method in ["resources/list", "prompts/list", "completion/complete", "bogus"] {
            let reply = respond(&mut session, &json!({"jsonrpc":"2.0","id":"x","method":method}).to_string());
            assert_eq!(reply["error"]["code"], ERR_METHOD_NOT_FOUND);
            assert_eq!(reply["id"], "x");
        }
    }

    #[test]
    fn broken_json_is_a_parse_error_with_a_null_id() {
        let mut session = Session::default();
        for line in ["{not json", "", "[", "{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":"] {
            let reply = respond(&mut session, line);
            assert_eq!(reply["error"]["code"], ERR_PARSE, "{line}");
            assert!(reply["id"].is_null());
        }
    }

    #[test]
    fn non_object_messages_and_batches_are_invalid_requests() {
        let mut session = Session::default();
        for line in ["5", "\"x\"", "null", "[]", "[{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"ping\"}]"] {
            let reply = respond(&mut session, line);
            assert_eq!(reply["error"]["code"], ERR_INVALID_REQUEST, "{line}");
        }
    }

    #[test]
    fn a_message_without_a_method_is_invalid_and_keeps_a_valid_id() {
        let mut session = Session::default();
        let reply = respond(&mut session, r#"{"jsonrpc":"2.0","id":4}"#);
        assert_eq!(reply["error"]["code"], ERR_INVALID_REQUEST);
        assert_eq!(reply["id"], 4);
    }

    #[test]
    fn null_or_structured_ids_are_rejected() {
        let mut session = Session::default();
        for id in [json!(null), json!([1]), json!({"a": 1}), json!(true)] {
            let reply = respond(&mut session, &json!({"jsonrpc":"2.0","id":id,"method":"ping"}).to_string());
            assert_eq!(reply["error"]["code"], ERR_INVALID_REQUEST);
            assert!(reply["id"].is_null());
        }
    }

    #[test]
    fn client_responses_are_ignored() {
        let mut session = Session::default();
        assert_eq!(session.handle_line(r#"{"jsonrpc":"2.0","id":1,"result":{}}"#), Action::Ignore);
        assert_eq!(session.handle_line(r#"{"jsonrpc":"2.0","id":1,"error":{"code":1,"message":"x"}}"#), Action::Ignore);
    }

    #[test]
    fn tools_list_returns_the_five_tools() {
        let mut session = Session::default();
        let reply = respond(&mut session, r#"{"jsonrpc":"2.0","id":2,"method":"tools/list"}"#);
        assert_eq!(reply["result"]["tools"].as_array().unwrap().len(), 5);
        assert!(reply["result"].get("resultType").is_none());
    }

    #[test]
    fn modern_requests_get_a_complete_result_type_and_discover_works() {
        let mut session = Session::default();
        let meta = json!({"io.modelcontextprotocol/protocolVersion": PROTOCOL_MODERN, "io.modelcontextprotocol/clientInfo": {"name": "Modern", "version": "1"}, "io.modelcontextprotocol/clientCapabilities": {}});
        let reply = respond(&mut session, &json!({"jsonrpc":"2.0","id":1,"method":"server/discover","params":{"_meta":meta}}).to_string());
        assert_eq!(reply["result"]["supportedVersions"], json!([PROTOCOL_MODERN]));
        assert_eq!(reply["result"]["resultType"], "complete");
        assert_eq!(reply["result"]["_meta"]["io.modelcontextprotocol/serverInfo"]["name"], "monkeyshell");
        let reply = respond(&mut session, &json!({"jsonrpc":"2.0","id":2,"method":"tools/list","params":{"_meta":meta}}).to_string());
        assert_eq!(reply["result"]["resultType"], "complete");
        assert_eq!(reply["result"]["tools"].as_array().unwrap().len(), 5);
    }

    #[test]
    fn an_unsupported_per_request_version_gets_the_documented_error_with_the_supported_list() {
        let mut session = Session::default();
        let meta = json!({"io.modelcontextprotocol/protocolVersion": "1900-01-01"});
        let reply = respond(&mut session, &json!({"jsonrpc":"2.0","id":1,"method":"tools/list","params":{"_meta":meta}}).to_string());
        assert_eq!(reply["error"]["code"], ERR_UNSUPPORTED_VERSION);
        assert_eq!(reply["error"]["data"]["supported"], json!([PROTOCOL_MODERN]));
        assert_eq!(reply["error"]["data"]["requested"], "1900-01-01");
        let meta = json!({"io.modelcontextprotocol/protocolVersion": 5});
        let reply = respond(&mut session, &json!({"jsonrpc":"2.0","id":1,"method":"ping","params":{"_meta":meta}}).to_string());
        assert_eq!(reply["error"]["code"], ERR_UNSUPPORTED_VERSION);
    }

    #[test]
    fn tools_call_with_valid_arguments_becomes_a_call_action_with_the_client_name() {
        let mut session = Session::default();
        respond(&mut session, r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-11-25","clientInfo":{"name":"claude-code\u001b[31m","version":"2"}}}"#);
        let action = session.handle_line(r#"{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"terminal_read","arguments":{"lines":5}}}"#);
        match action {
            Action::Call { id, modern, client, call } => {
                assert_eq!(id, 3);
                assert!(!modern);
                assert_eq!(client, "claude-code");
                assert!(matches!(call, ToolCall::Read { lines: 5, .. }));
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn tools_call_with_a_wrong_argument_is_a_tool_error_not_a_protocol_error() {
        let mut session = Session::default();
        let reply = respond(&mut session, r#"{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"terminal_read","arguments":{"lines":"many"}}}"#);
        assert_eq!(reply["result"]["isError"], true);
        assert!(reply["result"]["content"][0]["text"].as_str().unwrap().contains("lines"));
    }

    #[test]
    fn tools_call_with_an_unknown_tool_or_missing_name_is_invalid_params() {
        let mut session = Session::default();
        let reply = respond(&mut session, r#"{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"format_disk"}}"#);
        assert_eq!(reply["error"]["code"], ERR_INVALID_PARAMS);
        let reply = respond(&mut session, r#"{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{}}"#);
        assert_eq!(reply["error"]["code"], ERR_INVALID_PARAMS);
        let reply = respond(&mut session, r#"{"jsonrpc":"2.0","id":3,"method":"tools/call"}"#);
        assert_eq!(reply["error"]["code"], ERR_INVALID_PARAMS);
        let reply = respond(&mut session, r#"{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":5}}"#);
        assert_eq!(reply["error"]["code"], ERR_INVALID_PARAMS);
    }

    #[test]
    fn modern_tool_errors_also_carry_the_result_type() {
        let mut session = Session::default();
        let meta = json!({"io.modelcontextprotocol/protocolVersion": PROTOCOL_MODERN});
        let reply = respond(&mut session, &json!({"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"_meta":meta,"name":"terminal_run","arguments":{}}}).to_string());
        assert_eq!(reply["result"]["resultType"], "complete");
        assert_eq!(reply["result"]["isError"], true);
    }

    #[test]
    fn ids_can_be_strings_and_are_echoed_exactly() {
        let mut session = Session::default();
        let reply = respond(&mut session, r#"{"jsonrpc":"2.0","id":"abc-1","method":"ping"}"#);
        assert_eq!(reply["id"], "abc-1");
    }
}
