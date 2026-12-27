pub mod client;
pub mod policy;
pub mod protocol;
pub mod sanitize;
pub mod tools;

use serde::Deserialize;
use serde_json::Value;

#[derive(Debug, Clone, Deserialize)]
pub struct McpOp {
    pub pane: u64,
    #[serde(default)]
    pub client: String,
    pub tool: String,
    #[serde(default)]
    pub arguments: Value,
}
