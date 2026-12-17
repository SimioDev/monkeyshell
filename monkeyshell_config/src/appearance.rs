use monkeyshell_vt::{DEFAULT_PALETTE, PALETTE_LEN, Rgb};
use serde::{Deserialize, Serialize};

use crate::terminal::{Lenient, lenient, lenient_int};
use crate::{parse_hex_color, rgb_to_hex};

pub const MIN_BLINK_INTERVAL_MS: u32 = 100;
pub const MAX_BLINK_INTERVAL_MS: u32 = 2000;
pub const DEFAULT_BLINK_INTERVAL_MS: u32 = 530;
pub const MAX_INACTIVE_PANE_DIM: f32 = 0.8;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum CursorShapeSetting {
    #[default]
    Block,
    Underline,
    Beam,
}

impl CursorShapeSetting {
    pub const ALL: [CursorShapeSetting; 3] =
        [CursorShapeSetting::Block, CursorShapeSetting::Underline, CursorShapeSetting::Beam];

    pub fn label(self) -> &'static str {
        match self {
            CursorShapeSetting::Block => "Block",
            CursorShapeSetting::Underline => "Underline",
            CursorShapeSetting::Beam => "Beam",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum UnfocusedCursor {
    #[default]
    Hollow,
    None,
    Same,
}

impl UnfocusedCursor {
    pub const ALL: [UnfocusedCursor; 3] = [UnfocusedCursor::Hollow, UnfocusedCursor::None, UnfocusedCursor::Same];

    pub fn label(self) -> &'static str {
        match self {
            UnfocusedCursor::Hollow => "Hollow outline",
            UnfocusedCursor::None => "Hidden",
            UnfocusedCursor::Same => "Same as focused",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CursorSettings {
    pub shape: CursorShapeSetting,
    pub blink: bool,
    pub blink_interval_ms: u32,
    pub color: Option<Rgb>,
    pub unfocused: UnfocusedCursor,
}

impl Default for CursorSettings {
    fn default() -> Self {
        CursorSettings {
            shape: CursorShapeSetting::Block,
            blink: false,
            blink_interval_ms: DEFAULT_BLINK_INTERVAL_MS,
            color: None,
            unfocused: UnfocusedCursor::Hollow,
        }
    }
}

pub fn clamp_blink_interval_ms(value: i64) -> u32 {
    value.clamp(MIN_BLINK_INTERVAL_MS as i64, MAX_BLINK_INTERVAL_MS as i64) as u32
}

pub fn clamp_inactive_pane_dim(value: f32) -> f32 {
    if value.is_finite() { value.clamp(0.0, MAX_INACTIVE_PANE_DIM) } else { 0.0 }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Appearance {
    pub palette: [Rgb; PALETTE_LEN],
    pub bold_is_bright: bool,
    pub allow_bold: bool,
    pub cursor: CursorSettings,
    pub inactive_pane_dim: f32,
    pub title_active_color: Option<Rgb>,
    pub title_inactive_color: Option<Rgb>,
    pub title_broadcast_color: Option<Rgb>,
}

impl Default for Appearance {
    fn default() -> Self {
        Appearance {
            palette: DEFAULT_PALETTE,
            bold_is_bright: false,
            allow_bold: true,
            cursor: CursorSettings::default(),
            inactive_pane_dim: 0.0,
            title_active_color: None,
            title_inactive_color: None,
            title_broadcast_color: None,
        }
    }
}

pub struct PalettePreset {
    pub name: &'static str,
    pub colors: [Rgb; PALETTE_LEN],
}

const fn hex(value: u32) -> Rgb {
    Rgb { r: (value >> 16) as u8, g: (value >> 8) as u8, b: value as u8 }
}

pub const PALETTE_PRESETS: [PalettePreset; 5] = [
    PalettePreset { name: "Default (current)", colors: DEFAULT_PALETTE },
    PalettePreset {
        name: "Solarized Dark",
        colors: [
            hex(0x073642),
            hex(0xdc322f),
            hex(0x859900),
            hex(0xb58900),
            hex(0x268bd2),
            hex(0xd33682),
            hex(0x2aa198),
            hex(0xeee8d5),
            hex(0x002b36),
            hex(0xcb4b16),
            hex(0x586e75),
            hex(0x657b83),
            hex(0x839496),
            hex(0x6c71c4),
            hex(0x93a1a1),
            hex(0xfdf6e3),
        ],
    },
    PalettePreset {
        name: "Dracula",
        colors: [
            hex(0x21222c),
            hex(0xff5555),
            hex(0x50fa7b),
            hex(0xf1fa8c),
            hex(0xbd93f9),
            hex(0xff79c6),
            hex(0x8be9fd),
            hex(0xf8f8f2),
            hex(0x6272a4),
            hex(0xff6e6e),
            hex(0x69ff94),
            hex(0xffffa5),
            hex(0xd6acff),
            hex(0xff92df),
            hex(0xa4ffff),
            hex(0xffffff),
        ],
    },
    PalettePreset {
        name: "Gruvbox Dark",
        colors: [
            hex(0x282828),
            hex(0xcc241d),
            hex(0x98971a),
            hex(0xd79921),
            hex(0x458588),
            hex(0xb16286),
            hex(0x689d6a),
            hex(0xa89984),
            hex(0x928374),
            hex(0xfb4934),
            hex(0xb8bb26),
            hex(0xfabd2f),
            hex(0x83a598),
            hex(0xd3869b),
            hex(0x8ec07c),
            hex(0xebdbb2),
        ],
    },
    PalettePreset {
        name: "Tango",
        colors: [
            hex(0x2e3436),
            hex(0xcc0000),
            hex(0x4e9a06),
            hex(0xc4a000),
            hex(0x3465a4),
            hex(0x75507b),
            hex(0x06989a),
            hex(0xd3d7cf),
            hex(0x555753),
            hex(0xef2929),
            hex(0x8ae234),
            hex(0xfce94f),
            hex(0x729fcf),
            hex(0xad7fa8),
            hex(0x34e2e2),
            hex(0xeeeeec),
        ],
    },
];

pub fn resolve_palette(entries: &[String]) -> [Rgb; PALETTE_LEN] {
    let mut palette = DEFAULT_PALETTE;
    for (slot, entry) in palette.iter_mut().zip(entries.iter()) {
        if let Ok(rgb) = parse_hex_color(entry) {
            *slot = rgb;
        }
    }
    palette
}

fn lenient_palette<'de, D>(deserializer: D) -> Result<Option<Vec<String>>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    Ok(match Lenient::<Vec<Lenient<String>>>::deserialize(deserializer)? {
        Lenient::Value(items) => Some(
            items
                .into_iter()
                .map(|item| match item {
                    Lenient::Value(text) => text,
                    Lenient::Other(_) => String::new(),
                })
                .collect(),
        ),
        Lenient::Other(_) => None,
    })
}

#[derive(Deserialize)]
#[serde(untagged)]
enum LenientFloat {
    Float(f64),
    Int(i64),
    Other(serde::de::IgnoredAny),
}

fn lenient_float<'de, D>(deserializer: D) -> Result<Option<f64>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    Ok(match LenientFloat::deserialize(deserializer)? {
        LenientFloat::Float(value) => Some(value),
        LenientFloat::Int(value) => Some(value as f64),
        LenientFloat::Other(_) => None,
    })
}

