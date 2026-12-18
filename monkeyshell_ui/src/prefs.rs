use egui::{
    Align, CornerRadius, Frame, Id, Layout, Margin, Rect, RichText, Sense, Stroke, StrokeKind,
    TextEdit, Ui, UiBuilder, pos2, vec2,
};

use crate::fonts;
use crate::i18n::{Lang, tr, tr_in};
use crate::icons::{self, Icon};
use crate::metrics;
use crate::theme::{self, color};
use crate::widgets;

pub const NAV_WIDTH: f32 = 208.0;
pub const NAV_ICON_WIDTH: f32 = 56.0;
pub const NAV_COLLAPSE_BELOW: f32 = 720.0;
pub const PAGE_PAD: f32 = 28.0;
pub const ROW_PAD: f32 = 14.0;
pub const ROW_MIN: f32 = 44.0;
pub const CONTROL_GAP: f32 = 16.0;
pub const SEARCH_ID: &str = "ms-prefs-search";

pub fn nav_width(modal_width: f32) -> f32 {
    if modal_width < NAV_COLLAPSE_BELOW {
        NAV_ICON_WIDTH
    } else {
        NAV_WIDTH
    }
}

pub fn nav_is_compact(modal_width: f32) -> bool {
    modal_width < NAV_COLLAPSE_BELOW
}

pub fn page_content_width(modal_width: f32) -> f32 {
    (modal_width - nav_width(modal_width) - 2.0 * PAGE_PAD).max(240.0)
}

pub fn step_page(current: usize, delta: isize, count: usize) -> usize {
    if count == 0 {
        return 0;
    }
    (current as isize + delta).rem_euclid(count as isize) as usize
}

