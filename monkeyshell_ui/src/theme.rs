use std::collections::BTreeMap;

use egui::style::{Selection, TextCursorStyle, WidgetVisuals, Widgets};
use egui::{Color32, CornerRadius, Margin, Shadow, Stroke, Style, TextStyle, Visuals, vec2};
use monkeyshell_vt::Rgb;

use crate::fonts;
use crate::metrics;
use crate::tokens::UiTokens;

pub fn color(c: Rgb) -> Color32 {
    Color32::from_rgb(c.r, c.g, c.b)
}

pub fn text_style_display() -> TextStyle {
    TextStyle::Name("display".into())
}

pub fn text_style_caption() -> TextStyle {
    TextStyle::Name("caption".into())
}

pub fn text_style_micro() -> TextStyle {
    TextStyle::Name("micro".into())
}

fn radius(value: u8) -> CornerRadius {
    CornerRadius::same(value)
}

fn widget(fill: Color32, weak_fill: Color32, stroke: Stroke, text: Color32) -> WidgetVisuals {
    WidgetVisuals {
        bg_fill: fill,
        weak_bg_fill: weak_fill,
        bg_stroke: stroke,
        corner_radius: radius(metrics::RADIUS_CONTROL),
        fg_stroke: Stroke::new(1.5, text),
        expansion: 0.0,
    }
}

pub fn style(tokens: &UiTokens) -> Style {
    let mut visuals = if tokens.dark {
        Visuals::dark()
    } else {
        Visuals::light()
    };
    let s1 = color(tokens.s1);
    let s2 = color(tokens.s2);
    let s3 = color(tokens.s3);
    let s4 = color(tokens.s4);
    let line = color(tokens.line);
    let line2 = color(tokens.line2);
    let line3 = color(tokens.line3);
    let text1 = color(tokens.text1);
    let text2 = color(tokens.text2);
    let accent = color(tokens.accent);
    let shadow_color = Color32::from_black_alpha(tokens.shadow_alpha);

    visuals.dark_mode = tokens.dark;
    visuals.override_text_color = None;
    visuals.weak_text_color = Some(text2);
    visuals.window_fill = s2;
    visuals.panel_fill = s2;
    visuals.extreme_bg_color = s1;
    visuals.text_edit_bg_color = Some(s1);
    visuals.faint_bg_color = s1;
    visuals.hyperlink_color = color(tokens.accent_text);
    visuals.warn_fg_color = color(tokens.warning);
    visuals.error_fg_color = color(tokens.danger);
    visuals.window_corner_radius = radius(metrics::RADIUS_DIALOG);
    visuals.menu_corner_radius = radius(metrics::RADIUS_POPOVER);
    visuals.window_stroke = Stroke::new(1.0, line2);
    visuals.window_shadow = Shadow {
        offset: [0, 12],
        blur: 32,
        spread: 0,
        color: shadow_color,
    };
    visuals.popup_shadow = Shadow {
        offset: [0, 8],
        blur: 24,
        spread: 0,
        color: shadow_color,
    };
    visuals.selection = Selection {
        bg_fill: color(tokens.selection),
        stroke: Stroke::new(1.0, text1),
    };
    visuals.text_cursor = TextCursorStyle {
        stroke: Stroke::new(2.0, text1),
        ..TextCursorStyle::default()
    };
    visuals.slider_trailing_fill = true;
    visuals.grid.striped = false;
    visuals.table.striped = false;
    visuals.disabled_alpha = 0.45;
    visuals.widgets = Widgets {
        noninteractive: widget(s1, s1, Stroke::new(1.0, line), text1),
        inactive: widget(s1, s1, Stroke::new(1.0, line3), text1),
        hovered: widget(s3, s3, Stroke::new(1.0, line3), text1),
        active: widget(s4, s4, Stroke::new(2.0, accent), text1),
        open: widget(s3, s3, Stroke::new(1.0, line2), text1),
    };

    let mut spacing = egui::Spacing {
        item_spacing: vec2(metrics::SPACE_2, metrics::SPACE_2),
        window_margin: Margin::same(metrics::SPACE_4 as i8),
        menu_margin: Margin::same(metrics::SPACE_1 as i8),
        button_padding: vec2(metrics::SPACE_3, 5.0),
        indent: 18.0,
        interact_size: vec2(32.0, 24.0),
        slider_rail_height: 4.0,
        combo_height: 240.0,
        ..egui::Spacing::default()
    };
    spacing.scroll.bar_width = 8.0;

    let mut text_styles = BTreeMap::new();
    text_styles.insert(TextStyle::Small, fonts::body_sized(metrics::TEXT_SMALL));
    text_styles.insert(TextStyle::Body, fonts::body_sized(metrics::TEXT_BODY));
    text_styles.insert(TextStyle::Button, fonts::medium(metrics::TEXT_BODY));
    text_styles.insert(TextStyle::Heading, fonts::semibold(metrics::TEXT_TITLE));
    text_styles.insert(
        TextStyle::Monospace,
        egui::FontId::monospace(metrics::TEXT_SMALL),
    );
    text_styles.insert(text_style_display(), fonts::semibold(metrics::TEXT_DISPLAY));
    text_styles.insert(
        text_style_caption(),
        fonts::body_sized(metrics::TEXT_CAPTION),
    );
    text_styles.insert(text_style_micro(), fonts::medium(metrics::TEXT_MICRO));

    Style {
        visuals,
        spacing,
        text_styles,
        ..Style::default()
    }
}

