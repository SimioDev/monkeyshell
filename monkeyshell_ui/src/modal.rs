use egui::{
    Align, CornerRadius, Id, Layout, Margin, Rect, RichText, Sense, Stroke, Ui, UiBuilder, Vec2,
    pos2, vec2,
};

use crate::fonts;
use crate::icons::{self, Icon};
use crate::metrics;
use crate::overlay::{self, Kind, ModalKind, OverlayOutput};
use crate::theme::{self, color};
use crate::widgets;

pub const HEADER_HEIGHT: f32 = 56.0;
pub const FOOTER_HEIGHT: f32 = 34.0;
const INNER_RADIUS: u8 = metrics::RADIUS_DIALOG - 1;

pub struct ModalSize {
    pub outer: Rect,
    pub inner: Vec2,
}

pub fn modal_size(window: Rect, kind: ModalKind) -> ModalSize {
    let outer = overlay::place(Kind::Modal(kind), window, Vec2::ZERO);
    ModalSize {
        outer,
        inner: vec2((outer.width() - 2.0).max(1.0), (outer.height() - 2.0).max(1.0)),
    }
}

pub fn body_height(inner_height: f32, with_header: bool, with_footer: bool) -> f32 {
    let mut height = inner_height;
    if with_header {
        height -= HEADER_HEIGHT + 1.0;
    }
    if with_footer {
        height -= FOOTER_HEIGHT + 1.0;
    }
    height.max(0.0)
}

pub fn show<R>(
    ctx: &egui::Context,
    id: Id,
    kind: ModalKind,
    add_contents: impl FnOnce(&mut Ui, Vec2) -> R,
) -> OverlayOutput<R> {
    let size = modal_size(ctx.content_rect(), kind);
    overlay::show_with_margin(ctx, id, Kind::Modal(kind), Some(Margin::ZERO), |ui| {
        ui.spacing_mut().item_spacing = Vec2::ZERO;
        ui.set_min_size(size.inner);
        ui.set_max_size(size.inner);
        add_contents(ui, size.inner)
    })
}

pub fn hairline(ui: &mut Ui, width: f32) {
    let tokens = theme::tokens(ui.ctx());
    let (rect, _) = ui.allocate_exact_size(vec2(width, 1.0), Sense::hover());
    ui.painter().rect_filled(rect, CornerRadius::ZERO, color(tokens.line));
}

pub fn header(
    ui: &mut Ui,
    width: f32,
    icon: Icon,
    title: &str,
    middle: impl FnOnce(&mut Ui),
    right: impl FnOnce(&mut Ui),
) -> bool {
    let tokens = theme::tokens(ui.ctx());
    let mut closed = false;
    ui.allocate_ui_with_layout(vec2(width, HEADER_HEIGHT), Layout::left_to_right(Align::Center), |ui| {
        ui.spacing_mut().item_spacing.x = metrics::SPACE_2;
        ui.add_space(metrics::SPACE_5 - 4.0);
        let (icon_rect, _) = ui.allocate_exact_size(vec2(18.0, 18.0), Sense::hover());
        icons::paint_in(ui.painter(), icon_rect, icon, color(tokens.text2));
        ui.add_space(2.0);
        ui.label(
            RichText::new(title)
                .font(fonts::semibold(metrics::TEXT_TITLE))
                .color(color(tokens.text1)),
        );
        middle(ui);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = metrics::SPACE_2;
            ui.add_space(metrics::SPACE_3);
            if widgets::icon_button(ui, Icon::X, crate::tr("common.close")).clicked() {
                closed = true;
            }
            right(ui);
        });
    });
    hairline(ui, width);
    closed
}

pub fn footer(ui: &mut Ui, width: f32, add: impl FnOnce(&mut Ui)) {
    let tokens = theme::tokens(ui.ctx());
    hairline(ui, width);
    let (rect, _) = ui.allocate_exact_size(vec2(width, FOOTER_HEIGHT), Sense::hover());
    ui.painter().rect_filled(
        rect,
        CornerRadius { nw: 0, ne: 0, sw: INNER_RADIUS, se: INNER_RADIUS },
        color(tokens.s1),
    );
    let mut child = ui.new_child(
        UiBuilder::new()
            .max_rect(rect.shrink2(vec2(metrics::SPACE_4, 0.0)))
            .layout(Layout::left_to_right(Align::Center)),
    );
    child.spacing_mut().item_spacing.x = metrics::SPACE_1;
    add(&mut child);
}