pub fn fold(text: &str) -> String {
    text.chars()
        .flat_map(char::to_lowercase)
        .map(|c| match c {
            '\u{e1}' | '\u{e0}' | '\u{e4}' | '\u{e2}' => 'a',
            '\u{e9}' | '\u{e8}' | '\u{eb}' | '\u{ea}' => 'e',
            '\u{ed}' | '\u{ec}' | '\u{ef}' | '\u{ee}' => 'i',
            '\u{f3}' | '\u{f2}' | '\u{f6}' | '\u{f4}' => 'o',
            '\u{fa}' | '\u{f9}' | '\u{fc}' | '\u{fb}' => 'u',
            '\u{f1}' => 'n',
            other => other,
        })
        .collect()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SettingEntry {
    pub page: usize,
    pub label: &'static str,
    pub desc: Option<&'static str>,
}

pub fn search_settings(
    lang: Lang,
    entries: &[SettingEntry],
    page_keys: &[&'static str],
    query: &str,
) -> Vec<usize> {
    let terms: Vec<String> = fold(query).split_whitespace().map(str::to_string).collect();
    if terms.is_empty() {
        return Vec::new();
    }
    entries
        .iter()
        .enumerate()
        .filter(|(_, entry)| {
            let mut haystack = fold(tr_in(lang, entry.label));
            if let Some(desc) = entry.desc {
                haystack.push(' ');
                haystack.push_str(&fold(tr_in(lang, desc)));
            }
            if let Some(page) = page_keys.get(entry.page) {
                haystack.push(' ');
                haystack.push_str(&fold(tr_in(lang, page)));
            }
            terms.iter().all(|term| haystack.contains(term))
        })
        .map(|(index, _)| index)
        .collect()
}

pub fn format_hex(rgb: [u8; 3]) -> String {
    format!("#{:02x}{:02x}{:02x}", rgb[0], rgb[1], rgb[2])
}

pub fn parse_hex(text: &str) -> Option<[u8; 3]> {
    let digits = text.trim().trim_start_matches('#');
    if !digits.is_ascii() {
        return None;
    }
    let nibble = |c: char| c.to_digit(16).map(|d| d as u8);
    let chars: Vec<char> = digits.chars().collect();
    match chars.len() {
        6 => {
            let mut out = [0u8; 3];
            for (i, pair) in chars.chunks(2).enumerate() {
                out[i] = nibble(pair[0])? * 16 + nibble(pair[1])?;
            }
            Some(out)
        }
        3 => {
            let mut out = [0u8; 3];
            for (i, c) in chars.iter().enumerate() {
                let n = nibble(*c)?;
                out[i] = n * 16 + n;
            }
            Some(out)
        }
        _ => None,
    }
}

fn is_full_hex(text: &str) -> bool {
    let digits = text.trim().trim_start_matches('#');
    digits.len() == 6 && parse_hex(text).is_some()
}

pub fn search_id() -> Id {
    Id::NULL.with(SEARCH_ID)
}

fn first_row_id(ui: &Ui) -> Id {
    ui.make_persistent_id("ms-prefs-first-row")
}

pub fn page_header(ui: &mut Ui, title: &str, subtitle: &str) {
    let tokens = theme::tokens(ui.ctx());
    ui.add_space(metrics::SPACE_4);
    ui.label(
        RichText::new(title)
            .font(fonts::semibold(metrics::TEXT_DISPLAY))
            .color(color(tokens.text1)),
    );
    ui.add_space(metrics::SPACE_1);
    ui.add(
        egui::Label::new(
            RichText::new(subtitle)
                .font(fonts::body_sized(metrics::TEXT_SMALL))
                .color(color(tokens.text2)),
        )
        .wrap(),
    );
    ui.add_space(metrics::SPACE_2);
}

pub fn group<R>(ui: &mut Ui, title: Option<&str>, add: impl FnOnce(&mut Ui) -> R) -> R {
    let tokens = theme::tokens(ui.ctx());
    ui.add_space(metrics::SPACE_4);
    if let Some(title) = title {
        widgets::section_label(ui, title);
        ui.add_space(6.0);
    }
    let width = ui.available_width();
    let first = first_row_id(ui);
    let frame = Frame::new()
        .fill(color(tokens.s1))
        .stroke(Stroke::new(1.0, color(tokens.line)))
        .corner_radius(CornerRadius::same(metrics::RADIUS_POPOVER))
        .inner_margin(Margin::ZERO);
    frame
        .show(ui, |ui| {
            ui.set_width(width - 2.0);
            ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
            ui.data_mut(|d| d.insert_temp(first, true));
            add(ui)
        })
        .inner
}

pub fn row<R>(
    ui: &mut Ui,
    label: &str,
    desc: Option<&str>,
    control_width: f32,
    add_control: impl FnOnce(&mut Ui) -> R,
) -> R {
    let tokens = theme::tokens(ui.ctx());
    let total = ui.available_width();
    let control_width = control_width.min(total - 2.0 * ROW_PAD - 120.0).max(24.0);
    let label_width = (total - 2.0 * ROW_PAD - control_width - CONTROL_GAP).max(80.0);
    let label_galley = ui.painter().layout(
        label.to_string(),
        fonts::body_sized(metrics::TEXT_HEADING),
        color(tokens.text1),
        label_width,
    );
    let desc_galley = desc.map(|d| {
        ui.painter().layout(
            d.to_string(),
            fonts::body_sized(metrics::TEXT_SMALL),
            color(tokens.text2),
            label_width,
        )
    });
    let text_height = label_galley.size().y + desc_galley.as_ref().map_or(0.0, |g| g.size().y + 2.0);
    let height = (text_height + 20.0).max(ROW_MIN);
    let (rect, _) = ui.allocate_exact_size(vec2(total, height), Sense::hover());
    let first = first_row_id(ui);
    let is_first = ui.data_mut(|d| d.remove_temp::<bool>(first)).unwrap_or(false);
    if !is_first {
        ui.painter()
            .hline(rect.x_range(), rect.top(), Stroke::new(1.0, color(tokens.line)));
    }
    let mut y = rect.center().y - text_height / 2.0;
    let label_pos = pos2(rect.left() + ROW_PAD, y);
    y += label_galley.size().y + 2.0;
    ui.painter().galley(label_pos, label_galley, color(tokens.text1));
    if let Some(galley) = desc_galley {
        ui.painter()
            .galley(pos2(rect.left() + ROW_PAD, y), galley, color(tokens.text2));
    }
    let control_rect = Rect::from_min_max(
        pos2(rect.right() - ROW_PAD - control_width, rect.top()),
        pos2(rect.right() - ROW_PAD, rect.bottom()),
    );
    let mut child = ui.new_child(
        UiBuilder::new()
            .max_rect(control_rect)
            .layout(Layout::right_to_left(Align::Center)),
    );
    child.spacing_mut().item_spacing.x = metrics::SPACE_2;
    add_control(&mut child)
}

pub fn hint_text(ui: &Ui, text: &str) -> RichText {
    let tokens = theme::tokens(ui.ctx());
    RichText::new(text).color(color(tokens.text3))
}

pub fn note(ui: &mut Ui, text: &str) {
    let tokens = theme::tokens(ui.ctx());
    ui.add_space(metrics::SPACE_2);
    ui.add(
        egui::Label::new(
            RichText::new(text)
                .font(fonts::body_sized(metrics::TEXT_SMALL))
                .color(color(tokens.text2)),
        )
        .wrap(),
    );
}

pub fn warn_banner(ui: &mut Ui, text: &str) {
    let tokens = theme::tokens(ui.ctx());
    banner(ui, Icon::Warn, tokens.warning, text);
}

pub fn info_banner(ui: &mut Ui, text: &str) {
    let tokens = theme::tokens(ui.ctx());
    banner(ui, Icon::Info, tokens.accent_text, text);
}

pub fn banner(ui: &mut Ui, icon: Icon, tint: monkeyshell_vt::Rgb, text: &str) {
    let tokens = theme::tokens(ui.ctx());
    let fill = crate::tokens::tinted_fill(tokens.s2, tint, 0.14, tint);
    ui.add_space(metrics::SPACE_3);
    Frame::new()
        .fill(color(fill))
        .stroke(Stroke::new(1.0, color(tint).gamma_multiply(0.5)))
        .corner_radius(CornerRadius::same(metrics::RADIUS_CONTROL))
        .inner_margin(Margin::symmetric(12, 10))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = metrics::SPACE_2;
                let (rect, _) = ui.allocate_exact_size(vec2(16.0, 16.0), Sense::hover());
                icons::paint_in(ui.painter(), rect, icon, color(tint));
                ui.add(
                    egui::Label::new(
                        RichText::new(text)
                            .font(fonts::body_sized(metrics::TEXT_SMALL))
                            .color(color(tokens.text1)),
                    )
                    .wrap(),
                );
            });
        });
}

