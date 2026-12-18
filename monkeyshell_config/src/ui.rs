use monkeyshell_vt::Rgb;
use serde::{Deserialize, Serialize};

use crate::terminal::lenient;
use crate::{parse_hex_color, rgb_to_hex};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UiSettings {
    pub accent: Option<Rgb>,
    pub show_toolbar_icons: bool,
    pub toasts: bool,
}

impl Default for UiSettings {
    fn default() -> Self {
        UiSettings { accent: None, show_toolbar_icons: true, toasts: true }
    }
}

#[derive(Deserialize, Serialize, Default)]
pub(crate) struct RawUi {
    #[serde(default, deserialize_with = "lenient", skip_serializing_if = "Option::is_none")]
    accent: Option<String>,
    #[serde(default, deserialize_with = "lenient", skip_serializing_if = "Option::is_none")]
    show_toolbar_icons: Option<bool>,
    #[serde(default, deserialize_with = "lenient", skip_serializing_if = "Option::is_none")]
    toasts: Option<bool>,
}

impl UiSettings {
    pub(crate) fn resolve(raw: Option<RawUi>) -> UiSettings {
        let defaults = UiSettings::default();
        let Some(raw) = raw else { return defaults };
        UiSettings {
            accent: raw.accent.as_deref().and_then(|text| parse_hex_color(text).ok()),
            show_toolbar_icons: raw.show_toolbar_icons.unwrap_or(defaults.show_toolbar_icons),
            toasts: raw.toasts.unwrap_or(defaults.toasts),
        }
    }

    pub(crate) fn raw_form(&self) -> Option<RawUi> {
        (*self != UiSettings::default()).then(|| RawUi {
            accent: self.accent.map(rgb_to_hex),
            show_toolbar_icons: (!self.show_toolbar_icons).then_some(false),
            toasts: (!self.toasts).then_some(false),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Config;

    fn load(body: &str) -> Config {
        let path = std::env::temp_dir().join(format!("ms_ui_{}_{}.toml", std::process::id(), body.len()));
        std::fs::write(&path, body).unwrap();
        let config = Config::load_or_default(&path);
        std::fs::remove_file(&path).ok();
        config
    }

    #[test]
    fn a_file_without_a_ui_table_gets_the_defaults() {
        let config = load("font_size = 14\n");
        assert_eq!(config.ui, UiSettings::default());
        assert!(config.ui.show_toolbar_icons);
        assert!(config.ui.toasts);
        assert_eq!(config.ui.accent, None);
    }

    #[test]
    fn the_ui_table_is_read() {
        let config = load("[ui]\naccent = \"#112233\"\nshow_toolbar_icons = false\ntoasts = false\n");
        assert_eq!(config.ui.accent, Some(Rgb { r: 0x11, g: 0x22, b: 0x33 }));
        assert!(!config.ui.show_toolbar_icons);
        assert!(!config.ui.toasts);
    }

    #[test]
    fn malformed_ui_values_fall_back_without_losing_the_rest_of_the_file() {
        let config = load("font_size = 17\n[ui]\naccent = 5\nshow_toolbar_icons = \"maybe\"\ntoasts = 3\n");
        assert_eq!(config.font_size, 17.0);
        assert_eq!(config.ui, UiSettings::default());
        let config = load("font_size = 18\nui = \"nope\"\n");
        assert_eq!(config.font_size, 18.0);
        assert_eq!(config.ui, UiSettings::default());
        let config = load("[ui]\naccent = \"red\"\n");
        assert_eq!(config.ui.accent, None);
    }

    #[test]
    fn default_ui_settings_are_not_written_and_custom_ones_round_trip() {
        assert!(UiSettings::default().raw_form().is_none());
        let path = std::env::temp_dir().join(format!("ms_ui_rt_{}.toml", std::process::id()));
        let config = Config {
            ui: UiSettings { accent: Some(Rgb { r: 1, g: 2, b: 3 }), show_toolbar_icons: false, toasts: false },
            ..Config::default()
        };
        config.save(&path).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("[ui]"));
        assert_eq!(Config::load_or_default(&path), config);
        std::fs::remove_file(&path).ok();
    }
}
