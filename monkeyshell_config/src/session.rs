use serde::{Deserialize, Serialize};

use crate::terminal::lenient;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RestoreMode {
    #[default]
    Off,
    Ask,
    On,
}

impl RestoreMode {
    pub const ALL: [RestoreMode; 3] = [RestoreMode::Off, RestoreMode::Ask, RestoreMode::On];

    pub fn as_str(self) -> &'static str {
        match self {
            RestoreMode::Off => "off",
            RestoreMode::Ask => "ask",
            RestoreMode::On => "on",
        }
    }

    pub fn parse(text: &str) -> RestoreMode {
        match text.trim().to_ascii_lowercase().as_str() {
            "ask" => RestoreMode::Ask,
            "on" => RestoreMode::On,
            _ => RestoreMode::Off,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SessionSettings {
    pub restore: RestoreMode,
}

#[derive(Deserialize, Serialize, Default)]
pub(crate) struct RawSession {
    #[serde(default, deserialize_with = "lenient", skip_serializing_if = "Option::is_none")]
    restore: Option<String>,
}

impl SessionSettings {
    pub(crate) fn resolve(raw: Option<RawSession>) -> SessionSettings {
        let restore = raw.and_then(|raw| raw.restore).map(|text| RestoreMode::parse(&text));
        SessionSettings { restore: restore.unwrap_or_default() }
    }

    pub(crate) fn raw_form(&self) -> Option<RawSession> {
        (*self != SessionSettings::default()).then(|| RawSession { restore: Some(self.restore.as_str().to_string()) })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Config;

    fn load(body: &str) -> Config {
        let path = std::env::temp_dir().join(format!("ms_session_{}_{}.toml", std::process::id(), { static SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0); SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed) }));
        std::fs::write(&path, body).unwrap();
        let config = Config::load_or_default(&path);
        std::fs::remove_file(&path).ok();
        config
    }

    #[test]
    fn restore_is_off_by_default() {
        assert_eq!(load("font_size = 14\n").session.restore, RestoreMode::Off);
        assert_eq!(Config::default().session, SessionSettings::default());
    }

    #[test]
    fn the_three_modes_are_read_and_anything_else_degrades_to_off() {
        assert_eq!(load("[session]\nrestore = \"on\"\n").session.restore, RestoreMode::On);
        assert_eq!(load("[session]\nrestore = \"ASK\"\n").session.restore, RestoreMode::Ask);
        assert_eq!(load("[session]\nrestore = \"off\"\n").session.restore, RestoreMode::Off);
        assert_eq!(load("[session]\nrestore = \"always\"\n").session.restore, RestoreMode::Off);
        assert_eq!(load("[session]\nrestore = 3\n").session.restore, RestoreMode::Off);
        assert_eq!(load("session = 5\n").session.restore, RestoreMode::Off);
    }

    #[test]
    fn the_mode_survives_a_save_and_reload() {
        let path = std::env::temp_dir().join(format!("ms_session_save_{}.toml", std::process::id()));
        let mut config = Config::default();
        config.session.restore = RestoreMode::Ask;
        config.save(&path).unwrap();
        assert_eq!(Config::load_or_default(&path).session.restore, RestoreMode::Ask);
        config.session.restore = RestoreMode::Off;
        config.save(&path).unwrap();
        assert!(!std::fs::read_to_string(&path).unwrap().contains("[session]"));
        std::fs::remove_file(&path).ok();
    }
}
