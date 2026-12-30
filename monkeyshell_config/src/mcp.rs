use serde::{Deserialize, Serialize};

use crate::terminal::lenient;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct McpSettings {
    pub enabled: bool,
    pub allow_remember: bool,
}

impl Default for McpSettings {
    fn default() -> Self {
        McpSettings { enabled: true, allow_remember: true }
    }
}

#[derive(Deserialize, Serialize, Default)]
pub(crate) struct RawMcp {
    #[serde(default, deserialize_with = "lenient", skip_serializing_if = "Option::is_none")]
    enabled: Option<bool>,
    #[serde(default, deserialize_with = "lenient", skip_serializing_if = "Option::is_none")]
    allow_remember: Option<bool>,
}

impl McpSettings {
    pub(crate) fn resolve(raw: Option<RawMcp>) -> McpSettings {
        let defaults = McpSettings::default();
        let Some(raw) = raw else { return defaults };
        McpSettings {
            enabled: raw.enabled.unwrap_or(defaults.enabled),
            allow_remember: raw.allow_remember.unwrap_or(defaults.allow_remember),
        }
    }

    pub(crate) fn raw_form(&self) -> Option<RawMcp> {
        if *self == McpSettings::default() {
            return None;
        }
        let defaults = McpSettings::default();
        Some(RawMcp {
            enabled: (self.enabled != defaults.enabled).then_some(self.enabled),
            allow_remember: (self.allow_remember != defaults.allow_remember).then_some(self.allow_remember),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Config;

    fn load(body: &str) -> Config {
        let path = std::env::temp_dir().join(format!("ms_mcp_{}_{}.toml", std::process::id(), { static SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0); SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed) }));
        std::fs::write(&path, body).unwrap();
        let config = Config::load_or_default(&path);
        std::fs::remove_file(&path).ok();
        config
    }

    #[test]
    fn a_file_without_an_mcp_table_enables_the_server_and_remembering() {
        let config = load("font_size = 14\n");
        assert_eq!(config.mcp, McpSettings::default());
        assert!(config.mcp.enabled && config.mcp.allow_remember);
    }

    #[test]
    fn the_mcp_table_is_read() {
        let config = load("[mcp]\nenabled = false\nallow_remember = false\n");
        assert!(!config.mcp.enabled);
        assert!(!config.mcp.allow_remember);
    }

    #[test]
    fn each_key_falls_back_on_its_own() {
        let config = load("[mcp]\nenabled = false\n");
        assert!(!config.mcp.enabled && config.mcp.allow_remember);
        let config = load("[mcp]\nenabled = \"nope\"\nallow_remember = 3\n");
        assert_eq!(config.mcp, McpSettings::default());
    }

    #[test]
    fn a_non_table_value_is_ignored_without_panicking() {
        assert_eq!(load("mcp = 5\n").mcp, McpSettings::default());
        assert_eq!(load("mcp = [1, 2]\n").mcp, McpSettings::default());
    }

    #[test]
    fn defaults_are_not_written_back() {
        assert!(McpSettings::default().raw_form().is_none());
        let changed = McpSettings { enabled: false, ..McpSettings::default() };
        let raw = changed.raw_form().unwrap();
        assert_eq!(raw.enabled, Some(false));
        assert_eq!(raw.allow_remember, None);
    }
}
