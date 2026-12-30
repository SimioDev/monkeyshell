use serde::{Deserialize, Serialize};

use crate::terminal::lenient;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct FontSettings {
    pub ligatures: bool,
}

#[derive(Deserialize, Serialize, Default)]
pub(crate) struct RawFont {
    #[serde(default, deserialize_with = "lenient", skip_serializing_if = "Option::is_none")]
    ligatures: Option<bool>,
}

impl FontSettings {
    pub(crate) fn resolve(raw: Option<RawFont>) -> FontSettings {
        let defaults = FontSettings::default();
        let Some(raw) = raw else { return defaults };
        FontSettings { ligatures: raw.ligatures.unwrap_or(defaults.ligatures) }
    }

    pub(crate) fn raw_form(&self) -> Option<RawFont> {
        (*self != FontSettings::default()).then(|| RawFont { ligatures: self.ligatures.then_some(true) })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Config;

    fn load(body: &str) -> Config {
        let path = std::env::temp_dir().join(format!("ms_font_{}_{}.toml", std::process::id(), { static SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0); SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed) }));
        std::fs::write(&path, body).unwrap();
        let config = Config::load_or_default(&path);
        std::fs::remove_file(&path).ok();
        config
    }

    #[test]
    fn ligatures_are_off_by_default() {
        assert!(!FontSettings::default().ligatures);
        assert!(!load("font_size = 14\n").font.ligatures);
        assert!(!Config::default().font.ligatures);
    }

    #[test]
    fn the_font_table_is_read() {
        assert!(load("[font]\nligatures = true\n").font.ligatures);
        assert!(!load("[font]\nligatures = false\n").font.ligatures);
    }

    #[test]
    fn malformed_font_values_fall_back_without_losing_the_rest_of_the_file() {
        let config = load("font_size = 17\n[font]\nligatures = \"yes\"\n");
        assert_eq!(config.font_size, 17.0);
        assert_eq!(config.font, FontSettings::default());
        let config = load("font_size = 18\nfont = \"nope\"\n");
        assert_eq!(config.font_size, 18.0);
        assert_eq!(config.font, FontSettings::default());
        assert_eq!(load("[font]\nligatures = 3\n").font, FontSettings::default());
    }

    #[test]
    fn default_font_settings_are_not_written_and_enabled_ones_round_trip() {
        assert!(FontSettings::default().raw_form().is_none());
        let path = std::env::temp_dir().join(format!("ms_font_rt_{}.toml", std::process::id()));
        let config = Config { font: FontSettings { ligatures: true }, ..Config::default() };
        config.save(&path).unwrap();
        assert!(std::fs::read_to_string(&path).unwrap().contains("[font]"));
        assert_eq!(Config::load_or_default(&path).font, FontSettings { ligatures: true });
        Config::default().save(&path).unwrap();
        assert!(!std::fs::read_to_string(&path).unwrap().contains("[font]"));
        std::fs::remove_file(&path).ok();
    }
}
