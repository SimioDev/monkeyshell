use crate::overlay::MAX_TOASTS;

pub const MAX_TOAST_ACTIONS: usize = 3;
const ACTION_GAP: f32 = 14.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToastKind {
    Info,
    Success,
    Warning,
    Error,
}

impl ToastKind {
    pub fn duration(self) -> Option<f64> {
        match self {
            ToastKind::Info => Some(4.0),
            ToastKind::Success => Some(6.0),
            ToastKind::Warning => Some(8.0),
            ToastKind::Error => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Toast {
    pub id: u64,
    pub kind: ToastKind,
    pub title: String,
    pub body: Option<String>,
    pub actions: Vec<(String, String)>,
    remaining: Option<f64>,
}

impl Toast {
    pub fn remaining(&self) -> Option<f64> {
        self.remaining
    }
}

#[derive(Debug, Default)]
pub struct ToastQueue {
    toasts: Vec<Toast>,
    next_id: u64,
    last_tick: Option<f64>,
}

impl ToastQueue {
    pub fn new() -> ToastQueue {
        ToastQueue::default()
    }

    pub fn push(
        &mut self,
        now: f64,
        kind: ToastKind,
        title: &str,
        body: Option<&str>,
        action: Option<(&str, &str)>,
    ) -> u64 {
        let actions: Vec<(&str, &str)> = action.into_iter().collect();
        self.push_with_actions(now, kind, title, body, &actions)
    }

    pub fn push_with_actions(
        &mut self,
        now: f64,
        kind: ToastKind,
        title: &str,
        body: Option<&str>,
        actions: &[(&str, &str)],
    ) -> u64 {
        self.next_id += 1;
        let id = self.next_id;
        if self.toasts.is_empty() {
            self.last_tick = Some(now);
        }
        self.toasts.push(Toast {
            id,
            kind,
            title: title.to_string(),
            body: body.filter(|b| !b.trim().is_empty()).map(str::to_string),
            actions: actions
                .iter()
                .take(MAX_TOAST_ACTIONS)
                .map(|(label, tag)| (label.to_string(), tag.to_string()))
                .collect(),
            remaining: kind.duration(),
        });
        while self.toasts.len() > MAX_TOASTS {
            self.toasts.remove(0);
        }
        id
    }

    pub fn pin(&mut self, id: u64) -> bool {
        match self.toasts.iter_mut().find(|toast| toast.id == id) {
            Some(toast) => {
                toast.remaining = None;
                true
            }
            None => false,
        }
    }

    pub fn tick(&mut self, now: f64, hovered: Option<u64>) -> bool {
        let dt = self.last_tick.map_or(0.0, |last| (now - last).max(0.0));
        self.last_tick = Some(now);
        let before = self.toasts.len();
        for toast in &mut self.toasts {
            if hovered == Some(toast.id) {
                continue;
            }
            if let Some(remaining) = toast.remaining.as_mut() {
                *remaining -= dt;
            }
        }
        self.toasts.retain(|toast| toast.remaining.is_none_or(|r| r > 0.0));
        self.toasts.len() != before
    }

    pub fn dismiss(&mut self, id: u64) -> bool {
        let before = self.toasts.len();
        self.toasts.retain(|toast| toast.id != id);
        self.toasts.len() != before
    }

    pub fn clear(&mut self) {
        self.toasts.clear();
    }

    pub fn is_empty(&self) -> bool {
        self.toasts.is_empty()
    }

    pub fn toasts(&self) -> &[Toast] {
        &self.toasts
    }

    pub fn next_expiry_in(&self) -> Option<f64> {
        self.toasts
            .iter()
            .filter_map(Toast::remaining)
            .fold(None, |best: Option<f64>, r| Some(best.map_or(r, |b| b.min(r))))
            .map(|r| r.max(0.0))
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ToastOutput {
    pub dismissed: Vec<u64>,
    pub activated: Vec<(u64, String)>,
    pub hovered: Option<u64>,
}

use egui::{Area, Color32, CornerRadius, Order, Rect, Sense, Stroke, vec2};

use crate::fonts;
use crate::icons::{self, Icon};
use crate::metrics;
use crate::overlay::{self, Elevation};
use crate::theme::{self, color};

fn kind_icon(kind: ToastKind) -> Icon {
    match kind {
        ToastKind::Info => Icon::Info,
        ToastKind::Success => Icon::Check,
        ToastKind::Warning | ToastKind::Error => Icon::Warn,
    }
}

fn kind_color(kind: ToastKind, t: &crate::UiTokens) -> Color32 {
    color(match kind {
        ToastKind::Info => t.info,
        ToastKind::Success => t.success,
        ToastKind::Warning => t.warning,
        ToastKind::Error => t.danger,
    })
}

const ICON_COLUMN: f32 = 28.0;
const PADDING: f32 = 12.0;

fn body_galley_height(ctx: &egui::Context, text: &str, width: f32) -> f32 {
    ctx.fonts_mut(|fonts| {
        fonts
            .layout(
                text.to_string(),
                fonts::body_sized(metrics::TEXT_SMALL),
                Color32::WHITE,
                width,
            )
            .size()
            .y
    })
}

pub fn heights(ctx: &egui::Context, toasts: &[Toast], width: f32) -> Vec<f32> {
    let text_width = width - 2.0 * PADDING - ICON_COLUMN - 22.0;
    toasts
        .iter()
        .map(|toast| {
            let mut height = 2.0 * PADDING + 18.0;
            if let Some(body) = &toast.body {
                height += 2.0 + body_galley_height(ctx, body, text_width);
            }
            if !toast.actions.is_empty() {
                height += 6.0 + 18.0;
            }
            height.max(52.0)
        })
        .collect()
}

pub fn show(ctx: &egui::Context, toasts: &[Toast]) -> ToastOutput {
    let mut output = ToastOutput::default();
    if toasts.is_empty() {
        return output;
    }
    let tokens = theme::tokens(ctx);
    let window = ctx.content_rect();
    let width = if overlay::is_small(window) {
        window.width() - 2.0 * overlay::TOAST_EDGE
    } else {
        overlay::TOAST_WIDTH
    };
    let heights = heights(ctx, toasts, width);
    let rects = overlay::place_toasts(window, &heights);
    for (toast, rect) in toasts.iter().rev().zip(rects.iter()) {
        let rect = *rect;
        let elevation = Elevation::Popover;
        Area::new(egui::Id::unique(("ms-toast", toast.id)))
            .order(Order::Tooltip)
            .fixed_pos(rect.min)
            .constrain_to(window)
            .show(ctx, |ui| {
                ui.set_clip_rect(rect.expand(40.0));
                let (rect, response) = ui.allocate_exact_size(rect.size(), Sense::hover());
                let painter = ui.painter();
                painter.add(
                    egui::epaint::Shadow {
                        offset: elevation.shadow_offset(),
                        blur: elevation.shadow_blur(),
                        spread: 0,
                        color: Color32::from_black_alpha(tokens.shadow_alpha),
                    }
                    .as_shape(rect, CornerRadius::same(elevation.radius())),
                );
                painter.rect(
                    rect,
                    CornerRadius::same(elevation.radius()),
                    color(tokens.s2),
                    Stroke::new(1.0, color(tokens.line2)),
                    egui::StrokeKind::Inside,
                );
                let accent = kind_color(toast.kind, &tokens);
                icons::paint_in(
                    painter,
                    Rect::from_min_size(
                        rect.min + vec2(PADDING, PADDING + 1.0),
                        vec2(metrics::ICON, metrics::ICON),
                    ),
                    kind_icon(toast.kind),
                    accent,
                );
                let text_left = rect.left() + PADDING + ICON_COLUMN;
                let text_width = rect.right() - 34.0 - text_left;
                let title = painter.layout(
                    toast.title.clone(),
                    fonts::medium(metrics::TEXT_BODY),
                    color(tokens.text1),
                    text_width,
                );
                let title_height = title.size().y;
                painter.galley(
                    egui::pos2(text_left, rect.top() + PADDING),
                    title,
                    color(tokens.text1),
                );
                let mut y = rect.top() + PADDING + title_height + 2.0;
                if let Some(body) = &toast.body {
                    let galley = painter.layout(
                        body.clone(),
                        fonts::body_sized(metrics::TEXT_SMALL),
                        color(tokens.text2),
                        text_width,
                    );
                    let h = galley.size().y;
                    painter.galley(egui::pos2(text_left, y), galley, color(tokens.text2));
                    y += h + 6.0;
                }
                let mut action_x = text_left;
                for (index, (label, tag)) in toast.actions.iter().enumerate() {
                    let galley = painter.layout_no_wrap(
                        label.clone(),
                        fonts::medium(metrics::TEXT_SMALL),
                        color(tokens.accent_text),
                    );
                    let action_rect = Rect::from_min_size(
                        egui::pos2(action_x, y),
                        vec2(galley.size().x, 18.0),
                    );
                    action_x += galley.size().x + ACTION_GAP;
                    let action = ui.interact(
                        action_rect,
                        egui::Id::unique(("ms-toast-action", toast.id, index)),
                        Sense::click(),
                    );
                    let ink = if action.hovered() {
                        color(tokens.text1)
                    } else {
                        color(tokens.accent_text)
                    };
                    ui.painter().galley(action_rect.min, galley, ink);
                    if action.hovered() {
                        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                    }
                    if action.clicked() {
                        output.activated.push((toast.id, tag.clone()));
                    }
                }
                let close_rect = Rect::from_min_size(
                    egui::pos2(rect.right() - 28.0, rect.top() + 6.0),
                    vec2(22.0, 22.0),
                );
                let close = ui.interact(
                    close_rect,
                    egui::Id::unique(("ms-toast-close", toast.id)),
                    Sense::click(),
                );
                if close.hovered() {
                    ui.painter().rect_filled(
                        close_rect,
                        CornerRadius::same(metrics::RADIUS_CONTROL),
                        color(tokens.s3),
                    );
                }
                icons::paint_in(
                    ui.painter(),
                    Rect::from_center_size(close_rect.center(), vec2(14.0, 14.0)),
                    Icon::X,
                    if close.hovered() { color(tokens.text1) } else { color(tokens.text3) },
                );
                if close.clicked() {
                    output.dismissed.push(toast.id);
                }
                if response.hovered() || close.hovered() {
                    output.hovered = Some(toast.id);
                }
            });
    }
    output
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pinned_toast_never_expires_until_dismissed() {
        let mut queue = ToastQueue::new();
        let id = queue.push_with_actions(0.0, ToastKind::Info, "ask", None, &[("Yes", "yes"), ("No", "no")]);
        assert!(queue.pin(id));
        queue.tick(1000.0, None);
        assert_eq!(queue.toasts().len(), 1);
        assert_eq!(queue.toasts()[0].remaining(), None);
        assert!(!queue.pin(id + 1));
        assert!(queue.dismiss(id));
        assert!(queue.is_empty());
    }

    #[test]
    fn a_toast_expires_after_its_kind_duration() {
        let mut q = ToastQueue::new();
        q.push(0.0, ToastKind::Info, "done", None, None);
        assert!(!q.tick(3.9, None));
        assert_eq!(q.toasts().len(), 1);
        assert!(q.tick(4.1, None));
        assert!(q.is_empty());
    }

    #[test]
    fn errors_stay_until_dismissed() {
        let mut q = ToastQueue::new();
        let id = q.push(0.0, ToastKind::Error, "Config problem", Some("line 3"), Some(("Reveal file", "reveal")));
        q.tick(600.0, None);
        assert_eq!(q.toasts().len(), 1);
        assert_eq!(q.next_expiry_in(), None);
        assert!(q.dismiss(id));
        assert!(!q.dismiss(id));
    }

    #[test]
    fn a_toast_keeps_its_actions_in_order_up_to_the_cap() {
        let mut q = ToastQueue::new();
        q.push_with_actions(0.0, ToastKind::Warning, "t", None, &[("a", "1"), ("b", "2"), ("c", "3"), ("d", "4")]);
        let tags: Vec<&str> = q.toasts()[0].actions.iter().map(|(_, tag)| tag.as_str()).collect();
        assert_eq!(tags, ["1", "2", "3"]);
        q.push(0.0, ToastKind::Info, "single", None, Some(("x", "y")));
        assert_eq!(q.toasts()[1].actions, vec![("x".to_string(), "y".to_string())]);
    }

    #[test]
    fn at_most_three_are_stacked_and_the_oldest_is_dropped() {
        let mut q = ToastQueue::new();
        let ids: Vec<u64> = (0..5)
            .map(|n| q.push(0.0, ToastKind::Success, &format!("t{n}"), None, None))
            .collect();
        assert_eq!(q.toasts().len(), MAX_TOASTS);
        let kept: Vec<u64> = q.toasts().iter().map(|t| t.id).collect();
        assert_eq!(kept, ids[2..].to_vec());
    }

    #[test]
    fn hovering_pauses_only_the_hovered_toast() {
        let mut q = ToastQueue::new();
        let a = q.push(0.0, ToastKind::Info, "a", None, None);
        let b = q.push(0.0, ToastKind::Info, "b", None, None);
        q.tick(2.0, Some(a));
        q.tick(5.0, Some(a));
        let kept: Vec<u64> = q.toasts().iter().map(|t| t.id).collect();
        assert_eq!(kept, vec![a]);
        assert!(!kept.contains(&b));
        assert!((q.toasts()[0].remaining().unwrap() - 4.0).abs() < 1e-9);
    }

    #[test]
    fn next_expiry_is_the_smallest_remaining_time() {
        let mut q = ToastQueue::new();
        q.push(0.0, ToastKind::Warning, "w", None, None);
        q.push(0.0, ToastKind::Info, "i", None, None);
        assert_eq!(q.next_expiry_in(), Some(4.0));
        q.tick(1.0, None);
        assert_eq!(q.next_expiry_in(), Some(3.0));
    }

    #[test]
    fn empty_bodies_are_dropped_and_time_going_backwards_is_harmless() {
        let mut q = ToastQueue::new();
        q.push(10.0, ToastKind::Info, "t", Some("  "), None);
        assert_eq!(q.toasts()[0].body, None);
        assert!(!q.tick(5.0, None));
        assert_eq!(q.toasts()[0].remaining(), Some(4.0));
    }

    #[test]
    fn the_first_push_after_idle_does_not_inherit_old_elapsed_time() {
        let mut q = ToastQueue::new();
        q.push(0.0, ToastKind::Info, "a", None, None);
        q.tick(5.0, None);
        assert!(q.is_empty());
        q.push(500.0, ToastKind::Info, "b", None, None);
        assert!(!q.tick(501.0, None));
        assert_eq!(q.toasts().len(), 1);
    }
}
