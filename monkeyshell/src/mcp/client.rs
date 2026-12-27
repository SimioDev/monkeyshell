use std::io::{self, BufRead, Write};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use serde_json::{Value, json};

use monkeyshell_ui::{tr, tr_args};

use super::protocol::{self, Action, MAX_LINE_BYTES, Session};
use super::sanitize::{sanitize, tail_chars};
use super::tools::ToolCall;

const MAX_REPLY_BYTES: usize = 8 << 20;
const POLL: Duration = Duration::from_millis(100);

#[derive(Debug)]
pub enum TransportError {
    NoInstance,
    Io(String),
    Cancelled,
    Oversize,
}

type InFlight = Arc<Mutex<Vec<(String, Arc<AtomicBool>)>>>;

pub trait Backend: Send + Sync {
    fn disabled(&self) -> bool;
    fn pane_id(&self) -> Option<u64>;
    fn request(&self, request: &Value, cancel: &AtomicBool) -> Result<Value, TransportError>;
}

#[derive(Debug, PartialEq)]
pub enum Line {
    Text(String),
    TooLong,
    Eof,
}

pub fn read_line_bounded<R: BufRead>(reader: &mut R, max: usize) -> io::Result<Line> {
    let mut buf: Vec<u8> = Vec::new();
    let mut too_long = false;
    let mut saw_any = false;
    loop {
        let chunk = match reader.fill_buf() {
            Ok(chunk) => chunk,
            Err(err) if err.kind() == io::ErrorKind::Interrupted => continue,
            Err(err) => return Err(err),
        };
        if chunk.is_empty() {
            if !saw_any {
                return Ok(Line::Eof);
            }
            break;
        }
        saw_any = true;
        let (take, found) = match chunk.iter().position(|byte| *byte == b'\n') {
            Some(index) => (index, true),
            None => (chunk.len(), false),
        };
        if !too_long {
            if buf.len() + take > max {
                too_long = true;
                buf.clear();
            } else {
                buf.extend_from_slice(&chunk[..take]);
            }
        }
        let consume = if found { take + 1 } else { take };
        reader.consume(consume);
        if found {
            break;
        }
    }
    if too_long {
        return Ok(Line::TooLong);
    }
    Ok(Line::Text(String::from_utf8_lossy(&buf).into_owned()))
}

fn sanitize_value(value: &mut Value) {
    match value {
        Value::String(text) => *text = sanitize(text),
        Value::Array(items) => items.iter_mut().for_each(sanitize_value),
        Value::Object(map) => map.values_mut().for_each(sanitize_value),
        _ => {}
    }
}

fn error_text(key: &'static str) -> String {
    tr(key).to_string()
}

pub fn render(call: &ToolCall, result: &Value) -> String {
    match call {
        ToolCall::Read { .. } => {
            let text = result.get("text").and_then(Value::as_str).unwrap_or_default();
            let truncated = result.get("truncated").and_then(Value::as_bool).unwrap_or(false);
            let mut out = String::new();
            if truncated {
                out.push_str(&tr_args("mcp.read.truncated", &[("chars", &text.chars().count().to_string())]));
                out.push('\n');
            }
            out.push_str(text);
            out
        }
        ToolCall::Notify { .. } => tr("mcp.notify.shown").to_string(),
        _ => serde_json::to_string(result).unwrap_or_default(),
    }
}

pub fn execute(backend: &dyn Backend, client: &str, call: &ToolCall, cancel: &AtomicBool) -> Option<(String, bool)> {
    if backend.disabled() {
        return Some((error_text("mcp.err.disabled"), true));
    }
    let Some(pane) = backend.pane_id() else {
        return Some((error_text("mcp.err.not_in_pane"), true));
    };
    let (tool, arguments) = call.wire();
    let request = json!({"op": "mcp_call", "pane": pane, "client": client, "tool": tool, "arguments": arguments});
    let reply = match backend.request(&request, cancel) {
        Ok(reply) => reply,
        Err(TransportError::Cancelled) => return None,
        Err(TransportError::NoInstance) => return Some((error_text("mcp.err.no_instance"), true)),
        Err(TransportError::Oversize) => return Some((error_text("mcp.err.unexpected"), true)),
        Err(TransportError::Io(error)) => {
            return Some((tr_args("mcp.err.connection", &[("error", &sanitize(&error))]), true));
        }
    };
    let mut reply = reply;
    sanitize_value(&mut reply);
    if reply.get("ok").and_then(Value::as_bool) == Some(true) {
        let result = reply.get("result").cloned().unwrap_or(Value::Null);
        return Some((render(call, &result), false));
    }
    let message = reply
        .get("error")
        .and_then(Value::as_str)
        .map(str::to_string)
        .filter(|text| !text.is_empty())
        .unwrap_or_else(|| error_text("mcp.err.unexpected"));
    let (limited, _) = tail_chars(&message, 600);
    Some((limited, true))
}