pub fn switch_row(ui: &mut Ui, label: &str, desc: Option<&str>, value: &mut bool) -> bool {
    row(ui, label, desc, metrics::SWITCH_WIDTH, |ui| widgets::toggle(ui, value).changed())
}

pub fn select_row<T: PartialEq + Copy>(
    ui: &mut Ui,
    label: &str,
    desc: Option<&str>,
    id: &str,
    value: &mut T,
    options: &[(T, String)],
    width: f32,
) -> bool {
    row(ui, label, desc, width, |ui| select(ui, id, value, options, width))
}

pub fn select<T: PartialEq + Copy>(
    ui: &mut Ui,
    id: &str,
    value: &mut T,
    options: &[(T, String)],
    width: f32,
) -> bool {
    let current = options
        .iter()
        .find(|(v, _)| v == value)
        .map(|(_, text)| text.clone())
        .unwrap_or_default();
    let mut changed = false;
    egui::ComboBox::from_id_salt(id)
        .selected_text(current)
        .width(width - 28.0)
        .show_ui(ui, |ui| {
            for (candidate, text) in options {
                if ui.selectable_label(*value == *candidate, text).clicked() && *value != *candidate {
                    *value = *candidate;
                    changed = true;
                }
            }
        });
    changed
}

pub fn text_row(
    ui: &mut Ui,
    label: &str,
    desc: Option<&str>,
    value: &mut String,
    hint: &str,
    width: f32,
) -> bool {
    row(ui, label, desc, width, |ui| {
        let tokens = theme::tokens(ui.ctx());
        let edit = TextEdit::singleline(value)
            .hint_text(RichText::new(hint).color(color(tokens.text3)))
            .desired_width(width)
            .margin(Margin::symmetric(8, 5));
        ui.add(edit).changed()
    })
}

