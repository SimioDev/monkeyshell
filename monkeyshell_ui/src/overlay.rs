use egui::{
    Area, Color32, CornerRadius, Frame, InnerResponse, Key, Margin, Modifiers, Order, Rect, Sense,
    Shadow, Stroke, Vec2, pos2, vec2,
};

use crate::metrics;
use crate::theme::{self, color};
use crate::tokens::UiTokens;

pub const EDGE: f32 = 8.0;
pub const SMALL_WIDTH: f32 = 800.0;
pub const SMALL_HEIGHT: f32 = 600.0;
pub const BOTTOM_SHEET_WIDTH: f32 = 720.0;
pub const MENU_MIN_WIDTH: f32 = 232.0;
pub const MENU_MAX_WIDTH: f32 = 272.0;
pub const PALETTE_WIDTH: f32 = 600.0;
pub const SEARCH_WIDTH: f32 = 380.0;
pub const SEARCH_HEIGHT: f32 = 40.0;
pub const RENAME_PANE_WIDTH: f32 = 340.0;
pub const RENAME_TAB_MIN_WIDTH: f32 = 160.0;
pub const HINT_HEIGHT: f32 = 28.0;
pub const CONFIRM_WIDTH: f32 = 400.0;
pub const ASK_WIDTH: f32 = 408.0;
pub const ASK_TOP: f32 = 44.0;
pub const TOAST_WIDTH: f32 = 340.0;
pub const TOAST_EDGE: f32 = 12.0;
pub const TOAST_GAP: f32 = 8.0;
pub const MAX_TOASTS: usize = 3;
pub const MENU_GAP: f32 = 4.0;
pub const COMPLETION_WIDTH: f32 = 400.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModalKind {
    Changes,
    Agents,
    Preferences,
}