#[derive(Deserialize, Serialize, Default)]
pub(crate) struct RawAppearanceColors {
    #[serde(default, deserialize_with = "lenient_palette", skip_serializing_if = "Option::is_none")]
    pub(crate) palette: Option<Vec<String>>,
    #[serde(default, deserialize_with = "lenient", skip_serializing_if = "Option::is_none")]
    pub(crate) bold_is_bright: Option<bool>,
    #[serde(default, deserialize_with = "lenient", skip_serializing_if = "Option::is_none")]
    pub(crate) allow_bold: Option<bool>,
    #[serde(default, deserialize_with = "lenient_float", skip_serializing_if = "Option::is_none")]
    pub(crate) inactive_pane_dim: Option<f64>,
    #[serde(default, deserialize_with = "lenient", skip_serializing_if = "Option::is_none")]
    pub(crate) title_active_color: Option<String>,
    #[serde(default, deserialize_with = "lenient", skip_serializing_if = "Option::is_none")]
    pub(crate) title_inactive_color: Option<String>,
    #[serde(default, deserialize_with = "lenient", skip_serializing_if = "Option::is_none")]
    pub(crate) title_broadcast_color: Option<String>,
}

#[derive(Deserialize, Serialize, Default)]
pub(crate) struct RawCursor {
    #[serde(default, deserialize_with = "lenient", skip_serializing_if = "Option::is_none")]
    shape: Option<CursorShapeSetting>,
    #[serde(default, deserialize_with = "lenient", skip_serializing_if = "Option::is_none")]
    blink: Option<bool>,
    #[serde(default, deserialize_with = "lenient_int", skip_serializing_if = "Option::is_none")]
    blink_interval_ms: Option<i64>,
    #[serde(default, deserialize_with = "lenient", skip_serializing_if = "Option::is_none")]
    color: Option<String>,
    #[serde(default, deserialize_with = "lenient", skip_serializing_if = "Option::is_none")]
    unfocused: Option<UnfocusedCursor>,
}