pub fn slider_row(
    ui: &mut Ui,
    label: &str,
    desc: Option<&str>,
    value: &mut f32,
    range: std::ops::RangeInclusive<f32>,
    decimals: usize,
    suffix: &str,
) -> bool {
    let width = 252.0;
    row(ui, label, desc, width, |ui| {
        let tokens = theme::tokens(ui.ctx());
        ui.allocate_ui_with_layout(vec2(width, 28.0), Layout::left_to_right(Align::Center), |ui| {
            let visuals = ui.visuals_mut();
            visuals.widgets.inactive.bg_fill = color(tokens.s4);
            visuals.widgets.hovered.bg_fill = color(tokens.line3);
            visuals.widgets.active.bg_fill = color(tokens.line3);
            visuals.handle_shape = egui::style::HandleShape::Circle;
            ui.spacing_mut().slider_width = width - 84.0;
            ui.add(
                egui::Slider::new(value, range)
                    .trailing_fill(true)
                    .fixed_decimals(decimals)
                    .suffix(suffix),
            )
            .changed()
        })
        .inner
    })
}

pub fn stepper_row(
    ui: &mut Ui,
    label: &str,
    desc: Option<&str>,
    value: &mut u32,
    range: std::ops::RangeInclusive<u32>,
    speed: f32,
    suffix: &str,
) -> bool {
    row(ui, label, desc, 110.0, |ui| {
        ui.add(egui::DragValue::new(value).range(range).speed(speed).suffix(suffix))
            .changed()
    })
}

pub fn hex_field(ui: &mut Ui, id_salt: &str, value: &mut [u8; 3]) -> bool {
    let tokens = theme::tokens(ui.ctx());
    let id = ui.make_persistent_id(("ms-hex", id_salt));
    let focused = ui.memory(|m| m.has_focus(id));
    let mut text = if focused {
        ui.data(|d| d.get_temp::<String>(id)).unwrap_or_else(|| format_hex(*value))
    } else {
        format_hex(*value)
    };
    let response = ui.add(
        TextEdit::singleline(&mut text)
            .id(id)
            .font(egui::FontId::monospace(12.5))
            .text_color(color(tokens.text1))
            .desired_width(70.0)
            .char_limit(9)
            .margin(Margin::symmetric(8, 5)),
    );
    let mut changed = false;
    if response.changed()
        && is_full_hex(&text)
        && let Some(parsed) = parse_hex(&text)
    {
        changed = parsed != *value;
        *value = parsed;
    }
    if response.lost_focus()
        && let Some(parsed) = parse_hex(&text)
    {
        changed |= parsed != *value;
        *value = parsed;
    }
    if response.has_focus() {
        ui.data_mut(|d| d.insert_temp(id, text));
    } else {
        ui.data_mut(|d| d.remove_temp::<String>(id));
    }
    changed
}

pub fn swatch(ui: &mut Ui, id_salt: &str, value: &mut [u8; 3], size: f32, tooltip: &str) -> bool {
    let tokens = theme::tokens(ui.ctx());
    let (rect, response) = ui.allocate_exact_size(vec2(size, size), Sense::click());
    let fill = egui::Color32::from_rgb(value[0], value[1], value[2]);
    let center = rect.center();
    let radius = size / 2.0;
    ui.painter().circle_filled(center, radius - 1.0, fill);
    let ring = if response.hovered() || response.has_focus() {
        color(tokens.text2)
    } else {
        color(tokens.line3)
    };
    ui.painter()
        .circle_stroke(center, radius - 0.5, Stroke::new(1.0, ring));
    if response.has_focus() {
        widgets::focus_ring(ui, rect, 255);
    }
    let response = response.on_hover_text(format!("{tooltip}  {}", format_hex(*value)));
    let mut changed = false;
    egui::Popup::menu(&response)
        .id(ui.make_persistent_id(("ms-swatch-popup", id_salt)))
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .show(|ui| {
            ui.spacing_mut().slider_width = 240.0;
            let mut c = fill;
            if egui::color_picker::color_picker_color32(ui, &mut c, egui::color_picker::Alpha::Opaque) {
                *value = [c.r(), c.g(), c.b()];
                changed = true;
            }
        });
    changed
}

