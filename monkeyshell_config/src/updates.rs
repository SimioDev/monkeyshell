use serde::{Deserialize, Serialize};

use crate::terminal::lenient;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UpdatesSettings {
    pub check: bool,
}

impl Default for UpdatesSettings {
    fn default() -> Self {
        UpdatesSettings { check: true }
    }
}

#[derive(Deserialize, Serialize, Default)]
pub(crate) struct RawUpdates {
    #[serde(default, deserialize_with = "lenient", skip_serializing_if = "Option::is_none")]
    check: Option<bool>,
}

impl UpdatesSettings {
    pub(crate) fn resolve(raw: Option<RawUpdates>) -> UpdatesSettings {
        let defaults = UpdatesSettings::default();
        UpdatesSettings { check: raw.and_then(|raw| raw.check).unwrap_or(defaults.check) }
    }

    pub(crate) fn raw_form(&self) -> Option<RawUpdates> {
        (*self != UpdatesSettings::default()).then_some(RawUpdates { check: Some(self.check) })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Config;

    fn load(body: &str) -> Config {
        let path = std::env::temp_dir().join(format!("ms_updates_{}_{}.toml", std::process::id(), crate::test_unique()));
        std::fs::write(&path, body).unwrap();
        let config = Config::load_or_default(&path);
        std::fs::remove_file(&path).ok();
        config
    }

    #[test]
    fn checking_for_updates_is_on_by_default() {
        assert!(load("font_size = 14\n").updates.check);
    }

    #[test]
    fn the_updates_table_turns_the_check_off() {
        assert!(!load("[updates]\ncheck = false\n").updates.check);
    }

    #[test]
    fn a_wrong_value_or_shape_falls_back_without_panicking() {
        assert!(load("[updates]\ncheck = \"no\"\n").updates.check);
        assert!(load("updates = 5\n").updates.check);
        assert!(load("updates = [1]\n").updates.check);
    }

    #[test]
    fn only_a_changed_value_is_written_back() {
        assert!(UpdatesSettings::default().raw_form().is_none());
        let off = UpdatesSettings { check: false };
        assert_eq!(off.raw_form().unwrap().check, Some(false));
    }
}
