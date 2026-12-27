use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::sync::mpsc::Sender;

use serde_json::Value;

use crate::ui_control::UiOp;

#[cfg_attr(not(unix), allow(dead_code))]
pub enum ControlRequest {
    ListTabs { reply: Sender<Value> },
    ListPanes { tab_id: usize, reply: Sender<Value> },
    ReadPane { pane_id: u64, lines: Option<usize>, reply: Sender<Value> },
    ReadBlock { pane_id: u64, block_id: i64, reply: Sender<Value> },
    SendInput { pane_id: u64, bytes: Vec<u8>, reply: Sender<Value> },
    Subscribe { pane_id: u64, ack: Sender<Value>, events: Sender<Value> },
    ActivityLog { reply: Sender<Value> },
    Ui { op: UiOp, reply: Sender<Value> },
    Mcp { op: crate::mcp::McpOp, cancel: Arc<AtomicBool>, reply: Sender<Value> },
}