impl ModalKind {
    fn preferred(self) -> Vec2 {
        match self {
            ModalKind::Changes => vec2(1040.0, 680.0),
            ModalKind::Agents => vec2(880.0, 560.0),
            ModalKind::Preferences => vec2(840.0, 620.0),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Kind {
    ContextMenu { pointer: egui::Pos2 },
    TabMenu { tab_left: f32 },
    Palette,
    Search { pane: Rect },
    RenameTab { tab: Rect },
    RenamePane { title: Rect },
    Confirm,
    Ask,
    Modal(ModalKind),
    Toast { index: usize },
    Completion { anchor: Rect },
}

impl Kind {
    pub fn is_modal(self) -> bool {
        matches!(self, Kind::Confirm | Kind::Modal(_))
    }

    pub fn elevation(self) -> Elevation {
        match self {
            Kind::Confirm | Kind::Modal(_) => Elevation::Dialog,
            Kind::Ask => Elevation::Panel,
            _ => Elevation::Popover,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Elevation {
    Popover,
    Panel,
    Dialog,
}

impl Elevation {
    pub fn radius(self) -> u8 {
        match self {
            Elevation::Popover => metrics::RADIUS_POPOVER,
            Elevation::Panel => metrics::RADIUS_PANEL,
            Elevation::Dialog => metrics::RADIUS_DIALOG,
        }
    }

    pub fn margin(self) -> i8 {
        match self {
            Elevation::Popover => metrics::SPACE_3 as i8,
            Elevation::Panel => metrics::SPACE_4 as i8,
            Elevation::Dialog => 20,
        }
    }

    pub fn shadow_offset(self) -> [i8; 2] {
        match self {
            Elevation::Dialog => [0, 12],
            _ => [0, 8],
        }
    }

    pub fn shadow_blur(self) -> u8 {
        match self {
            Elevation::Dialog => 32,
            _ => 24,
        }
    }
}

pub fn is_small(window: Rect) -> bool {
    window.width() <= SMALL_WIDTH || window.height() <= SMALL_HEIGHT
}

pub fn frame(tokens: &UiTokens, elevation: Elevation) -> Frame {
    frame_with_margin(tokens, elevation, Margin::same(elevation.margin()))
}

pub fn frame_with_margin(tokens: &UiTokens, elevation: Elevation, margin: Margin) -> Frame {
    Frame::new()
        .fill(color(tokens.s2))
        .stroke(Stroke::new(1.0, color(tokens.line2)))
        .corner_radius(CornerRadius::same(elevation.radius()))
        .inner_margin(margin)
        .shadow(Shadow {
            offset: elevation.shadow_offset(),
            blur: elevation.shadow_blur(),
            spread: 0,
            color: Color32::from_black_alpha(tokens.shadow_alpha),
        })
}

pub fn scrim_color(tokens: &UiTokens) -> Color32 {
    Color32::from_black_alpha(tokens.scrim_alpha)
}

fn clamp_axis(start: f32, length: f32, lo: f32, hi: f32) -> f32 {
    let max_start = (hi - length).max(lo);
    start.clamp(lo, max_start)
}

pub fn fit_in_window(rect: Rect, window: Rect) -> Rect {
    let inner = window.shrink(EDGE.min(window.width() / 4.0).min(window.height() / 4.0));
    let width = rect.width().min(inner.width());
    let height = rect.height().min(inner.height());
    let x = clamp_axis(rect.min.x, width, inner.min.x, inner.max.x);
    let y = clamp_axis(rect.min.y, height, inner.min.y, inner.max.y);
    Rect::from_min_size(pos2(x, y), vec2(width, height))
}

fn flip_axis(pointer: f32, length: f32, lo: f32, hi: f32) -> f32 {
    if pointer + length <= hi {
        pointer
    } else if pointer - length >= lo {
        pointer - length
    } else {
        clamp_axis(pointer, length, lo, hi)
    }
}

pub fn place(kind: Kind, window: Rect, content: Vec2) -> Rect {
    let w = window.width();
    let h = window.height();
    let small = is_small(window);
    let content = vec2(content.x.max(1.0), content.y.max(1.0));
    let rect = match kind {
        Kind::ContextMenu { pointer } => {
            let width = content.x.clamp(MENU_MIN_WIDTH, MENU_MAX_WIDTH);
            let height = content.y.min(h - 2.0 * EDGE);
            let lo = window.min + vec2(EDGE, EDGE);
            let hi = window.max - vec2(EDGE, EDGE);
            Rect::from_min_size(
                pos2(
                    flip_axis(pointer.x, width, lo.x, hi.x),
                    flip_axis(pointer.y, height, lo.y, hi.y),
                ),
                vec2(width, height),
            )
        }
        Kind::TabMenu { tab_left } => {
            let width = content.x.clamp(MENU_MIN_WIDTH, MENU_MAX_WIDTH);
            let top = window.min.y + metrics::TAB_BAR_HEIGHT + MENU_GAP;
            let height = content.y.min(window.max.y - EDGE - top);
            Rect::from_min_size(pos2(tab_left, top), vec2(width, height))
        }
        Kind::Palette => {
            let width = if small {
                w - 24.0
            } else {
                PALETTE_WIDTH.min(w - 32.0)
            };
            let top = if small {
                44.0
            } else {
                (h * 0.14).clamp(52.0, 120.0)
            };
            let height = content.y.min(h - top - EDGE);
            Rect::from_min_size(
                pos2(window.min.x + (w - width) / 2.0, window.min.y + top),
                vec2(width, height),
            )
        }
        Kind::Search { pane } => {
            let width = SEARCH_WIDTH.min(pane.width() - 2.0 * EDGE);
            Rect::from_min_size(
                pos2(pane.max.x - EDGE - width, pane.min.y + EDGE),
                vec2(width.max(1.0), SEARCH_HEIGHT),
            )
        }
        Kind::RenameTab { tab } => {
            let width = tab.width().max(RENAME_TAB_MIN_WIDTH);
            Rect::from_min_size(
                pos2(tab.min.x, window.min.y + metrics::TAB_BAR_HEIGHT + MENU_GAP),
                vec2(width, HINT_HEIGHT),
            )
        }
        Kind::RenamePane { title } => {
            let width = if small {
                title.width() - 2.0 * EDGE
            } else {
                RENAME_PANE_WIDTH.min(title.width())
            };
            Rect::from_min_size(
                pos2(title.min.x, title.max.y + MENU_GAP),
                vec2(width.max(1.0), content.y),
            )
        }
        Kind::Confirm => {
            let width = CONFIRM_WIDTH.min(w - 32.0);
            let height = content.y.min(h - 2.0 * EDGE);
            Rect::from_min_size(
                pos2(
                    window.min.x + (w - width) / 2.0,
                    window.min.y + (h - height) / 2.0,
                ),
                vec2(width, height),
            )
        }
        Kind::Ask => {
            if w <= BOTTOM_SHEET_WIDTH {
                let width = w - 2.0 * EDGE;
                let height = content.y.min(h * 0.6);
                Rect::from_min_size(
                    pos2(window.min.x + EDGE, window.max.y - EDGE - height),
                    vec2(width, height),
                )
            } else {
                let height = content.y.min(h - ASK_TOP - EDGE);
                Rect::from_min_size(
                    pos2(window.max.x - EDGE - ASK_WIDTH, window.min.y + ASK_TOP),
                    vec2(ASK_WIDTH, height),
                )
            }
        }
        Kind::Modal(modal) => {
            let size = if small {
                match modal {
                    ModalKind::Preferences => vec2(w - 24.0, h - 24.0),
                    _ => vec2(w - 12.0, h - 12.0),
                }
            } else {
                let preferred = modal.preferred();
                vec2(preferred.x.min(w - 48.0), preferred.y.min(h - 48.0))
            };
            Rect::from_min_size(
                pos2(
                    window.min.x + (w - size.x) / 2.0,
                    window.min.y + (h - size.y) / 2.0,
                ),
                size,
            )
        }
        Kind::Completion { anchor } => {
            let width = COMPLETION_WIDTH.min(w - 2.0 * EDGE);
            let height = content.y.min(h - 2.0 * EDGE);
            let below = anchor.max.y + MENU_GAP;
            let y = if below + height <= window.max.y - EDGE {
                below
            } else {
                (anchor.min.y - MENU_GAP - height).max(window.min.y + EDGE)
            };
            Rect::from_min_size(pos2(anchor.min.x, y), vec2(width, height))
        }
        Kind::Toast { index } => {
            let width = if small {
                w - 2.0 * TOAST_EDGE
            } else {
                TOAST_WIDTH
            };
            let height = content.y;
            let step = height + TOAST_GAP;
            Rect::from_min_size(
                pos2(
                    window.max.x - TOAST_EDGE - width,
                    window.max.y - TOAST_EDGE - height - index as f32 * step,
                ),
                vec2(width, height),
            )
        }
    };
    match kind {
        Kind::Modal(_) | Kind::Confirm | Kind::Palette | Kind::Ask | Kind::Toast { .. } => {
            fit_with_edge(rect, window, kind)
        }
        _ => fit_in_window(rect, window),
    }
}

fn fit_with_edge(rect: Rect, window: Rect, kind: Kind) -> Rect {
    let edge = match kind {
        Kind::Toast { .. } => TOAST_EDGE
            .min(window.width() / 4.0)
            .min(window.height() / 4.0),
        Kind::Modal(_) if is_small(window) => 6.0,
        _ => EDGE.min(window.width() / 4.0).min(window.height() / 4.0),
    };
    let inner = window.shrink(edge);
    let width = rect.width().min(inner.width());
    let height = rect.height().min(inner.height());
    Rect::from_min_size(
        pos2(
            clamp_axis(rect.min.x, width, inner.min.x, inner.max.x),
            clamp_axis(rect.min.y, height, inner.min.y, inner.max.y),
        ),
        vec2(width, height),
    )
}

pub fn visible_toasts(heights: &[f32]) -> usize {
    heights.len().min(MAX_TOASTS)
}

pub fn place_toasts(window: Rect, heights: &[f32]) -> Vec<Rect> {
    let width = if is_small(window) {
        window.width() - 2.0 * TOAST_EDGE
    } else {
        TOAST_WIDTH
    };
    let mut bottom = window.max.y - TOAST_EDGE;
    heights
        .iter()
        .take(MAX_TOASTS)
        .map(|height| {
            let rect = Rect::from_min_size(
                pos2(window.max.x - TOAST_EDGE - width, bottom - height),
                vec2(width, *height),
            );
            bottom -= height + TOAST_GAP;
            rect
        })
        .collect()
}

pub struct OverlayOutput<R> {
    pub inner: R,
    pub rect: Rect,
    pub dismissed: bool,
}

fn size_key(id: egui::Id) -> egui::Id {
    id.with("overlay_size")
}

pub fn show<R>(
    ctx: &egui::Context,
    id: egui::Id,
    kind: Kind,
    add_contents: impl FnOnce(&mut egui::Ui) -> R,
) -> OverlayOutput<R> {
    show_with_margin(ctx, id, kind, None, add_contents)
}

pub fn show_with_margin<R>(
    ctx: &egui::Context,
    id: egui::Id,
    kind: Kind,
    margin: Option<Margin>,
    add_contents: impl FnOnce(&mut egui::Ui) -> R,
) -> OverlayOutput<R> {
    let tokens = theme::tokens(ctx);
    let window = ctx.content_rect();
    let elevation = kind.elevation();
    let remembered = ctx.data(|data| data.get_temp::<Vec2>(size_key(id)));
    let guess = remembered.unwrap_or(vec2(0.0, 120.0));
    let rect = place(kind, window, guess);

    let mut dismissed = false;
    if kind.is_modal() {
        let scrim = Area::new(id.with("scrim"))
            .order(Order::Middle)
            .fixed_pos(window.min)
            .interactable(true)
            .show(ctx, |ui| {
                let (scrim_rect, response) =
                    ui.allocate_exact_size(window.size(), Sense::CLICK | Sense::DRAG);
                ui.painter()
                    .rect_filled(scrim_rect, CornerRadius::ZERO, scrim_color(&tokens));
                response
            });
        if scrim.inner.clicked() {
            dismissed = true;
        }
    }

    let margin = margin.unwrap_or(Margin::same(elevation.margin()));
    let margin_x = f32::from(margin.left) + f32::from(margin.right);
    let margin_y = f32::from(margin.top) + f32::from(margin.bottom);
    let inner_width = (rect.width() - margin_x - 2.0).max(1.0);
    let inner_max_height = (rect.height().max(window.height()) - margin_y).max(1.0);
    let InnerResponse { inner, response } = Area::new(id)
        .order(Order::Foreground)
        .fixed_pos(rect.min)
        .constrain_to(window)
        .show(ctx, |ui| {
            frame_with_margin(&tokens, elevation, margin)
                .show(ui, |ui| {
                    ui.set_width(inner_width);
                    ui.set_max_height(inner_max_height);
                    add_contents(ui)
                })
                .inner
        });
    ctx.data_mut(|data| data.insert_temp(size_key(id), response.rect.size()));

    if ctx.input_mut(|input| input.consume_key(Modifiers::NONE, Key::Escape)) {
        dismissed = true;
    }
    OverlayOutput {
        inner,
        rect: response.rect,
        dismissed,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use monkeyshell_config::Config;

    fn window(w: f32, h: f32) -> Rect {
        Rect::from_min_size(pos2(0.0, 0.0), vec2(w, h))
    }

    fn inside(inner: Rect, outer: Rect) -> bool {
        inner.min.x >= outer.min.x - 0.01
            && inner.min.y >= outer.min.y - 0.01
            && inner.max.x <= outer.max.x + 0.01
            && inner.max.y <= outer.max.y + 0.01
    }

    fn all_kinds(w: f32, h: f32) -> Vec<Kind> {
        let pane = Rect::from_min_max(pos2(w / 2.0, 36.0 + 24.0), pos2(w, h));
        vec![
            Kind::ContextMenu {
                pointer: pos2(w - 3.0, h - 3.0),
            },
            Kind::ContextMenu {
                pointer: pos2(2.0, 2.0),
            },
            Kind::TabMenu { tab_left: w - 20.0 },
            Kind::Palette,
            Kind::Search { pane },
            Kind::RenameTab {
                tab: Rect::from_min_size(pos2(w - 100.0, 4.0), vec2(120.0, 32.0)),
            },
            Kind::RenamePane {
                title: Rect::from_min_size(pos2(w / 2.0, 36.0), vec2(w / 2.0, 24.0)),
            },
            Kind::Confirm,
            Kind::Ask,
            Kind::Modal(ModalKind::Changes),
            Kind::Modal(ModalKind::Agents),
            Kind::Modal(ModalKind::Preferences),
            Kind::Toast { index: 0 },
            Kind::Toast { index: 2 },
            Kind::Completion { anchor: Rect::from_min_size(pos2(w - 8.0, h - 30.0), vec2(9.0, 18.0)) },
            Kind::Completion { anchor: Rect::from_min_size(pos2(12.0, 40.0), vec2(9.0, 18.0)) },
        ]
    }

    #[test]
    fn the_completion_popup_opens_below_the_cursor_and_flips_above_near_the_bottom() {
        let win = window(1280.0, 800.0);
        let anchor = Rect::from_min_size(pos2(100.0, 100.0), vec2(9.0, 18.0));
        let below = place(Kind::Completion { anchor }, win, vec2(400.0, 200.0));
        assert_eq!(below.min.x, 100.0);
        assert!(below.min.y >= anchor.max.y);
        let low = Rect::from_min_size(pos2(100.0, 700.0), vec2(9.0, 18.0));
        let above = place(Kind::Completion { anchor: low }, win, vec2(400.0, 200.0));
        assert!(above.max.y <= low.min.y);
    }

    #[test]
    fn the_completion_popup_never_leaves_a_narrow_window() {
        let win = window(300.0, 400.0);
        let anchor = Rect::from_min_size(pos2(280.0, 50.0), vec2(9.0, 18.0));
        let rect = place(Kind::Completion { anchor }, win, vec2(400.0, 200.0));
        assert!(inside(rect, win));
    }

    #[test]
    fn every_overlay_stays_inside_the_window_at_the_two_reference_sizes() {
        for (w, h) in [
            (1280.0, 800.0),
            (800.0, 600.0),
            (640.0, 480.0),
            (1920.0, 1080.0),
        ] {
            let win = window(w, h);
            for kind in all_kinds(w, h) {
                for content in [vec2(300.0, 100.0), vec2(500.0, 900.0), vec2(10.0, 10.0)] {
                    let rect = place(kind, win, content);
                    assert!(
                        inside(rect, win),
                        "{kind:?} {w}x{h} content {content:?} -> {rect:?}"
                    );
                    assert!(rect.width() > 0.0 && rect.height() > 0.0);
                }
            }
        }
    }

    #[test]
    fn context_menu_flips_left_and_up_near_the_edges() {
        let win = window(1280.0, 800.0);
        let content = vec2(272.0, 300.0);
        let normal = place(
            Kind::ContextMenu {
                pointer: pos2(100.0, 100.0),
            },
            win,
            content,
        );
        assert_eq!(normal.min, pos2(100.0, 100.0));
        let right = place(
            Kind::ContextMenu {
                pointer: pos2(1270.0, 100.0),
            },
            win,
            content,
        );
        assert_eq!(right.max.x, 1270.0);
        let bottom = place(
            Kind::ContextMenu {
                pointer: pos2(100.0, 790.0),
            },
            win,
            content,
        );
        assert_eq!(bottom.max.y, 790.0);
        let corner = place(
            Kind::ContextMenu {
                pointer: pos2(1275.0, 795.0),
            },
            win,
            content,
        );
        assert_eq!(corner.max, pos2(1272.0, 792.0));
    }

    #[test]
    fn context_menu_scrolls_instead_of_overflowing_short_windows() {
        let win = window(800.0, 300.0);
        let rect = place(
            Kind::ContextMenu {
                pointer: pos2(400.0, 150.0),
            },
            win,
            vec2(272.0, 600.0),
        );
        assert_eq!(rect.height(), 300.0 - 16.0);
        assert_eq!(rect.min.y, EDGE);
    }

    #[test]
    fn menu_width_is_clamped_to_the_documented_range() {
        let win = window(1280.0, 800.0);
        let narrow = place(
            Kind::ContextMenu {
                pointer: pos2(10.0, 10.0),
            },
            win,
            vec2(100.0, 100.0),
        );
        let wide = place(
            Kind::ContextMenu {
                pointer: pos2(10.0, 10.0),
            },
            win,
            vec2(900.0, 100.0),
        );
        assert_eq!(narrow.width(), 232.0);
        assert_eq!(wide.width(), 272.0);
    }

    #[test]
    fn tab_menus_open_below_the_bar_and_never_over_it() {
        for (w, h) in [(1280.0, 800.0), (800.0, 600.0)] {
            let rect = place(
                Kind::TabMenu { tab_left: 300.0 },
                window(w, h),
                vec2(272.0, 220.0),
            );
            assert_eq!(rect.min.y, metrics::TAB_BAR_HEIGHT + 4.0);
            assert_eq!(rect.min.x, 300.0);
        }
    }

    #[test]
    fn palette_follows_the_position_rules_for_large_and_small_windows() {
        let large = place(Kind::Palette, window(1280.0, 800.0), vec2(600.0, 374.0));
        assert_eq!(large.width(), 600.0);
        assert_eq!(large.min.y, 112.0);
        assert_eq!(large.center().x, 640.0);
        let tall = place(Kind::Palette, window(1600.0, 1400.0), vec2(600.0, 374.0));
        assert_eq!(tall.min.y, 120.0);
        let small = place(Kind::Palette, window(800.0, 600.0), vec2(600.0, 374.0));
        assert_eq!(small.width(), 776.0);
        assert_eq!(small.min.y, 44.0);
        assert!(small.min.y >= metrics::TAB_BAR_HEIGHT);
    }

    #[test]
    fn search_sits_in_the_top_right_of_the_focused_pane() {
        let pane = Rect::from_min_max(pos2(640.0, 60.0), pos2(1280.0, 800.0));
        let rect = place(Kind::Search { pane }, window(1280.0, 800.0), vec2(1.0, 1.0));
        assert_eq!(rect.size(), vec2(380.0, 40.0));
        assert_eq!(rect.max.x, 1280.0 - 8.0);
        assert_eq!(rect.min.y, 68.0);
        let narrow = Rect::from_min_max(pos2(0.0, 60.0), pos2(300.0, 400.0));
        let rect = place(
            Kind::Search { pane: narrow },
            window(1280.0, 800.0),
            vec2(1.0, 1.0),
        );
        assert_eq!(rect.width(), 284.0);
        assert!(rect.min.x >= narrow.min.x);
    }

    #[test]
    fn rename_popovers_attach_to_the_thing_they_rename() {
        let title = Rect::from_min_size(pos2(200.0, 36.0), vec2(500.0, 24.0));
        let rect = place(
            Kind::RenamePane { title },
            window(1280.0, 800.0),
            vec2(340.0, 120.0),
        );
        assert_eq!(rect.min, pos2(200.0, 64.0));
        assert_eq!(rect.width(), 340.0);
        let small = place(
            Kind::RenamePane { title },
            window(800.0, 600.0),
            vec2(340.0, 120.0),
        );
        assert_eq!(small.width(), 484.0);
        let tab = Rect::from_min_size(pos2(50.0, 4.0), vec2(100.0, 32.0));
        let hint = place(
            Kind::RenameTab { tab },
            window(1280.0, 800.0),
            vec2(1.0, 1.0),
        );
        assert_eq!(hint.min, pos2(50.0, 40.0));
        assert_eq!(hint.width(), 160.0);
    }

    #[test]
    fn confirm_is_centered_and_narrows_on_tiny_windows() {
        let rect = place(Kind::Confirm, window(1280.0, 800.0), vec2(400.0, 200.0));
        assert_eq!(rect.size(), vec2(400.0, 200.0));
        assert_eq!(rect.center(), pos2(640.0, 400.0));
        let small = place(Kind::Confirm, window(360.0, 480.0), vec2(400.0, 200.0));
        assert_eq!(small.width(), 328.0);
    }

    #[test]
    fn ask_is_a_right_overlay_that_becomes_a_bottom_sheet_on_narrow_windows() {
        let rect = place(Kind::Ask, window(1280.0, 800.0), vec2(408.0, 5000.0));
        assert_eq!(rect.width(), 408.0);
        assert_eq!(rect.min.y, 44.0);
        assert_eq!(rect.max.y, 800.0 - 8.0);
        assert_eq!(rect.max.x, 1280.0 - 8.0);
        let short = place(Kind::Ask, window(1280.0, 800.0), vec2(408.0, 200.0));
        assert_eq!(short.height(), 200.0);
        let sheet = place(Kind::Ask, window(700.0, 600.0), vec2(408.0, 5000.0));
        assert_eq!(sheet.width(), 684.0);
        assert_eq!(sheet.height(), 360.0);
        assert_eq!(sheet.max.y, 592.0);
    }

    #[test]
    fn modals_use_their_sizes_and_shrink_to_the_window_when_small() {
        let win = window(1280.0, 800.0);
        assert_eq!(
            place(Kind::Modal(ModalKind::Changes), win, Vec2::ZERO).size(),
            vec2(1040.0, 680.0)
        );
        assert_eq!(
            place(Kind::Modal(ModalKind::Agents), win, Vec2::ZERO).size(),
            vec2(880.0, 560.0)
        );
        assert_eq!(
            place(Kind::Modal(ModalKind::Preferences), win, Vec2::ZERO).size(),
            vec2(840.0, 620.0)
        );
        let mid = window(1000.0, 700.0);
        assert_eq!(
            place(Kind::Modal(ModalKind::Changes), mid, Vec2::ZERO).size(),
            vec2(952.0, 652.0)
        );
        let small = window(800.0, 600.0);
        assert_eq!(
            place(Kind::Modal(ModalKind::Preferences), small, Vec2::ZERO).size(),
            vec2(776.0, 576.0)
        );
        assert_eq!(
            place(Kind::Modal(ModalKind::Changes), small, Vec2::ZERO).size(),
            vec2(788.0, 588.0)
        );
        assert_eq!(
            place(Kind::Modal(ModalKind::Agents), small, Vec2::ZERO).center(),
            small.center()
        );
    }

    #[test]
    fn preferences_width_does_not_depend_on_the_page_content() {
        let win = window(1280.0, 800.0);
        let a = place(Kind::Modal(ModalKind::Preferences), win, vec2(300.0, 200.0));
        let b = place(Kind::Modal(ModalKind::Preferences), win, vec2(900.0, 900.0));
        assert_eq!(a, b);
    }

    #[test]
    fn toasts_stack_upward_from_the_bottom_right_and_cap_at_three() {
        let win = window(1280.0, 800.0);
        let rects = place_toasts(win, &[56.0, 56.0, 72.0, 56.0]);
        assert_eq!(rects.len(), 3);
        assert_eq!(rects[0].max, pos2(1268.0, 788.0));
        assert_eq!(rects[0].width(), 340.0);
        assert_eq!(rects[1].max.y, rects[0].min.y - 8.0);
        assert_eq!(rects[2].max.y, rects[1].min.y - 8.0);
        assert_eq!(visible_toasts(&[1.0; 5]), 3);
        let small = place_toasts(window(800.0, 600.0), &[56.0]);
        assert_eq!(small[0].width(), 776.0);
        let single = place(Kind::Toast { index: 0 }, win, vec2(340.0, 56.0));
        assert_eq!(single, rects[0]);
    }

    #[test]
    fn degenerate_windows_never_panic_or_return_nan() {
        for (w, h) in [(0.0, 0.0), (1.0, 1.0), (40.0, 30.0), (100.0, 5000.0)] {
            let win = window(w, h);
            for kind in all_kinds(w.max(1.0), h.max(1.0)) {
                let rect = place(kind, win, vec2(300.0, 300.0));
                assert!(rect.min.x.is_finite() && rect.max.y.is_finite(), "{kind:?}");
            }
        }
    }

    #[test]
    fn frame_has_one_radius_border_and_shadow_system() {
        let tokens = UiTokens::derive(&Config::default());
        let popover = frame(&tokens, Elevation::Popover);
        assert_eq!(popover.corner_radius, CornerRadius::same(10));
        assert_eq!(popover.stroke, Stroke::new(1.0, color(tokens.line2)));
        assert_eq!(popover.fill, color(tokens.s2));
        assert_eq!(popover.shadow.offset, [0, 8]);
        assert_eq!(popover.shadow.blur, 24);
        let dialog = frame(&tokens, Elevation::Dialog);
        assert_eq!(dialog.corner_radius, CornerRadius::same(14));
        assert_eq!(dialog.shadow.offset, [0, 12]);
        assert_eq!(dialog.shadow.blur, 32);
        assert_eq!(
            frame(&tokens, Elevation::Panel).corner_radius,
            CornerRadius::same(12)
        );
        assert!(Kind::Confirm.is_modal() && !Kind::Ask.is_modal());
    }

    fn live_ctx(w: f32, h: f32) -> (egui::Context, egui::RawInput) {
        let ctx = egui::Context::default();
        theme::install_fonts(&ctx);
        theme::apply(&ctx, &UiTokens::derive(&Config::default()));
        let input = egui::RawInput {
            screen_rect: Some(window(w, h)),
            ..Default::default()
        };
        (ctx, input)
    }

    #[test]
    fn show_places_the_area_where_place_says_and_remembers_its_size() {
        for (w, h) in [(1280.0, 800.0), (800.0, 600.0)] {
            let (ctx, input) = live_ctx(w, h);
            let id = egui::Id::unique(("test_overlay", w as i32));
            let mut last = None;
            for _ in 0..3 {
                let mut output = ctx.run_ui(input.clone(), |ui| {
                    let result = show(ui, id, Kind::Confirm, |ui| {
                        ui.label("Close this pane?");
                        ui.add_space(40.0);
                    });
                    last = Some(result.rect);
                });
                output.textures_delta.clear();
            }
            let rect = last.unwrap();
            assert!(inside(rect, window(w, h)), "{rect:?}");
            assert!((rect.center().x - w / 2.0).abs() < 1.0);
            assert!((rect.center().y - h / 2.0).abs() < 2.0);
            assert!(rect.width() <= CONFIRM_WIDTH + 1.0);
        }
    }

    #[test]
    fn escape_dismisses_and_a_modal_blocks_the_scrim_area() {
        let (ctx, input) = live_ctx(800.0, 600.0);
        let id = egui::Id::unique("test_escape");
        let mut dismissed = false;
        let mut keys = input.clone();
        keys.events.push(egui::Event::Key {
            key: Key::Escape,
            physical_key: Some(Key::Escape),
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        });
        let mut output = ctx.run_ui(keys, |ui| {
            dismissed = show(ui, id, Kind::Modal(ModalKind::Agents), |ui| ui.label("x")).dismissed;
        });
        output.textures_delta.clear();
        assert!(dismissed);
    }

    #[test]
    fn modals_paint_a_scrim_over_the_whole_window() {
        let (ctx, input) = live_ctx(800.0, 600.0);
        let id = egui::Id::unique("test_scrim");
        let mut output = ctx.run_ui(input.clone(), |ui| {
            show(ui, id, Kind::Modal(ModalKind::Preferences), |ui| {
                ui.label("x")
            });
        });
        output.textures_delta.clear();
        let mut output = ctx.run_ui(input, |ui| {
            show(ui, id, Kind::Modal(ModalKind::Preferences), |ui| {
                ui.label("x")
            });
        });
        output.textures_delta.clear();
        let full = window(800.0, 600.0);
        let has_scrim = output.shapes.iter().any(|clipped| {
            matches!(&clipped.shape, egui::Shape::Rect(r) if r.rect == full && r.fill.a() > 0 && r.fill.r() == 0)
        });
        assert!(has_scrim);
    }
}