fn write_message<W: Write>(writer: &Mutex<W>, value: &Value) {
    let Ok(mut line) = serde_json::to_vec(value) else { return };
    line.push(b'\n');
    if let Ok(mut guard) = writer.lock() {
        let _ = guard.write_all(&line);
        let _ = guard.flush();
    }
}

pub fn serve<R, W>(mut reader: R, writer: W, backend: Arc<dyn Backend>) -> i32
where
    R: BufRead + Send + 'static,
    W: Write + Send + 'static,
{
    let writer = Arc::new(Mutex::new(writer));
    let (lines_tx, lines_rx) = mpsc::channel::<Line>();
    thread::spawn(move || {
        loop {
            match read_line_bounded(&mut reader, MAX_LINE_BYTES) {
                Ok(Line::Eof) | Err(_) => {
                    let _ = lines_tx.send(Line::Eof);
                    return;
                }
                Ok(line) => {
                    if lines_tx.send(line).is_err() {
                        return;
                    }
                }
            }
        }
    });
    let inflight: InFlight = Arc::new(Mutex::new(Vec::new()));
    let mut session = Session::default();
    let mut workers: Vec<thread::JoinHandle<()>> = Vec::new();
    while let Ok(line) = lines_rx.recv() {
        let text = match line {
            Line::Eof => break,
            Line::TooLong => {
                write_message(&writer, &protocol::error_response(Value::Null, protocol::ERR_INVALID_REQUEST, "Message too large"));
                continue;
            }
            Line::Text(text) => text,
        };
        if text.trim().is_empty() {
            continue;
        }
        match session.handle_line(&text) {
            Action::Ignore => {}
            Action::Respond(value) => write_message(&writer, &value),
            Action::Cancel { id } => {
                let key = id.to_string();
                if let Ok(list) = inflight.lock() {
                    for (name, flag) in list.iter() {
                        if *name == key {
                            flag.store(true, Ordering::SeqCst);
                        }
                    }
                }
            }
            Action::Call { id, modern, client, call } => {
                let cancel = Arc::new(AtomicBool::new(false));
                let key = id.to_string();
                if let Ok(mut list) = inflight.lock() {
                    list.push((key.clone(), cancel.clone()));
                }
                let backend = backend.clone();
                let writer = writer.clone();
                let inflight = inflight.clone();
                workers.retain(|handle| !handle.is_finished());
                workers.push(thread::spawn(move || {
                    let outcome = execute(backend.as_ref(), &client, &call, &cancel);
                    if let Ok(mut list) = inflight.lock() {
                        list.retain(|(name, _)| *name != key);
                    }
                    if let Some((text, is_error)) = outcome
                        && !cancel.load(Ordering::SeqCst)
                    {
                        write_message(&writer, &protocol::tool_result(id, modern, &text, is_error));
                    }
                }));
            }
        }
    }
    if let Ok(list) = inflight.lock() {
        for (_, flag) in list.iter() {
            flag.store(true, Ordering::SeqCst);
        }
    }
    for handle in workers {
        let _ = handle.join();
    }
    0
}

#[cfg(unix)]
pub struct SocketBackend {
    socket: Option<std::path::PathBuf>,
    pane: Option<u64>,
    config_path: std::path::PathBuf,
}

#[cfg(unix)]
impl SocketBackend {
    pub fn from_env(config_path: std::path::PathBuf) -> SocketBackend {
        let socket = std::env::var_os(crate::session::ENV_CONTROL_SOCKET).filter(|value| !value.is_empty()).map(std::path::PathBuf::from);
        let pane = std::env::var(crate::session::ENV_PANE_ID).ok().and_then(|value| value.trim().parse::<u64>().ok()).filter(|id| *id > 0);
        SocketBackend { socket, pane, config_path }
    }
}

