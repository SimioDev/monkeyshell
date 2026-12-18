use egui::{
    Align, Color32, CornerRadius, Frame, Layout, Margin, Response, RichText, Role, Sense, Stroke,
    StrokeKind, TextEdit, Ui, Vec2, WidgetInfo, pos2, vec2,
};
use monkeyshell_vt::Rgb;

use crate::fonts;
use crate::icons::{self, Icon};
use crate::metrics;
use crate::theme::{self, color};
use crate::tokens::{UiTokens, blend, tinted_fill};

const DISABLED_ALPHA: f32 = 0.45;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ButtonKind {
    Primary,
    Secondary,
    Ghost,
    Danger,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WidgetState {
    Rest,
    Hover,
    Active,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ButtonColors {
    pub fill: Option<Rgb>,
    pub text: Rgb,
    pub stroke: Option<Rgb>,
}

fn nudged(base: Rgb, on: Rgb, amount: f32) -> Rgb {
    let toward = if on.r < 128 {
        Rgb {
            r: 255,
            g: 255,
            b: 255,
        }
    } else {
        Rgb { r: 0, g: 0, b: 0 }
    };
    blend(base, toward, amount)
}

pub fn button_colors(kind: ButtonKind, state: WidgetState, t: &UiTokens) -> ButtonColors {
    match (kind, state) {
        (ButtonKind::Primary, WidgetState::Rest) => ButtonColors {
            fill: Some(t.accent),
            text: t.on_accent,
            stroke: None,
        },
        (ButtonKind::Primary, WidgetState::Hover) => ButtonColors {
            fill: Some(nudged(t.accent, t.on_accent, 0.12)),
            text: t.on_accent,
            stroke: None,
        },
        (ButtonKind::Primary, WidgetState::Active) => ButtonColors {
            fill: Some(nudged(t.accent, t.on_accent, 0.22)),
            text: t.on_accent,
            stroke: None,
        },
        (ButtonKind::Secondary, WidgetState::Rest) => ButtonColors {
            fill: Some(t.s3),
            text: t.text1,
            stroke: Some(t.line2),
        },
        (ButtonKind::Secondary, WidgetState::Hover) => ButtonColors {
            fill: Some(t.s4),
            text: t.text1,
            stroke: Some(t.line3),
        },
        (ButtonKind::Secondary, WidgetState::Active) => ButtonColors {
            fill: Some(blend(t.s4, t.text1, 0.06)),
            text: t.text1,
            stroke: Some(t.line3),
        },
        (ButtonKind::Ghost, WidgetState::Rest) => ButtonColors {
            fill: None,
            text: t.text2,
            stroke: None,
        },
        (ButtonKind::Ghost, WidgetState::Hover) => ButtonColors {
            fill: Some(t.s3),
            text: t.text1,
            stroke: None,
        },
        (ButtonKind::Ghost, WidgetState::Active) => ButtonColors {
            fill: Some(t.s4),
            text: t.text1,
            stroke: None,
        },
        (ButtonKind::Danger, WidgetState::Rest) => ButtonColors {
            fill: Some(t.danger_fill),
            text: Rgb {
                r: 255,
                g: 255,
                b: 255,
            },
            stroke: None,
        },
        (ButtonKind::Danger, WidgetState::Hover) => ButtonColors {
            fill: Some(blend(t.danger_fill, Rgb { r: 0, g: 0, b: 0 }, 0.12)),
            text: Rgb {
                r: 255,
                g: 255,
                b: 255,
            },
            stroke: None,
        },
        (ButtonKind::Danger, WidgetState::Active) => ButtonColors {
            fill: Some(blend(t.danger_fill, Rgb { r: 0, g: 0, b: 0 }, 0.22)),
            text: Rgb {
                r: 255,
                g: 255,
                b: 255,
            },
            stroke: None,
        },
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChipKind {
    Neutral,
    Outline,
    Accent,
    Success,
    Warning,
    Danger,
    Info,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ChipColors {
    pub fill: Option<Rgb>,
    pub text: Rgb,
    pub stroke: Option<Rgb>,
}

pub fn chip_colors(kind: ChipKind, t: &UiTokens) -> ChipColors {
    let tint = |status: Rgb| ChipColors {
        fill: Some(tinted_fill(t.s2, status, 0.16, status)),
        text: status,
        stroke: None,
    };
    match kind {
        ChipKind::Neutral => ChipColors {
            fill: Some(t.s3),
            text: t.text2,
            stroke: None,
        },
        ChipKind::Outline => ChipColors {
            fill: None,
            text: t.text2,
            stroke: Some(t.line2),
        },
        ChipKind::Accent => tint(t.accent_text),
        ChipKind::Success => tint(t.success),
        ChipKind::Warning => tint(t.warning),
        ChipKind::Danger => tint(t.danger),
        ChipKind::Info => tint(t.info),
    }
}

pub fn row_height(has_description: bool) -> f32 {
    if has_description { 56.0 } else { 44.0 }
}

pub fn button_width(text_width: f32, has_icon: bool) -> f32 {
    let icon = if has_icon {
        14.0 + metrics::SPACE_2 - 2.0
    } else {
        0.0
    };
    (metrics::SPACE_3 * 2.0 + text_width + icon).ceil()
}

fn faded(ui: &Ui, c: Color32) -> Color32 {
    if ui.is_enabled() {
        c
    } else {
        c.gamma_multiply(DISABLED_ALPHA)
    }
}

fn state_of(response: &Response) -> WidgetState {
    if response.is_pointer_button_down_on() {
        WidgetState::Active
    } else if response.hovered() || response.has_focus() {
        WidgetState::Hover
    } else {
        WidgetState::Rest
    }
}

pub fn focus_ring(ui: &Ui, rect: egui::Rect, rounding: u8) {
    let tokens = theme::tokens(ui.ctx());
    ui.painter().rect_stroke(
        rect.expand(1.0),
        CornerRadius::same(rounding.saturating_add(1)),
        Stroke::new(2.0, color(tokens.accent)),
        StrokeKind::Outside,
    );
}

pub fn button(ui: &mut Ui, kind: ButtonKind, label: &str) -> Response {
    button_with_icon(ui, kind, None, label)
}

pub fn button_with_icon(
    ui: &mut Ui,
    kind: ButtonKind,
    icon: Option<Icon>,
    label: &str,
) -> Response {
    let tokens = theme::tokens(ui.ctx());
    let kind = if !ui.is_enabled() && matches!(kind, ButtonKind::Primary | ButtonKind::Danger) {
        ButtonKind::Secondary
    } else {
        kind
    };
    let galley = ui.painter().layout_no_wrap(
        label.to_string(),
        fonts::medium(metrics::TEXT_BODY),
        Color32::WHITE,
    );
    let width = button_width(galley.size().x, icon.is_some());
    let (rect, response) =
        ui.allocate_exact_size(vec2(width, metrics::BUTTON_HEIGHT), Sense::click());
    response.widget_info(|| WidgetInfo::labeled(Role::Button, ui.is_enabled(), label));
    if ui.is_rect_visible(rect) {
        let colors = button_colors(
            kind,
            if ui.is_enabled() {
                state_of(&response)
            } else {
                WidgetState::Rest
            },
            &tokens,
        );
        let radius = CornerRadius::same(metrics::RADIUS_CONTROL);
        if let Some(fill) = colors.fill {
            ui.painter()
                .rect_filled(rect, radius, faded(ui, color(fill)));
        }
        if let Some(stroke) = colors.stroke {
            ui.painter().rect_stroke(
                rect,
                radius,
                Stroke::new(1.0, faded(ui, color(stroke))),
                StrokeKind::Inside,
            );
        }
        let text_color = faded(ui, color(colors.text));
        let mut x = rect.left() + metrics::SPACE_3;
        if let Some(icon) = icon {
            let icon_rect =
                egui::Rect::from_min_size(pos2(x, rect.center().y - 7.0), Vec2::splat(14.0));
            icons::paint_in(ui.painter(), icon_rect, icon, text_color);
            x += 14.0 + metrics::SPACE_2 - 2.0;
        }
        let galley = ui.painter().layout_no_wrap(
            label.to_string(),
            fonts::medium(metrics::TEXT_BODY),
            text_color,
        );
        ui.painter().galley(
            pos2(x, rect.center().y - galley.size().y / 2.0),
            galley,
            text_color,
        );
        if response.has_focus() {
            focus_ring(ui, rect, metrics::RADIUS_CONTROL);
        }
    }
    response
}

pub fn icon_button(ui: &mut Ui, icon: Icon, tooltip: &str) -> Response {
    let tokens = theme::tokens(ui.ctx());
    let (rect, response) =
        ui.allocate_exact_size(Vec2::splat(metrics::ICON_BUTTON), Sense::click());
    response.widget_info(|| WidgetInfo::labeled(Role::Button, ui.is_enabled(), tooltip));
    if ui.is_rect_visible(rect) {
        let colors = button_colors(
            ButtonKind::Ghost,
            if ui.is_enabled() {
                state_of(&response)
            } else {
                WidgetState::Rest
            },
            &tokens,
        );
        if let Some(fill) = colors.fill {
            ui.painter().rect_filled(
                rect,
                CornerRadius::same(metrics::RADIUS_CONTROL),
                faded(ui, color(fill)),
            );
        }
        let icon_rect = egui::Rect::from_center_size(rect.center(), Vec2::splat(metrics::ICON));
        icons::paint_in(ui.painter(), icon_rect, icon, faded(ui, color(colors.text)));
        if response.has_focus() {
            focus_ring(ui, rect, metrics::RADIUS_CONTROL);
        }
    }
    response.on_hover_text(tooltip)
}

pub fn toggle(ui: &mut Ui, on: &mut bool) -> Response {
    let tokens = theme::tokens(ui.ctx());
    let (rect, mut response) = ui.allocate_exact_size(
        vec2(metrics::SWITCH_WIDTH, metrics::SWITCH_HEIGHT),
        Sense::click(),
    );
    if response.clicked() {
        *on = !*on;
        response.mark_changed();
    }
    let value = *on;
    response.widget_info(|| WidgetInfo::selected(Role::CheckBox, ui.is_enabled(), value, ""));
    if ui.is_rect_visible(rect) {
        let hover = response.hovered();
        let track = if value {
            if hover {
                nudged(tokens.accent, tokens.on_accent, 0.12)
            } else {
                tokens.accent
            }
        } else if hover {
            tokens.line2
        } else {
            tokens.s4
        };
        let radius = CornerRadius::same((metrics::SWITCH_HEIGHT / 2.0) as u8);
        ui.painter()
            .rect_filled(rect, radius, faded(ui, color(track)));
        if !value {
            ui.painter().rect_stroke(
                rect,
                radius,
                Stroke::new(1.0, faded(ui, color(tokens.line3))),
                StrokeKind::Inside,
            );
        }
        let knob = if value {
            tokens.on_accent
        } else {
            tokens.text2
        };
        let travel = metrics::SWITCH_WIDTH - metrics::SWITCH_HEIGHT;
        let cx = rect.left() + metrics::SWITCH_HEIGHT / 2.0 + if value { travel } else { 0.0 };
        ui.painter()
            .circle_filled(pos2(cx, rect.center().y), 6.0, faded(ui, color(knob)));
        if response.has_focus() {
            focus_ring(ui, rect, (metrics::SWITCH_HEIGHT / 2.0) as u8);
        }
    }
    response
}

pub fn checkbox(ui: &mut Ui, checked: &mut bool, label: &str) -> Response {
    let tokens = theme::tokens(ui.ctx());
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_string(), fonts::body(), Color32::WHITE);
    let width = metrics::CHECKBOX + metrics::SPACE_2 + galley.size().x;
    let height = metrics::CHECKBOX.max(galley.size().y).max(20.0);
    let (rect, mut response) = ui.allocate_exact_size(vec2(width, height), Sense::click());
    if response.clicked() {
        *checked = !*checked;
        response.mark_changed();
    }
    let value = *checked;
    response.widget_info(|| WidgetInfo::selected(Role::CheckBox, ui.is_enabled(), value, label));
    if ui.is_rect_visible(rect) {
        let box_rect = egui::Rect::from_min_size(
            pos2(rect.left(), rect.center().y - metrics::CHECKBOX / 2.0),
            Vec2::splat(metrics::CHECKBOX),
        );
        let radius = CornerRadius::same(metrics::RADIUS_CHIP);
        if value {
            let fill = if response.hovered() {
                nudged(tokens.accent, tokens.on_accent, 0.12)
            } else {
                tokens.accent
            };
            ui.painter()
                .rect_filled(box_rect, radius, faded(ui, color(fill)));
            icons::paint_in(
                ui.painter(),
                box_rect,
                Icon::Check,
                faded(ui, color(tokens.on_accent)),
            );
        } else {
            let fill = if response.hovered() {
                tokens.s3
            } else {
                tokens.s1
            };
            ui.painter()
                .rect_filled(box_rect, radius, faded(ui, color(fill)));
            ui.painter().rect_stroke(
                box_rect,
                radius,
                Stroke::new(1.5, faded(ui, color(tokens.line3))),
                StrokeKind::Inside,
            );
        }
        let text_color = faded(ui, color(tokens.text1));
        let galley = ui
            .painter()
            .layout_no_wrap(label.to_string(), fonts::body(), text_color);
        ui.painter().galley(
            pos2(
                box_rect.right() + metrics::SPACE_2,
                rect.center().y - galley.size().y / 2.0,
            ),
            galley,
            text_color,
        );
        if response.has_focus() {
            focus_ring(ui, box_rect, metrics::RADIUS_CHIP);
        }
    }
    response
}

pub fn setting_row<R>(
    ui: &mut Ui,
    label: &str,
    description: Option<&str>,
    add_control: impl FnOnce(&mut Ui) -> R,
) -> R {
    let height = row_height(description.is_some());
    ui.horizontal(|ui| {
        ui.set_min_height(height);
        ui.vertical(|ui| {
            ui.add_space(((height - 18.0 - description.map_or(0.0, |_| 17.0)) / 2.0).max(0.0));
            ui.label(RichText::new(label).font(fonts::medium(metrics::TEXT_HEADING)));
            if let Some(description) = description {
                ui.label(
                    RichText::new(description)
                        .font(fonts::body_sized(metrics::TEXT_SMALL))
                        .weak(),
                );
            }
        });
        ui.with_layout(Layout::right_to_left(Align::Center), add_control)
            .inner
    })
    .inner
}

pub fn text_input(ui: &mut Ui, text: &mut String, hint: &str) -> Response {
    let tokens = theme::tokens(ui.ctx());
    let frame = Frame::new()
        .fill(color(tokens.s1))
        .corner_radius(CornerRadius::same(metrics::RADIUS_CONTROL))
        .inner_margin(Margin::symmetric(10, 6));
    let mut prepared = frame.begin(ui);
    let inner = {
        let content = &mut prepared.content_ui;
        content.set_min_height(metrics::INPUT_HEIGHT - 12.0);
        content.add(
            TextEdit::singleline(text)
                .frame(Frame::NONE)
                .desired_width(f32::INFINITY)
                .align(egui::Align2::LEFT_CENTER)
                .hint_text(RichText::new(hint).color(color(tokens.text3))),
        )
    };
    let focused = inner.has_focus();
    prepared.frame.stroke = if focused {
        Stroke::new(2.0, color(tokens.accent))
    } else {
        Stroke::new(1.0, color(tokens.line2))
    };
    prepared.end(ui);
    inner
}

pub fn chip(ui: &mut Ui, kind: ChipKind, text: &str) -> Response {
    let tokens = theme::tokens(ui.ctx());
    let colors = chip_colors(kind, &tokens);
    let galley =
        ui.painter()
            .layout_no_wrap(text.to_string(), fonts::medium(11.5), color(colors.text));
    let size = vec2(
        galley.size().x + metrics::SPACE_2 * 1.5,
        metrics::CHIP_HEIGHT,
    );
    let (rect, response) = ui.allocate_exact_size(size, Sense::hover());
    if ui.is_rect_visible(rect) {
        let radius = CornerRadius::same(metrics::RADIUS_CHIP);
        if let Some(fill) = colors.fill {
            ui.painter().rect_filled(rect, radius, color(fill));
        }
        if let Some(stroke) = colors.stroke {
            ui.painter().rect_stroke(
                rect,
                radius,
                Stroke::new(1.0, color(stroke)),
                StrokeKind::Inside,
            );
        }
        ui.painter().galley(
            pos2(
                rect.center().x - galley.size().x / 2.0,
                rect.center().y - galley.size().y / 2.0,
            ),
            galley,
            color(colors.text),
        );
    }
    response
}

pub fn status_dot(ui: &mut Ui, dot: Rgb) -> Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(8.0), Sense::hover());
    ui.painter().circle_filled(rect.center(), 3.5, color(dot));
    response
}

pub fn keycap(ui: &mut Ui, text: &str) -> Response {
    let tokens = theme::tokens(ui.ctx());
    let galley = ui.painter().layout_no_wrap(
        text.to_string(),
        fonts::medium(metrics::TEXT_MICRO),
        color(tokens.text2),
    );
    let width = (galley.size().x + metrics::SPACE_2 * 1.5).max(metrics::KEYCAP_HEIGHT);
    let (rect, response) =
        ui.allocate_exact_size(vec2(width, metrics::KEYCAP_HEIGHT), Sense::hover());
    if ui.is_rect_visible(rect) {
        let radius = CornerRadius::same(metrics::RADIUS_CHIP);
        ui.painter().rect_filled(rect, radius, color(tokens.s3));
        ui.painter().rect_stroke(
            rect,
            radius,
            Stroke::new(1.0, color(tokens.line2)),
            StrokeKind::Inside,
        );
        ui.painter().galley(
            pos2(
                rect.center().x - galley.size().x / 2.0,
                rect.center().y - galley.size().y / 2.0,
            ),
            galley,
            color(tokens.text2),
        );
    }
    response
}

pub fn keycaps(ui: &mut Ui, keys: &[&str]) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = metrics::SPACE_1;
        for key in keys {
            keycap(ui, key);
        }
    });
}