pub fn install_fonts(ctx: &egui::Context) {
    ctx.set_fonts(fonts::definitions());
}

fn tokens_id() -> egui::Id {
    egui::Id::unique("monkeyshell_ui_tokens")
}

pub fn tokens(ctx: &egui::Context) -> UiTokens {
    ctx.data(|data| data.get_temp::<UiTokens>(tokens_id()))
        .unwrap_or_else(|| UiTokens::derive(&monkeyshell_config::Config::default()))
}

pub fn apply(ctx: &egui::Context, tokens: &UiTokens) {
    ctx.data_mut(|data| data.insert_temp(tokens_id(), *tokens));
    let style = style(tokens);
    ctx.set_style_of(egui::Theme::Dark, style.clone());
    ctx.set_style_of(egui::Theme::Light, style);
    ctx.set_theme(if tokens.dark {
        egui::Theme::Dark
    } else {
        egui::Theme::Light
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tokens::ThemeInputs;
    use monkeyshell_config::Config;

    fn tokens_for(bg: Rgb, fg: Rgb) -> UiTokens {
        let mut config = Config::default();
        config.colors.background = bg;
        config.colors.foreground = fg;
        UiTokens::derive_from(&ThemeInputs::from_config(&config))
    }

    #[test]
    fn text_is_no_longer_forced_to_one_color() {
        let style = style(&UiTokens::derive(&Config::default()));
        assert_eq!(style.visuals.override_text_color, None);
        assert_eq!(
            style.visuals.weak_text_color,
            Some(color(UiTokens::derive(&Config::default()).text2))
        );
    }

    #[test]
    fn surfaces_come_from_the_tokens() {
        let tokens = UiTokens::derive(&Config::default());
        let style = style(&tokens);
        assert_eq!(style.visuals.window_fill, color(tokens.s2));
        assert_eq!(style.visuals.panel_fill, color(tokens.s2));
        assert_eq!(style.visuals.widgets.hovered.weak_bg_fill, color(tokens.s3));
        assert_eq!(
            style.visuals.widgets.active.bg_stroke.color,
            color(tokens.accent)
        );
        assert_eq!(style.visuals.widgets.active.bg_stroke.width, 2.0);
        assert_eq!(style.visuals.hyperlink_color, color(tokens.accent_text));
    }

    #[test]
    fn light_themes_switch_the_base_visuals() {
        let dark = style(&tokens_for(
            Rgb {
                r: 0x28,
                g: 0x2c,
                b: 0x34,
            },
            Rgb {
                r: 255,
                g: 255,
                b: 255,
            },
        ));
        let light = style(&tokens_for(
            Rgb {
                r: 0xfa,
                g: 0xfa,
                b: 0xfa,
            },
            Rgb {
                r: 0x1f,
                g: 0x23,
                b: 0x28,
            },
        ));
        assert!(dark.visuals.dark_mode);
        assert!(!light.visuals.dark_mode);
    }

    #[test]
    fn radii_follow_the_scale() {
        let style = style(&UiTokens::derive(&Config::default()));
        assert_eq!(style.visuals.window_corner_radius, CornerRadius::same(14));
        assert_eq!(style.visuals.menu_corner_radius, CornerRadius::same(10));
        assert_eq!(
            style.visuals.widgets.inactive.corner_radius,
            CornerRadius::same(6)
        );
    }

    #[test]
    fn text_styles_use_ubuntu_sans_weights() {
        let style = style(&UiTokens::derive(&Config::default()));
        assert_eq!(style.text_styles[&TextStyle::Body].size, 13.0);
        assert_eq!(
            style.text_styles[&TextStyle::Heading].family,
            fonts::semibold_family()
        );
        assert_eq!(
            style.text_styles[&TextStyle::Button].family,
            fonts::medium_family()
        );
        assert_eq!(style.text_styles[&text_style_display()].size, 20.0);
        assert_eq!(style.text_styles[&text_style_caption()].size, 12.0);
    }

    #[test]
    fn spacing_sits_on_the_four_point_grid() {
        let style = style(&UiTokens::derive(&Config::default()));
        assert_eq!(style.spacing.item_spacing, vec2(8.0, 8.0));
        assert_eq!(style.spacing.window_margin, Margin::same(16));
        assert_eq!(style.spacing.button_padding.x, 12.0);
    }

    #[test]
    fn applying_the_theme_works_on_a_live_context() {
        let ctx = egui::Context::default();
        install_fonts(&ctx);
        apply(&ctx, &UiTokens::derive(&Config::default()));
        let mut output = ctx.run_ui(egui::RawInput::default(), |_| {});
        output.textures_delta.clear();
        assert!(ctx.global_style().visuals.override_text_color.is_none());
        assert_eq!(super::tokens(&ctx), UiTokens::derive(&Config::default()));
    }
}
