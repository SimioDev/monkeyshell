use monkeyshell_config::Config;
use monkeyshell_vt::Rgb;

type Triple = [f64; 3];

const WHITE: Triple = [255.0, 255.0, 255.0];
const BLACK: Triple = [0.0, 0.0, 0.0];
const DARK_LUMINANCE_LIMIT: f64 = 0.35;
const COLLISION_HUE_DEGREES: f64 = 30.0;
const COLLISION_MIN_SATURATION: f64 = 0.3;

const ANSI_RED: usize = 1;
const ANSI_GREEN: usize = 2;
const ANSI_YELLOW: usize = 3;
const ANSI_BLUE: usize = 4;

pub const MIN_TEXT2_RATIO: f64 = 7.0;
pub const MIN_TEXT_RATIO: f64 = 4.5;
pub const MIN_UI_RATIO: f64 = 3.0;

fn triple(c: Rgb) -> Triple {
    [f64::from(c.r), f64::from(c.g), f64::from(c.b)]
}

fn quantize(c: Triple) -> Triple {
    [
        c[0].round().clamp(0.0, 255.0),
        c[1].round().clamp(0.0, 255.0),
        c[2].round().clamp(0.0, 255.0),
    ]
}

fn to_rgb(c: Triple) -> Rgb {
    let q = quantize(c);
    Rgb {
        r: q[0] as u8,
        g: q[1] as u8,
        b: q[2] as u8,
    }
}

fn linear(v: f64) -> f64 {
    let v = v / 255.0;
    if v <= 0.04045 {
        v / 12.92
    } else {
        ((v + 0.055) / 1.055).powf(2.4)
    }
}

fn luminance(c: Triple) -> f64 {
    0.2126 * linear(c[0]) + 0.7152 * linear(c[1]) + 0.0722 * linear(c[2])
}

fn ratio(a: Triple, b: Triple) -> f64 {
    let (la, lb) = (luminance(a), luminance(b));
    let (hi, lo) = if la < lb { (lb, la) } else { (la, lb) };
    (hi + 0.05) / (lo + 0.05)
}

pub fn contrast_ratio(a: Rgb, b: Rgb) -> f64 {
    ratio(triple(a), triple(b))
}

fn mix(a: Triple, b: Triple, t: f64) -> Triple {
    [
        a[0] + (b[0] - a[0]) * t,
        a[1] + (b[1] - a[1]) * t,
        a[2] + (b[2] - a[2]) * t,
    ]
}

pub fn blend(a: Rgb, b: Rgb, t: f32) -> Rgb {
    to_rgb(mix(triple(a), triple(b), f64::from(t.clamp(0.0, 1.0))))
}

pub fn tinted_fill(base: Rgb, tint: Rgb, amount: f32, text: Rgb) -> Rgb {
    let mut amount = amount.clamp(0.0, 1.0);
    let mut fill = blend(base, tint, amount);
    while contrast_ratio(text, fill) < MIN_TEXT_RATIO && amount > 0.0 {
        amount = (amount - 0.02).max(0.0);
        fill = blend(base, tint, amount);
    }
    fill
}

fn ensure(c: Triple, against: Triple, min: f64, toward: Triple) -> Triple {
    let mut out = quantize(c);
    let mut step = 0u32;
    while ratio(out, against) < min && step < 50 {
        step += 1;
        out = quantize(mix(c, toward, f64::from(step) * 0.02));
    }
    out
}

fn ensure_either_way(c: Triple, against: Triple, min: f64, toward: Triple) -> Triple {
    let first = ensure(c, against, min, toward);
    if ratio(first, against) >= min {
        return first;
    }
    let opposite = if ratio(WHITE, against) >= ratio(BLACK, against) {
        WHITE
    } else {
        BLACK
    };
    let second = ensure(c, against, min, opposite);
    if ratio(second, against) >= ratio(first, against) {
        second
    } else {
        first
    }
}

fn hue_saturation(c: Triple) -> (f64, f64) {
    let (r, g, b) = (c[0] / 255.0, c[1] / 255.0, c[2] / 255.0);
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let l = (max + min) / 2.0;
    if (max - min).abs() < f64::EPSILON {
        return (0.0, 0.0);
    }
    let d = max - min;
    let s = if l > 0.5 {
        d / (2.0 - max - min)
    } else {
        d / (max + min)
    };
    let h = if (max - r).abs() < f64::EPSILON {
        ((g - b) / d).rem_euclid(6.0)
    } else if (max - g).abs() < f64::EPSILON {
        (b - r) / d + 2.0
    } else {
        (r - g) / d + 4.0
    };
    (h * 60.0, s)
}