pub fn section_label(ui: &mut Ui, text: &str) {
    let tokens = theme::tokens(ui.ctx());
    ui.label(
        RichText::new(text.to_uppercase())
            .font(fonts::medium(11.5))
            .color(color(tokens.text3)),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tokens::{MIN_TEXT_RATIO, contrast_ratio};
    use monkeyshell_config::Config;

    fn themes() -> Vec<(&'static str, UiTokens)> {
        let mut out = Vec::new();
        let default = Config::default();
        out.push(("default", UiTokens::derive(&default)));
        let mut owner = Config::default();
        owner.colors.background = Rgb { r: 0, g: 0, b: 0 };
        owner.colors.focus_border_color = Rgb {
            r: 0xcc,
            g: 0,
            b: 0,
        };
        out.push(("owner", UiTokens::derive(&owner)));
        let mut light = Config::default();
        light.colors.background = Rgb {
            r: 0xfa,
            g: 0xfa,
            b: 0xfa,
        };
        light.colors.foreground = Rgb {
            r: 0x1f,
            g: 0x23,
            b: 0x28,
        };
        light.colors.focus_border_color = Rgb {
            r: 0x09,
            g: 0x69,
            b: 0xda,
        };
        light.appearance.palette[1] = Rgb {
            r: 0xcf,
            g: 0x22,
            b: 0x2e,
        };
        light.appearance.palette[2] = Rgb {
            r: 0x1a,
            g: 0x7f,
            b: 0x37,
        };
        light.appearance.palette[3] = Rgb {
            r: 0x9a,
            g: 0x67,
            b: 0x00,
        };
        light.appearance.palette[4] = Rgb {
            r: 0x09,
            g: 0x69,
            b: 0xda,
        };
        out.push(("light", UiTokens::derive(&light)));
        out
    }

    #[test]
    fn button_text_keeps_aa_contrast_in_every_kind_and_state() {
        for (name, t) in themes() {
            for kind in [
                ButtonKind::Primary,
                ButtonKind::Secondary,
                ButtonKind::Ghost,
                ButtonKind::Danger,
            ] {
                for state in [WidgetState::Rest, WidgetState::Hover, WidgetState::Active] {
                    let c = button_colors(kind, state, &t);
                    let backdrop = c.fill.unwrap_or(t.s2);
                    let ratio = contrast_ratio(c.text, backdrop);
                    assert!(ratio >= MIN_TEXT_RATIO, "{name} {kind:?} {state:?} {ratio}");
                }
            }
        }
    }

    #[test]
    fn secondary_buttons_have_a_visible_edge() {
        for (name, t) in themes() {
            let c = button_colors(ButtonKind::Secondary, WidgetState::Rest, &t);
            assert!(contrast_ratio(c.stroke.unwrap(), t.s2) >= 1.4, "{name}");
            let hover = button_colors(ButtonKind::Secondary, WidgetState::Hover, &t);
            assert!(contrast_ratio(hover.stroke.unwrap(), t.s2) >= 3.0, "{name}");
        }
    }

    #[test]
    fn chip_text_keeps_aa_contrast_on_its_tinted_fill() {
        for (name, t) in themes() {
            for kind in [
                ChipKind::Neutral,
                ChipKind::Outline,
                ChipKind::Accent,
                ChipKind::Success,
                ChipKind::Warning,
                ChipKind::Danger,
                ChipKind::Info,
            ] {
                let c = chip_colors(kind, &t);
                let ratio = contrast_ratio(c.text, c.fill.unwrap_or(t.s2));
                assert!(ratio >= MIN_TEXT_RATIO, "{name} {kind:?} {ratio}");
            }
        }
    }

    #[test]
    fn row_and_button_metrics_follow_the_spec() {
        assert_eq!(row_height(false), 44.0);
        assert_eq!(row_height(true), 56.0);
        assert_eq!(button_width(40.0, false), 64.0);
        assert!(button_width(40.0, true) > button_width(40.0, false));
    }

    fn run_ui(add: impl FnMut(&mut Ui)) -> Vec<egui::epaint::ClippedShape> {
        let ctx = egui::Context::default();
        theme::install_fonts(&ctx);
        theme::apply(&ctx, &UiTokens::derive(&Config::default()));
        let mut add = add;
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    pos2(0.0, 0.0),
                    vec2(800.0, 600.0),
                )),
                ..Default::default()
            },
            |ui| {
                add(ui);
            },
        );
        output.textures_delta.clear();
        output.shapes
    }

    #[test]
    fn every_widget_renders_in_a_live_context() {
        let mut on = true;
        let mut checked = false;
        let mut text = String::from("hello");
        let shapes = run_ui(|ui| {
            for kind in [
                ButtonKind::Primary,
                ButtonKind::Secondary,
                ButtonKind::Ghost,
                ButtonKind::Danger,
            ] {
                let r = button_with_icon(ui, kind, Some(Icon::Plus), "Label");
                assert_eq!(r.rect.height(), metrics::BUTTON_HEIGHT);
            }
            let r = icon_button(ui, Icon::Search, "Search");
            assert_eq!(r.rect.size(), Vec2::splat(28.0));
            let r = toggle(ui, &mut on);
            assert_eq!(r.rect.size(), vec2(30.0, 18.0));
            checkbox(ui, &mut checked, "Option");
            let r = text_input(ui, &mut text, "type");
            assert!(r.rect.height() >= 18.0);
            chip(ui, ChipKind::Warning, "needs you");
            keycaps(ui, &["Ctrl", "Shift", "Y"]);
            status_dot(ui, Rgb { r: 1, g: 2, b: 3 });
            section_label(ui, "General");
            setting_row(ui, "Label", Some("Description"), |ui| {
                toggle(ui, &mut on);
            });
        });
        assert!(shapes.len() > 20);
    }

    #[test]
    fn a_click_flips_toggle_and_checkbox() {
        let ctx = egui::Context::default();
        theme::install_fonts(&ctx);
        theme::apply(&ctx, &UiTokens::derive(&Config::default()));
        let mut on = false;
        let frame = |events: Vec<egui::Event>, on: &mut bool| {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        pos2(0.0, 0.0),
                        vec2(300.0, 200.0),
                    )),
                    events,
                    ..Default::default()
                },
                |ui| {
                    toggle(ui, on);
                },
            );
            output.textures_delta.clear();
        };
        frame(vec![], &mut on);
        let point = pos2(8.0 + 15.0, 8.0 + 9.0);
        let click = |pressed: bool| egui::Event::PointerButton {
            pos: point,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        };
        frame(vec![egui::Event::PointerMoved(point)], &mut on);
        frame(vec![click(true)], &mut on);
        frame(vec![click(false)], &mut on);
        assert!(on);
    }
}