pub fn color_row(ui: &mut Ui, label: &str, desc: Option<&str>, id: &str, value: &mut [u8; 3]) -> bool {
    row(ui, label, desc, 118.0, |ui| {
        let mut changed = swatch(ui, id, value, 24.0, label);
        changed |= hex_field(ui, id, value);
        changed
    })
}

pub fn optional_color_row(
    ui: &mut Ui,
    label: &str,
    desc: Option<&str>,
    id: &str,
    value: &mut Option<[u8; 3]>,
    fallback: [u8; 3],
) -> bool {
    row(ui, label, desc, 160.0, |ui| {
        let mut enabled = value.is_some();
        let mut changed = false;
        if widgets::toggle(ui, &mut enabled).changed() {
            *value = enabled.then_some(fallback);
            changed = true;
        }
        if let Some(rgb) = value {
            changed |= swatch(ui, id, rgb, 24.0, label);
            changed |= hex_field(ui, id, rgb);
        }
        changed
    })
}

pub fn palette_row(
    ui: &mut Ui,
    label: &str,
    id: &str,
    colors: &mut [[u8; 3]],
    names: &[&str],
) -> bool {
    let mut changed = false;
    row(ui, label, None, 8.0 * 24.0 + 7.0 * 8.0, |ui| {
        for (index, rgb) in colors.iter_mut().enumerate().rev() {
            let name = names.get(index).copied().unwrap_or("");
            changed |= swatch(ui, &format!("{id}{index}"), rgb, 24.0, name);
        }
    });
    changed
}

pub fn nav_item(
    ui: &mut Ui,
    icon: Icon,
    label: &str,
    selected: bool,
    width: f32,
    compact: bool,
) -> egui::Response {
    let tokens = theme::tokens(ui.ctx());
    let (rect, response) = ui.allocate_exact_size(vec2(width, 32.0), Sense::click());
    let radius = CornerRadius::same(metrics::RADIUS_CONTROL);
    if selected {
        ui.painter().rect_filled(rect, radius, color(tokens.accent_soft));
    } else if response.hovered() {
        ui.painter().rect_filled(rect, radius, color(tokens.s3));
    }
    let tint = if selected {
        color(tokens.accent_text)
    } else if response.hovered() {
        color(tokens.text1)
    } else {
        color(tokens.text2)
    };
    let icon_x = if compact { rect.center().x } else { rect.left() + 20.0 };
    icons::paint_in(
        ui.painter(),
        Rect::from_center_size(pos2(icon_x, rect.center().y), vec2(metrics::ICON, metrics::ICON)),
        icon,
        tint,
    );
    if !compact {
        let text_color = if selected { color(tokens.text1) } else { tint };
        let font = if selected { fonts::medium(metrics::TEXT_BODY) } else { fonts::body_sized(metrics::TEXT_BODY) };
        ui.painter().text(
            pos2(rect.left() + 38.0, rect.center().y),
            egui::Align2::LEFT_CENTER,
            label,
            font,
            text_color,
        );
    }
    if response.has_focus() {
        widgets::focus_ring(ui, rect, metrics::RADIUS_CONTROL);
    }
    if compact { response.on_hover_text(label) } else { response }
}

