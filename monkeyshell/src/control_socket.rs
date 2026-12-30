use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;

use base64::Engine;
use base64::engine::general_purpose::STANDARD as BASE64;
use monkeyshell_platform::fs_private::set_mode;
use monkeyshell_platform::ipc::{self, peer_is_same_user};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::mcp::McpOp;
use crate::ui_control::UiOp;

pub use crate::control_request::ControlRequest;

#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
enum WireRequest {
    ListTabs,
    ListPanes {
        tab_id: usize,
    },
    ReadPane {
        pane_id: u64,
        #[serde(default)]
        lines: Option<usize>,
    },
    ReadBlock {
        pane_id: u64,
        block_id: i64,
    },
    SendInput {
        pane_id: u64,
        bytes: String,
    },
    Subscribe {
        pane_id: u64,
    },
    ActivityLog,
}

pub struct ControlSocketServer {
    pub requests: Receiver<ControlRequest>,
    socket_path: PathBuf,
}

impl ControlSocketServer {
    pub fn spawn() -> std::io::Result<ControlSocketServer> {
        ControlSocketServer::spawn_at(default_socket_path())
    }

    pub fn spawn_at(socket_path: PathBuf) -> std::io::Result<ControlSocketServer> {
        bind_and_serve(socket_path)
    }
}

impl Drop for ControlSocketServer {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.socket_path);
    }
}

fn bind_and_serve(socket_path: PathBuf) -> std::io::Result<ControlSocketServer> {
    if let Some(parent) = socket_path.parent() {
        std::fs::create_dir_all(parent)?;
        let _ = set_mode(parent, 0o700);
    }
    let _ = std::fs::remove_file(&socket_path);
    let listener = UnixListener::bind(&socket_path)?;
    set_mode(&socket_path, 0o600)?;

    let (requests_tx, requests_rx) = mpsc::channel();
    let our_uid = ipc::current_uid();
    thread::spawn(move || accept_loop(listener, requests_tx, our_uid));

    Ok(ControlSocketServer { requests: requests_rx, socket_path })
}

pub(crate) fn default_socket_path() -> PathBuf {
    monkeyshell_platform::dirs::runtime_base_dir().join("monkeyshell").join(format!("control-{}.sock", std::process::id()))
}

fn accept_loop(listener: UnixListener, requests: Sender<ControlRequest>, our_uid: u32) {
    for stream in listener.incoming() {
        let Ok(stream) = stream else { continue };
        if !peer_is_same_user(&stream, our_uid) {
            continue;
        }
        let requests = requests.clone();
        thread::spawn(move || handle_connection(stream, requests));
    }
}