pub enum KeyCap<'a> {
    Icon(Icon),
    Text(&'a str),
}

pub fn key_hint(ui: &mut Ui, keys: &[KeyCap], label: &str) {
    let tokens = theme::tokens(ui.ctx());
    for key in keys {
        match key {
            KeyCap::Icon(icon) => crate::surfaces::icon_keycap(ui, *icon),
            KeyCap::Text(text) => {
                widgets::keycap(ui, text);
            }
        }
    }
    ui.add_space(2.0);
    ui.label(
        RichText::new(label)
            .font(fonts::body_sized(metrics::TEXT_CAPTION))
            .color(color(tokens.text2)),
    );
    ui.add_space(metrics::SPACE_3);
}

pub fn left_panel(ui: &mut Ui, width: f32, height: f32, add: impl FnOnce(&mut Ui)) -> Rect {
    let tokens = theme::tokens(ui.ctx());
    let (rect, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
    ui.painter().rect_filled(
        rect,
        CornerRadius { nw: 0, ne: 0, sw: INNER_RADIUS, se: 0 },
        color(tokens.s1),
    );
    ui.painter().vline(rect.right(), rect.y_range(), Stroke::new(1.0, color(tokens.line)));
    let mut child = ui.new_child(
        UiBuilder::new()
            .max_rect(Rect::from_min_max(rect.min, pos2(rect.right() - 1.0, rect.bottom())))
            .layout(Layout::top_down(Align::Min)),
    );
    add(&mut child);
    rect
}

pub fn truncate_to_width(ui: &Ui, text: &str, font: egui::FontId, max_width: f32) -> String {
    let width_of = |s: &str| {
        ui.painter()
            .layout_no_wrap(s.to_string(), font.clone(), egui::Color32::WHITE)
            .size()
            .x
    };
    if width_of(text) <= max_width {
        return text.to_string();
    }
    let chars: Vec<char> = text.chars().collect();
    let (mut lo, mut hi) = (0usize, chars.len());
    while lo < hi {
        let mid = (lo + hi).div_ceil(2);
        let candidate: String = chars[..mid].iter().collect::<String>() + "\u{2026}";
        if width_of(&candidate) <= max_width {
            lo = mid;
        } else {
            hi = mid - 1;
        }
    }
    chars[..lo].iter().collect::<String>() + "\u{2026}"
}

#[cfg(test)]
mod tests {
    use super::*;

    fn window(w: f32, h: f32) -> Rect {
        Rect::from_min_size(pos2(0.0, 0.0), vec2(w, h))
    }

    #[test]
    fn the_modal_is_inside_a_small_window_with_room_for_header_and_footer() {
        for kind in [ModalKind::Preferences, ModalKind::Changes, ModalKind::Agents] {
            for (w, h) in [(800.0, 600.0), (640.0, 480.0), (1280.0, 800.0), (1920.0, 1080.0)] {
                let win = window(w, h);
                let size = modal_size(win, kind);
                assert!(win.contains_rect(size.outer), "{kind:?} {w}x{h}");
                assert!(body_height(size.inner.y, true, true) > 100.0, "{kind:?} {w}x{h}");
            }
        }
    }

    #[test]
    fn preferences_keep_their_preferred_size_in_a_roomy_window() {
        let size = modal_size(window(1280.0, 800.0), ModalKind::Preferences);
        assert_eq!(size.outer.size(), vec2(840.0, 620.0));
        let small = modal_size(window(800.0, 600.0), ModalKind::Preferences);
        assert_eq!(small.outer.size(), vec2(776.0, 576.0));
    }

    #[test]
    fn body_height_subtracts_chrome() {
        assert_eq!(body_height(600.0, true, true), 600.0 - 57.0 - 35.0);
        assert_eq!(body_height(600.0, false, false), 600.0);
        assert_eq!(body_height(10.0, true, true), 0.0);
    }
}