pub fn search_field(ui: &mut Ui, query: &mut String, request_focus: bool, width: f32) -> egui::Response {
    let tokens = theme::tokens(ui.ctx());
    let id = search_id();
    let (rect, _) = ui.allocate_exact_size(vec2(width, 30.0), Sense::hover());
    let focused = ui.memory(|m| m.has_focus(id));
    let radius = CornerRadius::same(metrics::RADIUS_CONTROL);
    ui.painter().rect_filled(rect, radius, color(tokens.bg));
    let edge = if focused { color(tokens.accent) } else { color(tokens.line2) };
    ui.painter()
        .rect_stroke(rect, radius, Stroke::new(if focused { 1.5 } else { 1.0 }, edge), StrokeKind::Inside);
    icons::paint_in(
        ui.painter(),
        Rect::from_center_size(pos2(rect.left() + 16.0, rect.center().y), vec2(14.0, 14.0)),
        Icon::Search,
        color(tokens.text3),
    );
    let mut child = ui.new_child(
        UiBuilder::new()
            .max_rect(Rect::from_min_max(
                pos2(rect.left() + 30.0, rect.top()),
                pos2(rect.right() - 8.0, rect.bottom()),
            ))
            .layout(Layout::left_to_right(Align::Center)),
    );
    let response = child.add(
        TextEdit::singleline(query)
            .id(id)
            .frame(Frame::NONE)
            .font(fonts::body_sized(metrics::TEXT_BODY))
            .min_size(vec2(0.0, 26.0))
            .align(egui::Align2::LEFT_CENTER)
            .hint_text(RichText::new(tr("prefs.search")).color(color(tokens.text3)))
            .desired_width(rect.width() - 38.0),
    );
    if request_focus {
        response.request_focus();
    }
    response
}

pub fn result_row(
    ui: &mut Ui,
    page: &str,
    label: &str,
    desc: Option<&str>,
    selected: bool,
) -> egui::Response {
    let tokens = theme::tokens(ui.ctx());
    let width = ui.available_width();
    let page_galley = ui.painter().layout_no_wrap(
        page.to_string(),
        fonts::medium(11.5),
        color(tokens.text2),
    );
    let page_w = page_galley.size().x + 14.0;
    let text_w = (width - 2.0 * ROW_PAD - page_w - 12.0).max(40.0);
    let label_text = crate::modal::truncate_to_width(ui, label, fonts::medium(metrics::TEXT_HEADING), text_w);
    let desc_text = desc.map(|d| {
        crate::modal::truncate_to_width(ui, d, fonts::body_sized(metrics::TEXT_SMALL), text_w)
    });
    let height = if desc_text.is_some() { 52.0 } else { 40.0 };
    let (rect, response) = ui.allocate_exact_size(vec2(width, height), Sense::click());
    let radius = CornerRadius::same(metrics::RADIUS_CONTROL);
    if selected {
        ui.painter().rect_filled(rect, radius, color(tokens.accent_soft));
    } else if response.hovered() {
        ui.painter().rect_filled(rect, radius, color(tokens.s3));
    }
    let top = if desc_text.is_some() { rect.top() + 10.0 } else { rect.center().y - 9.0 };
    ui.painter().text(
        pos2(rect.left() + ROW_PAD, top),
        egui::Align2::LEFT_TOP,
        label_text,
        fonts::medium(metrics::TEXT_HEADING),
        color(tokens.text1),
    );
    if let Some(desc) = desc_text {
        ui.painter().text(
            pos2(rect.left() + ROW_PAD, top + 19.0),
            egui::Align2::LEFT_TOP,
            desc,
            fonts::body_sized(metrics::TEXT_SMALL),
            color(tokens.text2),
        );
    }
    let chip = Rect::from_center_size(
        pos2(rect.right() - ROW_PAD - page_w / 2.0, rect.center().y),
        vec2(page_w, metrics::CHIP_HEIGHT),
    );
    ui.painter().rect_filled(chip, CornerRadius::same(metrics::RADIUS_CHIP), color(tokens.s3));
    ui.painter().galley(
        pos2(chip.center().x - page_galley.size().x / 2.0, chip.center().y - page_galley.size().y / 2.0),
        page_galley,
        color(tokens.text2),
    );
    response
}