#[cfg(unix)]
impl Backend for SocketBackend {
    fn disabled(&self) -> bool {
        !monkeyshell_config::Config::load_with_issue(&self.config_path).0.mcp.enabled
    }

    fn pane_id(&self) -> Option<u64> {
        self.pane
    }

    fn request(&self, request: &Value, cancel: &AtomicBool) -> Result<Value, TransportError> {
        use std::io::Read;
        use std::os::unix::net::UnixStream;
        let Some(path) = self.socket.as_ref() else { return Err(TransportError::NoInstance) };
        let mut stream = UnixStream::connect(path).map_err(|err| match err.kind() {
            io::ErrorKind::NotFound | io::ErrorKind::ConnectionRefused => TransportError::NoInstance,
            _ => TransportError::Io(err.to_string()),
        })?;
        let mut line = serde_json::to_vec(request).map_err(|err| TransportError::Io(err.to_string()))?;
        line.push(b'\n');
        stream.write_all(&line).map_err(|err| TransportError::Io(err.to_string()))?;
        stream.set_read_timeout(Some(POLL)).map_err(|err| TransportError::Io(err.to_string()))?;
        let mut buf: Vec<u8> = Vec::new();
        let mut chunk = [0u8; 8192];
        loop {
            if cancel.load(Ordering::SeqCst) {
                let _ = stream.shutdown(std::net::Shutdown::Both);
                return Err(TransportError::Cancelled);
            }
            match stream.read(&mut chunk) {
                Ok(0) => return Err(TransportError::Io("connection closed".to_string())),
                Ok(n) => {
                    buf.extend_from_slice(&chunk[..n]);
                    if buf.len() > MAX_REPLY_BYTES {
                        return Err(TransportError::Oversize);
                    }
                    if let Some(end) = buf.iter().position(|byte| *byte == b'\n') {
                        return serde_json::from_slice(&buf[..end]).map_err(|err| TransportError::Io(err.to_string()));
                    }
                }
                Err(err) if matches!(err.kind(), io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut | io::ErrorKind::Interrupted) => {}
                Err(err) => return Err(TransportError::Io(err.to_string())),
            }
        }
    }
}

#[cfg(unix)]
pub fn run(config_path: std::path::PathBuf) -> i32 {
    let backend: Arc<dyn Backend> = Arc::new(SocketBackend::from_env(config_path));
    serve(io::BufReader::new(io::stdin()), io::stdout(), backend)
}