fn handle_connection(stream: UnixStream, requests: Sender<ControlRequest>) {
    let Ok(mut writer) = stream.try_clone() else { return };
    let reader = BufReader::new(stream);
    for line in reader.lines() {
        let Ok(line) = line else { break };
        if line.trim().is_empty() {
            continue;
        }
        let parsed: Result<Value, _> = serde_json::from_str(&line);
        let is_mcp = matches!(&parsed, Ok(value) if value.get("op").and_then(Value::as_str) == Some("mcp_call"));
        let (request_id, is_ui) = match &parsed {
            Ok(value) => (
                value.get("id").cloned(),
                value.get("op").and_then(Value::as_str).is_some_and(|op| op.starts_with("ui_")),
            ),
            Err(_) => (None, false),
        };
        let with_id = |mut response: Value| {
            if let (Some(id), Some(object)) = (request_id.clone(), response.as_object_mut()) {
                object.insert("id".to_string(), id);
            }
            response
        };
        if is_mcp {
            let response = match parsed.map_err(|err| err.to_string()).and_then(|value| {
                serde_json::from_value::<McpOp>(value).map_err(|err| err.to_string())
            }) {
                Ok(op) => match dispatch_mcp(&requests, op, &writer) {
                    Some(response) => response,
                    None => break,
                },
                Err(err) => json!({ "ok": false, "code": "invalid", "error": format!("invalid request: {err}") }),
            };
            if write_line(&mut writer, &with_id(response)).is_err() {
                break;
            }
            continue;
        }
        if is_ui {
            let response = match parsed.map_err(|err| err.to_string()).and_then(|value| {
                serde_json::from_value::<UiOp>(value).map_err(|err| err.to_string())
            }) {
                Ok(op) => dispatch_ui(&requests, op),
                Err(err) => Some(json!({ "ok": false, "error": format!("invalid request: {err}") })),
            };
            match response {
                Some(response) => {
                    if write_line(&mut writer, &with_id(response)).is_err() {
                        break;
                    }
                }
                None => break,
            }
            continue;
        }
        match serde_json::from_str::<WireRequest>(&line) {
            Ok(WireRequest::Subscribe { pane_id }) => {
                subscribe_and_stream(pane_id, &requests, &mut writer);
                return;
            }
            Ok(request) => match dispatch(&requests, request) {
                Some(response) => {
                    if write_line(&mut writer, &with_id(response)).is_err() {
                        break;
                    }
                }
                None => break,
            },
            Err(err) => {
                let response = json!({ "ok": false, "error": format!("invalid request: {err}") });
                if write_line(&mut writer, &with_id(response)).is_err() {
                    break;
                }
            }
        }
    }
}