pub fn shortcut_button(
    ui: &mut Ui,
    keys: &[String],
    capturing: bool,
    placeholder: &str,
    max_width: f32,
) -> egui::Response {
    let tokens = theme::tokens(ui.ctx());
    let mut caps: Vec<(String, f32)> = Vec::new();
    let font = fonts::medium(metrics::TEXT_MICRO);
    for key in keys {
        let galley = ui
            .painter()
            .layout_no_wrap(key.clone(), font.clone(), color(tokens.text2));
        caps.push((key.clone(), (galley.size().x + metrics::SPACE_2 * 1.5).max(metrics::KEYCAP_HEIGHT)));
    }
    let placeholder_galley = ui.painter().layout_no_wrap(
        placeholder.to_string(),
        fonts::body_sized(metrics::TEXT_CAPTION),
        color(tokens.accent_text),
    );
    let content_w = if capturing {
        placeholder_galley.size().x
    } else {
        caps.iter().map(|(_, w)| *w).sum::<f32>() + 4.0 * caps.len().saturating_sub(1) as f32
    };
    let width = (content_w + 20.0).clamp(64.0, max_width);
    let (rect, response) = ui.allocate_exact_size(vec2(width, 28.0), Sense::click());
    let radius = CornerRadius::same(metrics::RADIUS_CONTROL);
    if capturing {
        ui.painter().rect_filled(rect, radius, color(tokens.accent_soft));
        ui.painter().rect_stroke(rect, radius, Stroke::new(1.5, color(tokens.accent)), StrokeKind::Inside);
        ui.painter().galley(
            pos2(rect.center().x - placeholder_galley.size().x / 2.0, rect.center().y - placeholder_galley.size().y / 2.0),
            placeholder_galley,
            color(tokens.accent_text),
        );
        return response;
    }
    if response.hovered() {
        ui.painter().rect_filled(rect, radius, color(tokens.s3));
    }
    if response.has_focus() {
        widgets::focus_ring(ui, rect, metrics::RADIUS_CONTROL);
    }
    let mut x = rect.right() - 10.0 - content_w;
    for (key, w) in caps {
        let cap = Rect::from_min_size(pos2(x, rect.center().y - metrics::KEYCAP_HEIGHT / 2.0), vec2(w, metrics::KEYCAP_HEIGHT));
        let cap_radius = CornerRadius::same(metrics::RADIUS_CHIP);
        ui.painter().rect_filled(cap, cap_radius, color(tokens.s3));
        ui.painter().rect_stroke(cap, cap_radius, Stroke::new(1.0, color(tokens.line2)), StrokeKind::Inside);
        let galley = ui.painter().layout_no_wrap(key, font.clone(), color(tokens.text2));
        ui.painter().galley(
            pos2(cap.center().x - galley.size().x / 2.0, cap.center().y - galley.size().y / 2.0),
            galley,
            color(tokens.text2),
        );
        x += w + 4.0;
    }
    response
}

pub fn drop_zone<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    let tokens = theme::tokens(ui.ctx());
    let width = ui.available_width();
    let frame = Frame::new()
        .fill(color(tokens.s1))
        .corner_radius(CornerRadius::same(metrics::RADIUS_POPOVER))
        .inner_margin(Margin::symmetric(16, 14));
    let out = frame.show(ui, |ui| {
        ui.set_width(width - 32.0);
        add(ui)
    });
    let rect = out.response.rect.shrink(0.5);
    let stroke = Stroke::new(1.0, color(tokens.line3));
    let corners = [rect.left_top(), rect.right_top(), rect.right_bottom(), rect.left_bottom(), rect.left_top()];
    for pair in corners.windows(2) {
        ui.painter()
            .extend(egui::Shape::dashed_line(&[pair[0], pair[1]], stroke, 5.0, 4.0));
    }
    out.inner
}

#[cfg(test)]
mod tests {
    use super::*;

    const ENTRIES: [SettingEntry; 4] = [
        SettingEntry { page: 0, label: "prefs.font_size", desc: None },
        SettingEntry { page: 1, label: "prefs.bell", desc: None },
        SettingEntry { page: 2, label: "prefs.shell", desc: Some("prefs.empty_shell_then_bin_sh") },
        SettingEntry { page: 1, label: "prefs.copy_and_paste", desc: None },
    ];
    const PAGES: [&str; 3] = ["section.global", "section.terminal", "section.features"];

    #[test]
    fn page_stepping_wraps_in_both_directions() {
        assert_eq!(step_page(0, -1, 10), 9);
        assert_eq!(step_page(9, 1, 10), 0);
        assert_eq!(step_page(3, 2, 10), 5);
        assert_eq!(step_page(3, -13, 10), 0);
        assert_eq!(step_page(0, 1, 0), 0);
    }