#[cfg(not(unix))]
pub fn run(_config_path: std::path::PathBuf) -> i32 {
    eprintln!("{}", monkeyshell_ui::tr("mcp.err.unsupported_platform"));
    1
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;
    use std::sync::atomic::AtomicUsize;

    type ReplyFn = Box<dyn FnMut(&Value, &AtomicBool) -> Result<Value, TransportError> + Send>;

    struct Mock {
        disabled: bool,
        pane: Option<u64>,
        reply: Mutex<ReplyFn>,
        calls: AtomicUsize,
    }

    impl Mock {
        fn new(reply: impl FnMut(&Value, &AtomicBool) -> Result<Value, TransportError> + Send + 'static) -> Arc<Mock> {
            Arc::new(Mock { disabled: false, pane: Some(7), reply: Mutex::new(Box::new(reply)), calls: AtomicUsize::new(0) })
        }
    }

    impl Backend for Mock {
        fn disabled(&self) -> bool {
            self.disabled
        }
        fn pane_id(&self) -> Option<u64> {
            self.pane
        }
        fn request(&self, request: &Value, cancel: &AtomicBool) -> Result<Value, TransportError> {
            self.calls.fetch_add(1, Ordering::SeqCst);
            (self.reply.lock().unwrap())(request, cancel)
        }
    }

    #[derive(Clone, Default)]
    struct Sink(Arc<Mutex<Vec<u8>>>);

    impl Write for Sink {
        fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(buf);
            Ok(buf.len())
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    struct Gated {
        data: Cursor<Vec<u8>>,
        sink: Sink,
        expected: usize,
    }

    impl io::Read for Gated {
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            let n = self.data.read(buf)?;
            if n > 0 {
                return Ok(n);
            }
            let deadline = std::time::Instant::now() + Duration::from_secs(5);
            while std::time::Instant::now() < deadline {
                let lines = self.sink.0.lock().unwrap().iter().filter(|byte| **byte == b'\n').count();
                if lines >= self.expected {
                    break;
                }
                thread::sleep(Duration::from_millis(5));
            }
            Ok(0)
        }
    }

    fn drive(input: &str, backend: Arc<dyn Backend>) -> Vec<Value> {
        let expected = input.lines().filter(|line| line.contains("\"id\"") && !line.contains("notifications/")).count()
            + usize::from(input.lines().any(|line| !line.trim_start().starts_with('{') && !line.trim().is_empty()));
        drive_expecting(input, backend, expected)
    }

    fn drive_expecting(input: &str, backend: Arc<dyn Backend>, expected: usize) -> Vec<Value> {
        let sink = Sink::default();
        let reader = io::BufReader::new(Gated { data: Cursor::new(input.as_bytes().to_vec()), sink: sink.clone(), expected });
        let code = serve(reader, sink.clone(), backend);
        assert_eq!(code, 0);
        let bytes = sink.0.lock().unwrap().clone();
        String::from_utf8(bytes).unwrap().lines().map(|line| serde_json::from_str(line).unwrap()).collect()
    }

    #[test]
    fn bounded_lines_split_on_newlines_and_report_eof() {
        let mut reader = Cursor::new(b"one\ntwo\n\nlast".to_vec());
        assert_eq!(read_line_bounded(&mut reader, 100).unwrap(), Line::Text("one".into()));
        assert_eq!(read_line_bounded(&mut reader, 100).unwrap(), Line::Text("two".into()));
        assert_eq!(read_line_bounded(&mut reader, 100).unwrap(), Line::Text(String::new()));
        assert_eq!(read_line_bounded(&mut reader, 100).unwrap(), Line::Text("last".into()));
        assert_eq!(read_line_bounded(&mut reader, 100).unwrap(), Line::Eof);
    }

    #[test]
    fn a_giant_line_is_reported_once_and_the_next_line_still_parses() {
        let mut data = vec![b'x'; 5000];
        data.extend_from_slice(b"\nok\n");
        let mut reader = io::BufReader::with_capacity(16, Cursor::new(data));
        assert_eq!(read_line_bounded(&mut reader, 100).unwrap(), Line::TooLong);
        assert_eq!(read_line_bounded(&mut reader, 100).unwrap(), Line::Text("ok".into()));
        assert_eq!(read_line_bounded(&mut reader, 100).unwrap(), Line::Eof);
    }

    #[test]
    fn the_protocol_loop_answers_initialize_list_ping_and_unknown_methods_in_order() {
        let backend = Mock::new(|_, _| Err(TransportError::NoInstance));
        let input = concat!(
            r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-11-25"}}"#, "\n",
            r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#, "\n",
            r#"{"jsonrpc":"2.0","id":2,"method":"tools/list"}"#, "\n",
            r#"{"jsonrpc":"2.0","id":3,"method":"ping"}"#, "\n",
            "not json\n",
            r#"{"jsonrpc":"2.0","id":4,"method":"wat"}"#, "\n",
        );
        let replies = drive(input, backend);
        assert_eq!(replies.len(), 5);
        assert_eq!(replies[0]["result"]["protocolVersion"], "2025-11-25");
        assert_eq!(replies[1]["result"]["tools"].as_array().unwrap().len(), 5);
        assert_eq!(replies[2]["result"], json!({}));
        assert_eq!(replies[3]["error"]["code"], protocol::ERR_PARSE);
        assert_eq!(replies[4]["error"]["code"], protocol::ERR_METHOD_NOT_FOUND);
    }

    #[test]
    fn a_giant_line_gets_an_error_and_the_server_keeps_going() {
        let backend = Mock::new(|_, _| Err(TransportError::NoInstance));
        let mut input = "x".repeat(MAX_LINE_BYTES + 10);
        input.push('\n');
        input.push_str(r#"{"jsonrpc":"2.0","id":1,"method":"ping"}"#);
        input.push('\n');
        let replies = drive(&input, backend);
        assert_eq!(replies.len(), 2);
        assert_eq!(replies[0]["error"]["code"], protocol::ERR_INVALID_REQUEST);
        assert_eq!(replies[1]["result"], json!({}));
    }

    #[test]
    fn a_tool_call_travels_to_the_backend_with_the_pane_and_comes_back_as_text() {
        let backend = Mock::new(|request, _| {
            assert_eq!(request["op"], "mcp_call");
            assert_eq!(request["pane"], 7);
            assert_eq!(request["tool"], "terminal_read");
            assert_eq!(request["arguments"]["lines"], 3);
            Ok(json!({"ok": true, "result": {"pane_id": 7, "text": "line1\n\u{1b}[31mline2", "truncated": false}}))
        });
        let input = r#"{"jsonrpc":"2.0","id":5,"method":"tools/call","params":{"name":"terminal_read","arguments":{"lines":3}}}"#;
        let replies = drive(&format!("{input}\n"), backend);
        assert_eq!(replies.len(), 1);
        assert_eq!(replies[0]["id"], 5);
        assert_eq!(replies[0]["result"]["isError"], false);
        assert_eq!(replies[0]["result"]["content"][0]["text"], "line1\nline2");
    }

    #[test]
    fn app_errors_become_tool_errors_with_sanitized_text() {
        let backend = Mock::new(|_, _| Ok(json!({"ok": false, "code": "denied", "error": "The user denied this request.\u{1b}[2J"})));
        let input = r#"{"jsonrpc":"2.0","id":5,"method":"tools/call","params":{"name":"terminal_run","arguments":{"command":"ls"}}}"#;
        let replies = drive(&format!("{input}\n"), backend);
        assert_eq!(replies[0]["result"]["isError"], true);
        assert_eq!(replies[0]["result"]["content"][0]["text"], "The user denied this request.");
    }

    #[test]
    fn no_instance_and_missing_pane_and_disabled_have_their_own_clear_errors() {
        let call = ToolCall::ListPanes { all: false };
        let cancel = AtomicBool::new(false);
        let none = Mock::new(|_, _| Err(TransportError::NoInstance));
        let (text, is_error) = execute(none.as_ref(), "c", &call, &cancel).unwrap();
        assert!(is_error);
        assert_eq!(text, tr("mcp.err.no_instance"));

        let no_pane = Arc::new(Mock { disabled: false, pane: None, reply: Mutex::new(Box::new(|_, _| unreachable!())), calls: AtomicUsize::new(0) });
        let (text, is_error) = execute(no_pane.as_ref(), "c", &call, &cancel).unwrap();
        assert!(is_error);
        assert_eq!(text, tr("mcp.err.not_in_pane"));
        assert_eq!(no_pane.calls.load(Ordering::SeqCst), 0);

        let disabled = Arc::new(Mock { disabled: true, pane: Some(1), reply: Mutex::new(Box::new(|_, _| unreachable!())), calls: AtomicUsize::new(0) });
        let (text, is_error) = execute(disabled.as_ref(), "c", &call, &cancel).unwrap();
        assert!(is_error);
        assert!(text.contains("disabled by the user"), "{text}");
        assert_eq!(disabled.calls.load(Ordering::SeqCst), 0);
    }

    #[test]
    fn a_cancelled_call_sends_no_response() {
        let backend = Mock::new(|_, cancel| {
            while !cancel.load(Ordering::SeqCst) {
                thread::sleep(Duration::from_millis(5));
            }
            Err(TransportError::Cancelled)
        });
        let input = concat!(
            r#"{"jsonrpc":"2.0","id":9,"method":"tools/call","params":{"name":"terminal_list_panes"}}"#, "\n",
            r#"{"jsonrpc":"2.0","method":"notifications/cancelled","params":{"requestId":9}}"#, "\n",
        );
        let replies = drive_expecting(input, backend, 0);
        assert!(replies.is_empty(), "{replies:?}");
    }

    #[test]
    fn closing_stdin_cancels_a_pending_call_and_exits() {
        let backend = Mock::new(|_, cancel| {
            while !cancel.load(Ordering::SeqCst) {
                thread::sleep(Duration::from_millis(5));
            }
            Err(TransportError::Cancelled)
        });
        let input = r#"{"jsonrpc":"2.0","id":9,"method":"tools/call","params":{"name":"terminal_ask_user","arguments":{"question":"q"}}}"#;
        let replies = drive_expecting(&format!("{input}\n"), backend, 0);
        assert!(replies.is_empty());
    }

    #[test]
    fn read_results_flag_truncation_in_the_text() {
        let call = ToolCall::Read { pane_id: None, lines: 1, last_block: false, max_chars: 5 };
        let text = render(&call, &json!({"text": "abcde", "truncated": true}));
        assert!(text.ends_with("\nabcde"));
        assert!(text.starts_with('['));
    }
}