fn dispatch_mcp(requests: &Sender<ControlRequest>, op: McpOp, stream: &UnixStream) -> Option<Value> {
    let (reply, reply_rx) = mpsc::channel();
    let cancel = Arc::new(AtomicBool::new(false));
    requests.send(ControlRequest::Mcp { op, cancel: cancel.clone(), reply }).ok()?;
    crate::wake::wake();
    loop {
        match reply_rx.recv_timeout(std::time::Duration::from_millis(200)) {
            Ok(response) => return Some(response),
            Err(mpsc::RecvTimeoutError::Timeout) => {
                if ipc::peer_closed(stream) {
                    cancel.store(true, Ordering::SeqCst);
                    return None;
                }
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => return None,
        }
    }
}

fn dispatch_ui(requests: &Sender<ControlRequest>, op: UiOp) -> Option<Value> {
    let (reply, reply_rx) = mpsc::channel();
    requests.send(ControlRequest::Ui { op, reply }).ok()?;
    crate::wake::wake();
    reply_rx.recv().ok()
}

fn dispatch(requests: &Sender<ControlRequest>, request: WireRequest) -> Option<Value> {
    let (reply, reply_rx) = mpsc::channel();
    let sent = match request {
        WireRequest::ListTabs => requests.send(ControlRequest::ListTabs { reply }),
        WireRequest::ListPanes { tab_id } => requests.send(ControlRequest::ListPanes { tab_id, reply }),
        WireRequest::ReadPane { pane_id, lines } => {
            requests.send(ControlRequest::ReadPane { pane_id, lines, reply })
        }
        WireRequest::ReadBlock { pane_id, block_id } => {
            requests.send(ControlRequest::ReadBlock { pane_id, block_id, reply })
        }
        WireRequest::SendInput { pane_id, bytes } => match BASE64.decode(bytes.as_bytes()) {
            Ok(bytes) => requests.send(ControlRequest::SendInput { pane_id, bytes, reply }),
            Err(err) => return Some(json!({ "ok": false, "error": format!("invalid base64: {err}") })),
        },
        WireRequest::ActivityLog => requests.send(ControlRequest::ActivityLog { reply }),
        WireRequest::Subscribe { .. } => unreachable!("subscribe is dispatched separately"),
    };
    if sent.is_err() {
        return None;
    }
    crate::wake::wake();
    reply_rx.recv().ok()
}

fn subscribe_and_stream(pane_id: u64, requests: &Sender<ControlRequest>, writer: &mut UnixStream) {
    let (ack, ack_rx) = mpsc::channel();
    let (events, events_rx) = mpsc::channel();
    if requests.send(ControlRequest::Subscribe { pane_id, ack, events }).is_err() {
        return;
    }
    crate::wake::wake();
    let Ok(ack_response) = ack_rx.recv() else { return };
    if write_line(writer, &ack_response).is_err() {
        return;
    }
    if ack_response.get("ok").and_then(Value::as_bool) != Some(true) {
        return;
    }
    while let Ok(event) = events_rx.recv() {
        if write_line(writer, &event).is_err() {
            break;
        }
    }
}

fn write_line(writer: &mut UnixStream, value: &Value) -> std::io::Result<()> {
    let mut bytes = serde_json::to_vec(value).unwrap_or_default();
    bytes.push(b'\n');
    writer.write_all(&bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use monkeyshell_platform::ipc::is_same_user;
    #[cfg(unix)]
    use std::os::unix::net::UnixListener as StdUnixListener;

    #[test]
    fn ui_requests_parse_into_ui_ops_and_carry_an_optional_id() {
        let op: UiOp = serde_json::from_str(r#"{"op":"ui_action","name":"new_tab","id":7}"#).unwrap();
        assert!(matches!(op, UiOp::Action { ref name } if name == "new_tab"));
        let op: UiOp = serde_json::from_str(r#"{"op":"ui_state"}"#).unwrap();
        assert!(matches!(op, UiOp::State));
        assert!(serde_json::from_str::<UiOp>(r#"{"op":"ui_nope"}"#).is_err());
    }

    #[test]
    fn list_tabs_request_parses_with_no_fields() {
        let request: WireRequest = serde_json::from_str(r#"{"op":"list_tabs"}"#).unwrap();
        assert!(matches!(request, WireRequest::ListTabs));
    }

    #[test]
    fn list_panes_request_parses_its_tab_id() {
        let request: WireRequest = serde_json::from_str(r#"{"op":"list_panes","tab_id":2}"#).unwrap();
        assert!(matches!(request, WireRequest::ListPanes { tab_id: 2 }));
    }

    #[test]
    fn read_pane_request_parses_with_and_without_lines() {
        let with_lines: WireRequest =
            serde_json::from_str(r#"{"op":"read_pane","pane_id":3,"lines":100}"#).unwrap();
        assert!(matches!(with_lines, WireRequest::ReadPane { pane_id: 3, lines: Some(100) }));

        let without_lines: WireRequest =
            serde_json::from_str(r#"{"op":"read_pane","pane_id":3}"#).unwrap();
        assert!(matches!(without_lines, WireRequest::ReadPane { pane_id: 3, lines: None }));
    }

    #[test]
    fn read_block_request_parses_its_fields() {
        let request: WireRequest =
            serde_json::from_str(r#"{"op":"read_block","pane_id":3,"block_id":128}"#).unwrap();
        assert!(matches!(request, WireRequest::ReadBlock { pane_id: 3, block_id: 128 }));
    }

    #[test]
    fn send_input_request_parses_its_base64_payload() {
        let request: WireRequest =
            serde_json::from_str(r#"{"op":"send_input","pane_id":3,"bytes":"bHM="}"#).unwrap();
        match request {
            WireRequest::SendInput { pane_id, bytes } => {
                assert_eq!(pane_id, 3);
                assert_eq!(bytes, "bHM=");
            }
            _ => panic!("expected SendInput"),
        }
    }

    #[test]
    fn activity_log_request_parses_with_no_fields() {
        let request: WireRequest = serde_json::from_str(r#"{"op":"activity_log"}"#).unwrap();
        assert!(matches!(request, WireRequest::ActivityLog));
    }

    #[test]
    fn subscribe_request_parses_its_pane_id() {
        let request: WireRequest = serde_json::from_str(r#"{"op":"subscribe","pane_id":5}"#).unwrap();
        assert!(matches!(request, WireRequest::Subscribe { pane_id: 5 }));
    }

    #[test]
    fn unknown_op_fails_to_parse_instead_of_panicking() {
        let result = serde_json::from_str::<WireRequest>(r#"{"op":"delete_everything"}"#);
        assert!(result.is_err());
    }

    #[test]
    fn malformed_json_fails_to_parse_instead_of_panicking() {
        let result = serde_json::from_str::<WireRequest>("{not json");
        assert!(result.is_err());
    }

    #[test]
    fn missing_required_field_fails_to_parse() {
        let result = serde_json::from_str::<WireRequest>(r#"{"op":"read_block","pane_id":3}"#);
        assert!(result.is_err());
    }

    #[test]
    fn is_same_user_accepts_a_matching_uid() {
        assert!(is_same_user(Some(1000), 1000));
    }

    #[test]
    fn is_same_user_rejects_a_mismatched_uid() {
        assert!(!is_same_user(Some(1000), 1001));
    }

    #[test]
    fn is_same_user_rejects_a_missing_credential_lookup() {
        assert!(!is_same_user(None, 1000));
    }

    #[cfg(unix)]
    #[test]
    fn a_real_connection_from_this_same_process_reports_our_own_uid_via_so_peercred() {
        let dir = monkeyshell_platform::dirs::short_temp_dir().join(format!("monkeyshell-control-socket-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let socket_path = dir.join("test.sock");
        let _ = std::fs::remove_file(&socket_path);
        let listener = StdUnixListener::bind(&socket_path).unwrap();

        let accept_path = socket_path.clone();
        let acceptor = thread::spawn(move || {
            let listener = listener;
            let _ = &accept_path;
            listener.accept().map(|(stream, _)| stream)
        });

        let _client = UnixStream::connect(&socket_path).unwrap();
        let server_side = acceptor.join().unwrap().unwrap();

        let our_uid = ipc::current_uid();
        assert_eq!(ipc::peer_uid(&server_side), Some(our_uid));
        assert!(peer_is_same_user(&server_side, our_uid));

        let wrong_uid = our_uid.wrapping_add(1);
        assert!(!peer_is_same_user(&server_side, wrong_uid));

        let _ = std::fs::remove_file(&socket_path);
        let _ = std::fs::remove_dir(&dir);
    }

    #[test]
    fn default_socket_path_is_unique_per_process_id() {
        let path = default_socket_path();
        assert!(path.to_string_lossy().contains(&std::process::id().to_string()));
        assert!(path.ends_with(format!("control-{}.sock", std::process::id())));
    }

    #[test]
    fn bind_and_serve_creates_a_socket_with_owner_only_permissions() {
        let dir = monkeyshell_platform::dirs::short_temp_dir().join(format!("monkeyshell-control-socket-perm-test-{}", std::process::id()));
        let socket_path = dir.join("control.sock");
        let _ = std::fs::remove_dir_all(&dir);

        let server = bind_and_serve(socket_path.clone()).unwrap();
        assert_eq!(monkeyshell_platform::fs_private::mode_of(&socket_path).unwrap() & 0o777, 0o600);

        drop(server);
        assert!(!socket_path.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn bind_and_serve_removes_a_stale_socket_file_left_over_from_a_previous_run() {
        let dir = monkeyshell_platform::dirs::short_temp_dir().join(format!("monkeyshell-control-socket-stale-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let socket_path = dir.join("control.sock");
        std::fs::write(&socket_path, b"not a real socket").unwrap();

        let server = bind_and_serve(socket_path.clone()).unwrap();
        assert!(socket_path.exists());

        drop(server);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn an_unauthenticated_malformed_line_gets_an_error_response_and_the_connection_stays_open() {
        let dir = monkeyshell_platform::dirs::short_temp_dir().join(format!("monkeyshell-control-socket-e2e-test-{}", std::process::id()));
        let socket_path = dir.join("control.sock");
        let _ = std::fs::remove_dir_all(&dir);

        let server = bind_and_serve(socket_path.clone()).unwrap();
        let mut client = UnixStream::connect(&socket_path).unwrap();
        client.write_all(b"not json\n").unwrap();
        client.write_all(br#"{"op":"list_tabs"}"#).unwrap();
        client.write_all(b"\n").unwrap();

        let request = server.requests.recv_timeout(std::time::Duration::from_secs(5)).unwrap();
        let ControlRequest::ListTabs { reply } = request else {
            panic!("expected ListTabs");
        };
        reply.send(json!({"ok": true, "result": {"tabs": []}})).unwrap();

        let mut reader = BufReader::new(client);
        let mut first_line = String::new();
        reader.read_line(&mut first_line).unwrap();
        assert!(first_line.contains("invalid request"));

        let mut second_line = String::new();
        reader.read_line(&mut second_line).unwrap();
        assert!(second_line.contains("\"tabs\":[]"));

        drop(server);
        let _ = std::fs::remove_dir_all(&dir);
    }
    #[cfg(unix)]
    #[test]
    fn an_mcp_call_travels_over_the_socket_and_the_reply_comes_back() {
        let dir = monkeyshell_platform::dirs::short_temp_dir().join(format!("monkeyshell-control-socket-mcp-test-{}", std::process::id()));
        let socket_path = dir.join("control.sock");
        let _ = std::fs::remove_dir_all(&dir);
        let server = bind_and_serve(socket_path.clone()).unwrap();
        let mut client = UnixStream::connect(&socket_path).unwrap();
        client
            .write_all(br#"{"op":"mcp_call","pane":4,"client":"c","tool":"terminal_read","arguments":{"lines":2},"id":11}"#)
            .unwrap();
        client.write_all(b"\n").unwrap();
        let request = server.requests.recv_timeout(std::time::Duration::from_secs(5)).unwrap();
        let ControlRequest::Mcp { op, reply, .. } = request else { panic!("expected Mcp") };
        assert_eq!(op.pane, 4);
        assert_eq!(op.tool, "terminal_read");
        assert_eq!(op.arguments["lines"], 2);
        reply.send(json!({"ok": true, "result": {"text": "hi"}})).unwrap();
        let mut line = String::new();
        BufReader::new(client).read_line(&mut line).unwrap();
        assert!(line.contains("\"text\":\"hi\"") && line.contains("\"id\":11"), "{line}");
        drop(server);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn a_malformed_mcp_call_is_an_invalid_error_and_a_vanished_client_raises_the_cancel_flag() {
        let dir = monkeyshell_platform::dirs::short_temp_dir().join(format!("monkeyshell-control-socket-mcp-cancel-{}", std::process::id()));
        let socket_path = dir.join("control.sock");
        let _ = std::fs::remove_dir_all(&dir);
        let server = bind_and_serve(socket_path.clone()).unwrap();
        let mut client = UnixStream::connect(&socket_path).unwrap();
        client.write_all(b"{\"op\":\"mcp_call\",\"pane\":\"x\"}\n").unwrap();
        let mut reader = BufReader::new(client.try_clone().unwrap());
        let mut line = String::new();
        reader.read_line(&mut line).unwrap();
        assert!(line.contains("\"code\":\"invalid\""), "{line}");

        client.write_all(b"{\"op\":\"mcp_call\",\"pane\":1,\"tool\":\"terminal_ask_user\",\"arguments\":{\"question\":\"q\"}}\n").unwrap();
        let request = server.requests.recv_timeout(std::time::Duration::from_secs(5)).unwrap();
        let ControlRequest::Mcp { cancel, .. } = request else { panic!("expected Mcp") };
        assert!(!cancel.load(Ordering::SeqCst));
        drop(reader);
        drop(client);
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while !cancel.load(Ordering::SeqCst) && std::time::Instant::now() < deadline {
            thread::sleep(std::time::Duration::from_millis(20));
        }
        assert!(cancel.load(Ordering::SeqCst));
        drop(server);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