    #[test]
    fn the_nav_collapses_below_720_and_the_content_width_stays_positive() {
        assert_eq!(nav_width(776.0), NAV_WIDTH);
        assert_eq!(nav_width(700.0), NAV_ICON_WIDTH);
        assert!(nav_is_compact(640.0));
        assert!(page_content_width(776.0) >= 500.0);
        assert!(page_content_width(100.0) >= 240.0);
        assert_eq!(page_content_width(840.0), 840.0 - 208.0 - 56.0);
    }

    #[test]
    fn folding_removes_case_and_spanish_accents() {
        assert_eq!(fold("Tama\u{f1}o De FUENTE"), "tamano de fuente");
        assert_eq!(fold("\u{c1}rbol Cursor"), "arbol cursor");
        assert_eq!(fold(""), "");
    }

    #[test]
    fn search_finds_rows_by_label_in_english() {
        let hits = search_settings(Lang::En, &ENTRIES, &PAGES, "font");
        assert_eq!(hits, vec![0]);
        let hits = search_settings(Lang::En, &ENTRIES, &PAGES, "BELL");
        assert_eq!(hits, vec![1]);
    }

    #[test]
    fn search_finds_rows_by_label_in_spanish_without_accents() {
        let hits = search_settings(Lang::Es, &ENTRIES, &PAGES, "tamano");
        assert_eq!(hits, vec![0]);
        let hits = search_settings(Lang::Es, &ENTRIES, &PAGES, "campana");
        assert_eq!(hits, vec![1]);
        let hits = search_settings(Lang::Es, &ENTRIES, &PAGES, "copiar");
        assert!(hits.contains(&3));
    }

    #[test]
    fn search_also_matches_the_description_and_the_page_name() {
        let hits = search_settings(Lang::En, &ENTRIES, &PAGES, "bin/sh");
        assert_eq!(hits, vec![2]);
        let hits = search_settings(Lang::En, &ENTRIES, &PAGES, "terminal");
        assert_eq!(hits, vec![1, 3]);
        let hits = search_settings(Lang::Es, &ENTRIES, &PAGES, "funciones");
        assert_eq!(hits, vec![2]);
    }

    #[test]
    fn every_term_must_match_and_blank_queries_match_nothing() {
        assert!(search_settings(Lang::En, &ENTRIES, &PAGES, "font bell").is_empty());
        assert_eq!(search_settings(Lang::En, &ENTRIES, &PAGES, "copy paste"), vec![3]);
        assert!(search_settings(Lang::En, &ENTRIES, &PAGES, "   ").is_empty());
        assert!(search_settings(Lang::En, &ENTRIES, &PAGES, "").is_empty());
        assert!(search_settings(Lang::En, &ENTRIES, &PAGES, "zzzzzz").is_empty());
    }

    #[test]
    fn hex_formats_lowercase_with_a_hash() {
        assert_eq!(format_hex([0, 255, 16]), "#00ff10");
    }

    #[test]
    fn hex_parsing_accepts_common_spellings_and_never_panics() {
        assert_eq!(parse_hex("#00ff10"), Some([0, 255, 16]));
        assert_eq!(parse_hex("00FF10"), Some([0, 255, 16]));
        assert_eq!(parse_hex("  #abc "), Some([0xaa, 0xbb, 0xcc]));
        assert_eq!(parse_hex(""), None);
        assert_eq!(parse_hex("#"), None);
        assert_eq!(parse_hex("#12345"), None);
        assert_eq!(parse_hex("#1234567"), None);
        assert_eq!(parse_hex("#gg0000"), None);
        assert_eq!(parse_hex("#\u{e9}\u{e9}\u{e9}"), None);
        assert_eq!(parse_hex("\u{1f600}\u{1f600}\u{1f600}"), None);
        assert_eq!(parse_hex("#+1+2+3"), None);
    }

    #[test]
    fn live_editing_only_applies_complete_six_digit_values() {
        assert!(is_full_hex("#a1b2c3"));
        assert!(!is_full_hex("#abc"));
        assert!(!is_full_hex("#a1b2c"));
        assert!(!is_full_hex("#zzzzzz"));
    }
}