fn hues_collide(a: Triple, b: Triple) -> bool {
    let (ha, sa) = hue_saturation(a);
    let (hb, _) = hue_saturation(b);
    let raw = (ha - hb).abs();
    let distance = raw.min(360.0 - raw);
    distance < COLLISION_HUE_DEGREES && sa > COLLISION_MIN_SATURATION
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ThemeInputs {
    pub background: Rgb,
    pub foreground: Rgb,
    pub focus: Rgb,
    pub red: Rgb,
    pub green: Rgb,
    pub yellow: Rgb,
    pub blue: Rgb,
    pub accent_override: Option<Rgb>,
}

impl ThemeInputs {
    pub fn from_config(config: &Config) -> ThemeInputs {
        let palette = &config.appearance.palette;
        ThemeInputs {
            background: config.colors.background,
            foreground: config.colors.foreground,
            focus: config.colors.focus_border_color,
            red: palette[ANSI_RED],
            green: palette[ANSI_GREEN],
            yellow: palette[ANSI_YELLOW],
            blue: palette[ANSI_BLUE],
            accent_override: config.ui.accent,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct UiTokens {
    pub dark: bool,
    pub accent_fell_back: bool,
    pub bg: Rgb,
    pub s1: Rgb,
    pub s2: Rgb,
    pub s3: Rgb,
    pub s4: Rgb,
    pub line: Rgb,
    pub line2: Rgb,
    pub line3: Rgb,
    pub text1: Rgb,
    pub text2: Rgb,
    pub text3: Rgb,
    pub accent: Rgb,
    pub accent_text: Rgb,
    pub accent_soft: Rgb,
    pub selection: Rgb,
    pub on_accent: Rgb,
    pub danger: Rgb,
    pub danger_fill: Rgb,
    pub success: Rgb,
    pub warning: Rgb,
    pub info: Rgb,
    pub scrim_alpha: u8,
    pub shadow_alpha: u8,
}

impl UiTokens {
    pub fn derive(config: &Config) -> UiTokens {
        UiTokens::derive_from(&ThemeInputs::from_config(config))
    }

    pub fn derive_from(inputs: &ThemeInputs) -> UiTokens {
        let b = triple(inputs.background);
        let f = triple(inputs.foreground);
        let dark = luminance(b) < DARK_LUMINANCE_LIMIT;

        let (s1, s2, s3, s4, line, line2) = if dark {
            (
                mix(b, f, 0.035),
                mix(b, f, 0.065),
                mix(b, f, 0.10),
                mix(b, f, 0.15),
                mix(b, f, 0.10),
                mix(b, f, 0.19),
            )
        } else {
            (
                mix(b, f, 0.04),
                mix(b, WHITE, 0.70),
                mix(b, f, 0.07),
                mix(b, f, 0.11),
                mix(b, f, 0.13),
                mix(b, f, 0.26),
            )
        };
        let (s1, s2, s3, s4, line, line2) = (
            quantize(s1),
            quantize(s2),
            quantize(s3),
            quantize(s4),
            quantize(line),
            quantize(line2),
        );

        let toward = if dark { WHITE } else { BLACK };

        let text1 = if ratio(f, s2) >= MIN_TEXT_RATIO {
            f
        } else {
            ensure_either_way(f, s2, MIN_TEXT2_RATIO, toward)
        };
        let text2 = ensure_either_way(mix(text1, b, 0.30), s2, MIN_TEXT2_RATIO, text1);
        let text3 = ensure_either_way(mix(text1, b, 0.50), s2, MIN_TEXT_RATIO, text1);
        let line3 = ensure_either_way(line2, s2, MIN_UI_RATIO, f);

        let accent_override = inputs.accent_override.map(triple);
        let focus = triple(inputs.focus);
        let red = triple(inputs.red);
        let accent_fell_back = accent_override.is_none() && hues_collide(focus, red);
        let base = match (accent_override, accent_fell_back) {
            (Some(custom), _) => custom,
            (None, true) => triple(inputs.blue),
            (None, false) => focus,
        };
        let accent = ensure_either_way(base, s2, MIN_UI_RATIO, toward);
        let accent_text = ensure_either_way(base, s2, MIN_TEXT_RATIO, toward);
        let mut soft_amount = if dark { 0.18 } else { 0.12 };
        let mut accent_soft = quantize(mix(s2, base, soft_amount));
        while ratio(text1, accent_soft) < MIN_TEXT_RATIO && soft_amount > 0.0 {
            soft_amount = (soft_amount - 0.02_f64).max(0.0);
            accent_soft = quantize(mix(s2, base, soft_amount));
        }
        let mut selection_amount = 0.34_f64;
        let mut selection = quantize(mix(s2, base, selection_amount));
        while ratio(text1, selection) < MIN_TEXT_RATIO && selection_amount > 0.0 {
            selection_amount = (selection_amount - 0.02).max(0.0);
            selection = quantize(mix(s2, base, selection_amount));
        }
        let on_accent = if ratio(BLACK, accent) > ratio(WHITE, accent) {
            BLACK
        } else {
            WHITE
        };

        let status = |c: Rgb| ensure_either_way(triple(c), s2, MIN_TEXT_RATIO, toward);
        let mut danger_fill = quantize(red);
        let mut guard = 0;
        while ratio(WHITE, danger_fill) < MIN_TEXT_RATIO
            && luminance(danger_fill) > 0.02
            && guard < 40
        {
            guard += 1;
            danger_fill = quantize(mix(danger_fill, BLACK, 0.04));
        }

        UiTokens {
            dark,
            accent_fell_back,
            bg: inputs.background,
            s1: to_rgb(s1),
            s2: to_rgb(s2),
            s3: to_rgb(s3),
            s4: to_rgb(s4),
            line: to_rgb(line),
            line2: to_rgb(line2),
            line3: to_rgb(line3),
            text1: to_rgb(text1),
            text2: to_rgb(text2),
            text3: to_rgb(text3),
            accent: to_rgb(accent),
            accent_text: to_rgb(accent_text),
            accent_soft: to_rgb(accent_soft),
            selection: to_rgb(selection),
            on_accent: to_rgb(on_accent),
            danger: to_rgb(status(inputs.red)),
            danger_fill: to_rgb(danger_fill),
            success: to_rgb(status(inputs.green)),
            warning: to_rgb(status(inputs.yellow)),
            info: to_rgb(status(inputs.blue)),
            scrim_alpha: if dark { 117 } else { 77 },
            shadow_alpha: if dark { 87 } else { 36 },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn rgb(v: u32) -> Rgb {
        Rgb {
            r: (v >> 16) as u8,
            g: (v >> 8) as u8,
            b: v as u8,
        }
    }

    fn inputs(bg: u32, fg: u32, focus: u32) -> ThemeInputs {
        ThemeInputs {
            background: rgb(bg),
            foreground: rgb(fg),
            focus: rgb(focus),
            red: rgb(0xcc6666),
            green: rgb(0xb5bd68),
            yellow: rgb(0xf0c674),
            blue: rgb(0x81a2be),
            accent_override: None,
        }
    }

    fn light_inputs() -> ThemeInputs {
        ThemeInputs {
            red: rgb(0xcf222e),
            green: rgb(0x1a7f37),
            yellow: rgb(0x9a6700),
            blue: rgb(0x0969da),
            ..inputs(0xfafafa, 0x1f2328, 0x0969da)
        }
    }

    fn hex(c: Rgb) -> String {
        format!("#{:02x}{:02x}{:02x}", c.r, c.g, c.b)
    }

    fn assert_invariants(name: &str, t: &UiTokens) {
        let r = |a: Rgb, b: Rgb| contrast_ratio(a, b);
        assert!(
            r(t.text1, t.s2) >= MIN_TEXT_RATIO,
            "{name} text1 {}",
            r(t.text1, t.s2)
        );
        assert!(
            r(t.text2, t.s2) >= MIN_TEXT_RATIO,
            "{name} text2 {}",
            r(t.text2, t.s2)
        );
        assert!(
            r(t.text3, t.s2) >= MIN_TEXT_RATIO,
            "{name} text3 {}",
            r(t.text3, t.s2)
        );
        assert!(
            r(t.accent, t.s2) >= MIN_UI_RATIO,
            "{name} accent {}",
            r(t.accent, t.s2)
        );
        assert!(
            r(t.accent_text, t.s2) >= MIN_TEXT_RATIO,
            "{name} accent_text {}",
            r(t.accent_text, t.s2)
        );
        assert!(
            r(t.line3, t.s2) >= MIN_UI_RATIO,
            "{name} line3 {}",
            r(t.line3, t.s2)
        );
        assert!(
            r(t.danger, t.s2) >= MIN_TEXT_RATIO,
            "{name} danger {}",
            r(t.danger, t.s2)
        );
        assert!(
            r(t.success, t.s2) >= MIN_TEXT_RATIO,
            "{name} success {}",
            r(t.success, t.s2)
        );
        assert!(
            r(t.warning, t.s2) >= MIN_TEXT_RATIO,
            "{name} warning {}",
            r(t.warning, t.s2)
        );
        assert!(
            r(t.info, t.s2) >= MIN_TEXT_RATIO,
            "{name} info {}",
            r(t.info, t.s2)
        );
        assert!(
            r(t.on_accent, t.accent) >= MIN_TEXT_RATIO,
            "{name} on_accent {}",
            r(t.on_accent, t.accent)
        );
        assert!(
            r(t.text1, t.selection) >= MIN_TEXT_RATIO,
            "{name} text1 on selection"
        );
        assert!(
            r(t.text1, t.accent_soft) >= MIN_TEXT_RATIO,
            "{name} text1 on soft {}",
            r(t.text1, t.accent_soft)
        );
    }

    #[test]
    fn default_theme_matches_the_documented_values() {
        let t = UiTokens::derive_from(&inputs(0x282c34, 0xffffff, 0x5e9eff));
        assert!(t.dark);
        assert!(!t.accent_fell_back);
        assert_eq!(hex(t.s1), "#30333b");
        assert_eq!(hex(t.s2), "#363a41");
        assert_eq!(hex(t.s3), "#3e4148");
        assert_eq!(hex(t.s4), "#484c52");
        assert_eq!(hex(t.line), "#3e4148");
        assert_eq!(hex(t.line2), "#51545b");
        assert_eq!(hex(t.text1), "#ffffff");
        assert_eq!(hex(t.accent_soft), "#3d4c63");
        assert_eq!(hex(t.on_accent), "#000000");
        assert_invariants("default", &t);
    }

    #[test]
    fn light_theme_matches_the_documented_surfaces() {
        let t = UiTokens::derive_from(&light_inputs());
        assert!(!t.dark);
        assert_eq!(hex(t.s1), "#f1f1f2");
        assert_eq!(hex(t.s2), "#fefefe");
        assert_eq!(hex(t.s3), "#ebebeb");
        assert_eq!(hex(t.line2), "#c1c2c3");
        assert_eq!(hex(t.accent), "#0969da");
        assert_eq!(hex(t.on_accent), "#ffffff");
        assert_invariants("light", &t);
    }

    #[test]
    fn owner_red_theme_falls_back_to_ansi_blue_for_the_accent() {
        let t = UiTokens::derive_from(&inputs(0x000000, 0xffffff, 0xcc0000));
        assert!(t.accent_fell_back);
        assert_eq!(hex(t.accent), "#81a2be");
        assert_eq!(hex(t.accent_text), "#81a2be");
        assert_eq!(hex(t.s2), "#111111");
        assert!(contrast_ratio(t.accent, t.s2) > 7.0);
        assert_invariants("owner", &t);
    }

    #[test]
    fn a_saturated_red_close_to_the_danger_hue_collides_and_a_blue_does_not() {
        let blue = UiTokens::derive_from(&inputs(0x282c34, 0xffffff, 0x5e9eff));
        assert!(!blue.accent_fell_back);
        let orange_red = UiTokens::derive_from(&inputs(0x282c34, 0xffffff, 0xff3300));
        assert!(orange_red.accent_fell_back);
        let grey = UiTokens::derive_from(&inputs(0x282c34, 0xffffff, 0x888888));
        assert!(!grey.accent_fell_back);
    }

    #[test]
    fn an_explicit_accent_wins_over_the_collision_fallback() {
        let mut i = inputs(0x000000, 0xffffff, 0xcc0000);
        i.accent_override = Some(rgb(0x00aa66));
        let t = UiTokens::derive_from(&i);
        assert!(!t.accent_fell_back);
        assert!(contrast_ratio(t.accent, t.s2) >= MIN_UI_RATIO);
        let (h, _) = hue_saturation(triple(t.accent));
        assert!((140.0..170.0).contains(&h));
    }

    #[test]
    fn twenty_three_sample_themes_hold_the_contrast_rules() {
        let dark_bgs: [(u32, u32); 8] = [
            (0x282c34, 0xabb2bf),
            (0x1e1e2e, 0xcdd6f4),
            (0x002b36, 0x839496),
            (0x1a1b26, 0xc0caf5),
            (0x282a36, 0xf8f8f2),
            (0x2e3440, 0xd8dee9),
            (0x1d2021, 0xebdbb2),
            (0x0d1117, 0xc9d1d9),
        ];
        let light_bgs: [(u32, u32); 8] = [
            (0xffffff, 0x24292f),
            (0xfdf6e3, 0x657b83),
            (0xeff1f5, 0x4c4f69),
            (0xfbf1c7, 0x3c3836),
            (0xfafafa, 0x383a42),
            (0xf5f5f5, 0x333333),
            (0xeeeeee, 0x222222),
            (0xe8e8e8, 0x1a1a1a),
        ];
        let contrast_bgs: [(u32, u32); 4] = [
            (0x000000, 0xffffff),
            (0xffffff, 0x000000),
            (0x000000, 0xffff00),
            (0x0000aa, 0xffffff),
        ];
        let focuses = [0x5e9eff, 0xcc0000, 0x00aa66, 0xffaa00];
        let mut count = 0;
        for (i, (bg, fg)) in dark_bgs
            .iter()
            .chain(light_bgs.iter())
            .chain(contrast_bgs.iter())
            .enumerate()
        {
            let t = UiTokens::derive_from(&inputs(*bg, *fg, focuses[i % focuses.len()]));
            assert_invariants(&format!("theme {i}"), &t);
            count += 1;
        }
        let owner = UiTokens::derive_from(&inputs(0x000000, 0xffffff, 0xcc0000));
        assert_invariants("owner", &owner);
        count += 1;
        let default = UiTokens::derive_from(&inputs(0x282c34, 0xffffff, 0x5e9eff));
        assert_invariants("default", &default);
        count += 1;
        let light = UiTokens::derive_from(&light_inputs());
        assert_invariants("light", &light);
        count += 1;
        assert_eq!(count, 23);
    }

    #[test]
    fn degenerate_themes_never_panic_and_keep_text_readable() {
        for (bg, fg) in [
            (0x808080, 0x808080),
            (0x000000, 0x000000),
            (0xffffff, 0xffffff),
            (0x777777, 0x888888),
        ] {
            let t = UiTokens::derive_from(&inputs(bg, fg, 0x808080));
            assert!(
                contrast_ratio(t.text1, t.s2) >= MIN_TEXT_RATIO,
                "{bg:06x} {fg:06x}"
            );
            assert!(contrast_ratio(t.text3, t.s2) >= 3.0);
        }
    }

    #[test]
    fn every_input_combination_on_a_coarse_grid_is_total() {
        let steps = [0u8, 64, 128, 192, 255];
        for &r in &steps {
            for &g in &steps {
                for &b in &steps {
                    let c = Rgb { r, g, b };
                    let t = UiTokens::derive_from(&ThemeInputs {
                        background: c,
                        foreground: Rgb {
                            r: 255 - r,
                            g: 255 - g,
                            b: 255 - b,
                        },
                        focus: c,
                        red: c,
                        green: c,
                        yellow: c,
                        blue: c,
                        accent_override: Some(c),
                    });
                    assert!(contrast_ratio(t.text1, t.s2) >= 1.0);
                }
            }
        }
    }

    #[test]
    fn derive_reads_the_config_theme_and_ui_accent() {
        let mut config = Config::default();
        config.colors.focus_border_color = rgb(0xcc0000);
        config.colors.background = rgb(0x000000);
        let t = UiTokens::derive(&config);
        assert!(t.accent_fell_back);
        config.ui.accent = Some(rgb(0x22aa88));
        let t = UiTokens::derive(&config);
        assert!(!t.accent_fell_back);
    }
}
