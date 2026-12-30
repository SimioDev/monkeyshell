use std::io::{BufRead, BufReader, Read, Write};
use std::path::PathBuf;
use std::sync::mpsc::{self, Sender};
use std::time::Duration;

use serde_json::{Value, json};

use crate::cli::LaunchRequest;

pub(crate) const PROTOCOL_VERSION: u64 = 1;
pub(crate) const MAX_LINE_BYTES: u64 = 64 * 1024;
pub(crate) const SERVER_IO_TIMEOUT: Duration = Duration::from_secs(2);
pub(crate) const APP_REPLY_WAIT: Duration = Duration::from_secs(15);
pub(crate) const MAX_CONNECTIONS: usize = 16;

pub const CODE_REJECTED: i64 = 4;
pub const CODE_NEW_INSTANCE: i64 = 5;

#[derive(Debug, Clone, Copy)]
pub struct Timeouts {
    pub reply: Duration,
    pub settle: Duration,
    pub poll: Duration,
}

impl Default for Timeouts {
    fn default() -> Timeouts {
        Timeouts { reply: Duration::from_secs(10), settle: Duration::from_secs(3), poll: Duration::from_millis(25) }
    }
}

pub struct OpenRequest {
    pub request: LaunchRequest,
    pub reply: Sender<Value>,
}

#[derive(Debug)]
pub enum ClaimError {
    Busy,
    Unavailable,
}

#[derive(Debug)]
pub enum Forward {
    Done(Value),
    NoPrimary,
    Silent,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reason {
    Busy,
    Silent,
    Unavailable,
}

pub fn default_dir() -> PathBuf {
    monkeyshell_platform::dirs::runtime_base_dir().join("monkeyshell")
}

pub fn success_reply(result: Value) -> Value {
    json!({"v": PROTOCOL_VERSION, "ok": true, "result": result})
}

pub fn error_reply(error: &str, code: i64) -> Value {
    json!({"v": PROTOCOL_VERSION, "ok": false, "error": error, "code": code})
}

pub(crate) fn exchange(request: &LaunchRequest, mut writer: impl Write, reader: impl Read) -> Forward {
    let wire = json!({"v": PROTOCOL_VERSION, "op": "open", "request": request});
    let Ok(mut text) = serde_json::to_string(&wire) else {
        return Forward::Silent;
    };
    text.push('\n');
    if writer.write_all(text.as_bytes()).and_then(|()| writer.flush()).is_err() {
        return Forward::Silent;
    }
    let mut line = String::new();
    let mut reader = BufReader::new(reader.take(MAX_LINE_BYTES));
    match reader.read_line(&mut line) {
        Ok(n) if n > 0 => match serde_json::from_str::<Value>(&line) {
            Ok(value) if value.get("ok").is_some() => Forward::Done(value),
            _ => Forward::Silent,
        },
        _ => Forward::Silent,
    }
}

pub(crate) fn parse_open(line: &str) -> Result<LaunchRequest, String> {
    let value: Value = serde_json::from_str(line).map_err(|_| "malformed request".to_string())?;
    if value.get("v").and_then(Value::as_u64) != Some(PROTOCOL_VERSION) {
        return Err("unsupported protocol version".to_string());
    }
    if value.get("op").and_then(Value::as_str) != Some("open") {
        return Err("unknown operation".to_string());
    }
    let request = value.get("request").cloned().ok_or_else(|| "missing request".to_string())?;
    serde_json::from_value(request).map_err(|_| "malformed request".to_string())
}

fn write_reply(writer: &mut impl Write, reply: &Value) {
    if let Ok(mut text) = serde_json::to_string(reply) {
        text.push('\n');
        let _ = writer.write_all(text.as_bytes());
        let _ = writer.flush();
    }
}

pub(crate) fn serve(reader: impl Read, mut writer: impl Write, requests: &Sender<OpenRequest>) {
    let mut line = String::new();
    let read = {
        let mut reader = BufReader::new(reader.take(MAX_LINE_BYTES));
        reader.read_line(&mut line)
    };
    if read.is_err() || !line.ends_with('\n') {
        write_reply(&mut writer, &error_reply("invalid or oversized request", CODE_REJECTED));
        return;
    }
    let request = match parse_open(&line) {
        Ok(request) => request,
        Err(message) => {
            write_reply(&mut writer, &error_reply(&message, CODE_REJECTED));
            return;
        }
    };
    let (reply_tx, reply_rx) = mpsc::channel();
    if requests.send(OpenRequest { request, reply: reply_tx }).is_err() {
        return;
    }
    crate::wake::wake();
    let reply = reply_rx
        .recv_timeout(APP_REPLY_WAIT)
        .unwrap_or_else(|_| error_reply("the instance did not answer", CODE_REJECTED));
    write_reply(&mut writer, &reply);
}