impl RawCursor {
    fn resolve(self) -> CursorSettings {
        let defaults = CursorSettings::default();
        CursorSettings {
            shape: self.shape.unwrap_or(defaults.shape),
            blink: self.blink.unwrap_or(defaults.blink),
            blink_interval_ms: self.blink_interval_ms.map_or(defaults.blink_interval_ms, clamp_blink_interval_ms),
            color: self.color.as_deref().and_then(|text| parse_hex_color(text).ok()),
            unfocused: self.unfocused.unwrap_or(defaults.unfocused),
        }
    }

    fn from_settings(cursor: &CursorSettings) -> RawCursor {
        RawCursor {
            shape: Some(cursor.shape),
            blink: Some(cursor.blink),
            blink_interval_ms: Some(cursor.blink_interval_ms as i64),
            color: cursor.color.map(rgb_to_hex),
            unfocused: Some(cursor.unfocused),
        }
    }
}

fn optional_color(text: Option<&str>) -> Option<Rgb> {
    text.and_then(|text| parse_hex_color(text).ok())
}

impl Appearance {
    pub(crate) fn resolve(colors: RawAppearanceColors, cursor: Option<RawCursor>) -> Appearance {
        let defaults = Appearance::default();
        Appearance {
            palette: colors.palette.as_deref().map_or(defaults.palette, resolve_palette),
            bold_is_bright: colors.bold_is_bright.unwrap_or(defaults.bold_is_bright),
            allow_bold: colors.allow_bold.unwrap_or(defaults.allow_bold),
            cursor: cursor.map_or(defaults.cursor, RawCursor::resolve),
            inactive_pane_dim: colors.inactive_pane_dim.map_or(0.0, |value| clamp_inactive_pane_dim(value as f32)),
            title_active_color: optional_color(colors.title_active_color.as_deref()),
            title_inactive_color: optional_color(colors.title_inactive_color.as_deref()),
            title_broadcast_color: optional_color(colors.title_broadcast_color.as_deref()),
        }
    }

    pub(crate) fn raw_form(&self) -> (RawAppearanceColors, Option<RawCursor>) {
        let defaults = Appearance::default();
        let colors = RawAppearanceColors {
            palette: (self.palette != defaults.palette)
                .then(|| self.palette.iter().map(|rgb| rgb_to_hex(*rgb)).collect()),
            bold_is_bright: (self.bold_is_bright != defaults.bold_is_bright).then_some(self.bold_is_bright),
            allow_bold: (self.allow_bold != defaults.allow_bold).then_some(self.allow_bold),
            inactive_pane_dim: (self.inactive_pane_dim != 0.0).then_some(self.inactive_pane_dim as f64),
            title_active_color: self.title_active_color.map(rgb_to_hex),
            title_inactive_color: self.title_inactive_color.map(rgb_to_hex),
            title_broadcast_color: self.title_broadcast_color.map(rgb_to_hex),
        };
        let cursor = (self.cursor != defaults.cursor).then(|| RawCursor::from_settings(&self.cursor));
        (colors, cursor)
    }
}
