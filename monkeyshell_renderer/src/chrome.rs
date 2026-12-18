use super::*;
use monkeyshell_ui::icons::{self, Icon};
use monkeyshell_ui::tokens::{ThemeInputs, UiTokens};

pub use monkeyshell_ui::icons::Icon as ChromeIcon;

const BASE_CELL_HEIGHT: f32 = 16.0;
const TAB_BAR_HEIGHT_PX: f32 = 36.0;
const TAB_LEAD_PX: f32 = 8.0;
const TAB_GAP_PX: f32 = 2.0;
const TAB_MIN_WIDTH_PX: f32 = 72.0;
const TAB_MAX_WIDTH_PX: f32 = 220.0;
const TAB_CLOSE_HIT_PX: f32 = 28.0;
const PLUS_BUTTON_PX: f32 = 30.0;
const ICON_BUTTON_PX: f32 = 28.0;
const ICON_BUTTON_GAP_PX: f32 = 2.0;
const TOOLBAR_MARGIN_PX: f32 = 8.0;
const MENU_ROW_PX: f32 = 28.0;
pub const MENU_PADDING_PX: f32 = 4.0;
const MENU_EDGE_MARGIN_PX: f32 = 8.0;
const ICON_PRIVATE_BASE: u32 = 0x10F000;

pub fn ui_scale(cell_height: f32) -> f32 {
    if !cell_height.is_finite() || cell_height <= 0.0 {
        return 1.0;
    }
    (cell_height / BASE_CELL_HEIGHT).clamp(1.0, 4.0)
}

pub fn tab_bar_height(cell_height: f32) -> f32 {
    TAB_BAR_HEIGHT_PX * ui_scale(cell_height)
}

pub fn tab_bar_lead(cell_height: f32) -> f32 {
    TAB_LEAD_PX * ui_scale(cell_height)
}

pub fn tab_gap(cell_height: f32) -> f32 {
    TAB_GAP_PX * ui_scale(cell_height)
}

pub fn tab_min_width(cell_height: f32) -> f32 {
    TAB_MIN_WIDTH_PX * ui_scale(cell_height)
}

pub fn tab_max_width(cell_height: f32) -> f32 {
    TAB_MAX_WIDTH_PX * ui_scale(cell_height)
}

pub fn tab_close_hit_width(cell_height: f32) -> f32 {
    TAB_CLOSE_HIT_PX * ui_scale(cell_height)
}

pub fn new_tab_button_width_for(cell_height: f32) -> f32 {
    PLUS_BUTTON_PX * ui_scale(cell_height)
}

pub fn icon_button_size(cell_height: f32) -> f32 {
    ICON_BUTTON_PX * ui_scale(cell_height)
}

pub fn toolbar_width(count: usize, cell_height: f32) -> f32 {
    if count == 0 {
        return 0.0;
    }
    let s = ui_scale(cell_height);
    count as f32 * ICON_BUTTON_PX * s + (count - 1) as f32 * ICON_BUTTON_GAP_PX * s + TOOLBAR_MARGIN_PX * 2.0 * s
}

pub fn toolbar_rects(bar_width: f32, count: usize, cell_height: f32) -> Vec<(f32, f32)> {
    let s = ui_scale(cell_height);
    let button = ICON_BUTTON_PX * s;
    let gap = ICON_BUTTON_GAP_PX * s;
    let right = bar_width - TOOLBAR_MARGIN_PX * s;
    (0..count)
        .map(|i| {
            let from_right = (count - 1 - i) as f32;
            (right - button - from_right * (button + gap), button)
        })
        .collect()
}

pub fn menu_row_height(cell_height: f32) -> f32 {
    MENU_ROW_PX * ui_scale(cell_height)
}

pub fn menu_padding(cell_height: f32) -> f32 {
    MENU_PADDING_PX * ui_scale(cell_height)
}

#[allow(clippy::too_many_arguments)]
pub fn place_popup(
    anchor_x: f32,
    anchor_y: f32,
    width: f32,
    height: f32,
    window_width: f32,
    window_height: f32,
    top_inset: f32,
    flip: bool,
) -> (f32, f32) {
    let margin = MENU_EDGE_MARGIN_PX;
    let max_x = (window_width - width - margin).max(margin);
    let mut x = anchor_x;
    if flip && x + width > window_width - margin {
        x = anchor_x - width;
    }
    let x = x.clamp(margin, max_x);

    let min_y = top_inset.max(margin);
    let max_y = (window_height - height - margin).max(min_y);
    let mut y = anchor_y;
    if flip && y + height > window_height - margin {
        y = anchor_y - height;
    }
    (x, y.clamp(min_y, max_y))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TabHover {
    #[default]
    None,
    Tab(usize),
    TabClose(usize),
    NewTab,
    Toolbar(usize),
}

#[derive(Debug, Clone, Copy)]
pub struct ToolbarIconView<'a> {
    pub icon: Icon,
    pub x: f32,
    pub width: f32,
    pub badge: Option<u32>,
    pub tooltip: &'a str,
    pub shortcut: Option<&'a str>,
}

#[derive(Debug, Clone, Copy)]
pub struct MenuItemView<'a> {
    pub label: &'a str,
    pub icon: Option<Icon>,
    pub shortcut: Option<&'a str>,
    pub disabled: bool,
    pub danger: bool,
}

impl<'a> MenuItemView<'a> {
    pub fn plain(label: &'a str) -> MenuItemView<'a> {
        MenuItemView { label, icon: None, shortcut: None, disabled: false, danger: false }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct ChromeColors {
    pub bg: monkeyshell_vt::Rgb,
    pub s1: monkeyshell_vt::Rgb,
    pub s2: monkeyshell_vt::Rgb,
    pub s3: monkeyshell_vt::Rgb,
    pub s4: monkeyshell_vt::Rgb,
    pub line: monkeyshell_vt::Rgb,
    pub line2: monkeyshell_vt::Rgb,
    pub text1: monkeyshell_vt::Rgb,
    pub text2: monkeyshell_vt::Rgb,
    pub text3: monkeyshell_vt::Rgb,
    pub accent: monkeyshell_vt::Rgb,
    pub accent_text: monkeyshell_vt::Rgb,
    pub accent_soft: monkeyshell_vt::Rgb,
    pub danger: monkeyshell_vt::Rgb,
    pub warning: monkeyshell_vt::Rgb,
    pub on_accent: monkeyshell_vt::Rgb,
    pub dark: bool,
    pub shadow_alpha: u8,
}

impl ChromeColors {
    pub fn derive(bg: monkeyshell_vt::Rgb, fg: monkeyshell_vt::Rgb, accent: monkeyshell_vt::Rgb) -> ChromeColors {
        let inputs = ThemeInputs {
            background: bg,
            foreground: fg,
            focus: accent,
            red: monkeyshell_vt::Rgb { r: 224, g: 108, b: 117 },
            green: monkeyshell_vt::Rgb { r: 152, g: 195, b: 121 },
            yellow: monkeyshell_vt::Rgb { r: 229, g: 192, b: 123 },
            blue: monkeyshell_vt::Rgb { r: 97, g: 175, b: 239 },
            accent_override: Some(accent),
        };
        let t = UiTokens::derive_from(&inputs);
        ChromeColors {
            bg,
            s1: t.s1,
            s2: t.s2,
            s3: t.s3,
            s4: t.s4,
            line: t.line,
            line2: t.line2,
            text1: t.text1,
            text2: t.text2,
            text3: t.text3,
            accent: t.accent,
            accent_text: t.accent_text,
            accent_soft: t.accent_soft,
            danger: t.danger,
            warning: t.warning,
            on_accent: t.on_accent,
            dark: t.dark,
            shadow_alpha: t.shadow_alpha,
        }
    }
}

pub(crate) fn icon_char(icon: Icon) -> char {
    let index = icons::ALL.iter().position(|candidate| *candidate == icon).unwrap_or(0) as u32;
    char::from_u32(ICON_PRIVATE_BASE + index).unwrap_or('\u{10F000}')
}

pub(crate) fn icon_from_char(c: char) -> Option<Icon> {
    let code = c as u32;
    if !(ICON_PRIVATE_BASE..ICON_PRIVATE_BASE + icons::ALL.len() as u32).contains(&code) {
        return None;
    }
    icons::ALL.get((code - ICON_PRIVATE_BASE) as usize).copied()
}

fn distance_to_segment(p: [f32; 2], a: [f32; 2], b: [f32; 2]) -> f32 {
    let ab = [b[0] - a[0], b[1] - a[1]];
    let ap = [p[0] - a[0], p[1] - a[1]];
    let len2 = ab[0] * ab[0] + ab[1] * ab[1];
    let t = if len2 <= f32::EPSILON { 0.0 } else { ((ap[0] * ab[0] + ap[1] * ab[1]) / len2).clamp(0.0, 1.0) };
    let q = [a[0] + ab[0] * t, a[1] + ab[1] * t];
    ((p[0] - q[0]).powi(2) + (p[1] - q[1]).powi(2)).sqrt()
}

fn dash_segments(points: &[[f32; 2]], on: f32, off: f32) -> Vec<([f32; 2], [f32; 2])> {
    let mut out = Vec::new();
    let mut drawing = true;
    let mut remaining = on;
    for pair in points.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        let dx = b[0] - a[0];
        let dy = b[1] - a[1];
        let len = (dx * dx + dy * dy).sqrt();
        if len <= f32::EPSILON {
            continue;
        }
        let mut at = 0.0;
        while at < len {
            let step = remaining.min(len - at);
            if drawing {
                let from = [a[0] + dx * at / len, a[1] + dy * at / len];
                let to = [a[0] + dx * (at + step) / len, a[1] + dy * (at + step) / len];
                out.push((from, to));
            }
            at += step;
            remaining -= step;
            if remaining <= 1e-4 {
                drawing = !drawing;
                remaining = if drawing { on } else { off };
            }
        }
    }
    out
}

pub(crate) fn rasterize_icon(icon: Icon, size_px: f32) -> Option<CachedGlyph> {
    if !size_px.is_finite() || size_px < 4.0 {
        return None;
    }
    let size = size_px.min(96.0);
    let scale = size / monkeyshell_ui::metrics::ICON;
    let pad = 1.0;
    let dim = (size.ceil() + pad * 2.0) as usize;
    let stroke = (1.5 * scale).max(1.25);
    let polys = icons::polys(icon);
    let mut segments: Vec<([f32; 2], [f32; 2])> = Vec::new();
    for poly in &polys {
        let pts: Vec<[f32; 2]> =
            poly.points.iter().map(|p| [p[0] * scale + pad, p[1] * scale + pad]).collect();
        if pts.is_empty() {
            continue;
        }
        let is_dot = pts.len() >= 2
            && pts.windows(2).all(|w| (w[0][0] - w[1][0]).abs() < 0.05 * scale && (w[0][1] - w[1][1]).abs() < 0.05 * scale);
        if is_dot || pts.len() == 1 {
            segments.push((pts[0], pts[0]));
            continue;
        }
        if poly.dashed {
            segments.extend(dash_segments(&pts, 2.2 * scale, 2.2 * scale));
            continue;
        }
        for pair in pts.windows(2) {
            segments.push((pair[0], pair[1]));
        }
        if poly.closed && pts.len() > 2 {
            segments.push((pts[pts.len() - 1], pts[0]));
        }
    }
    if segments.is_empty() {
        return None;
    }
    let half = stroke / 2.0;
    let mut data = vec![0u8; dim * dim];
    for row in 0..dim {
        for col in 0..dim {
            let p = [col as f32 + 0.5, row as f32 + 0.5];
            let mut best = f32::MAX;
            for (a, b) in &segments {
                best = best.min(distance_to_segment(p, *a, *b));
                if best < 0.0 {
                    break;
                }
            }
            let coverage = (half + 0.5 - best).clamp(0.0, 1.0);
            data[row * dim + col] = (coverage * 255.0).round() as u8;
        }
    }
    Some(CachedGlyph {
        width: dim as u16,
        height: dim as u16,
        left: 0,
        top: dim as i32,
        content_type: glyphon::ContentType::Mask,
        data,
    })
}

pub(crate) fn rgb_glyph_color(rgb: monkeyshell_vt::Rgb) -> glyphon::Color {
    glyphon::Color::rgb(rgb.r, rgb.g, rgb.b)
}

pub(crate) struct ChromePaint<'a> {
    pub(crate) glyph_cache: &'a mut GlyphCache,
    pub(crate) font_system: &'a mut glyphon::FontSystem,
    pub(crate) swash_cache: &'a mut glyphon::SwashCache,
    pub(crate) attrs: &'a glyphon::Attrs<'a>,
    pub(crate) metrics: glyphon::Metrics,
    pub(crate) cell_width: f32,
    pub(crate) cell_height: f32,
    pub(crate) baseline: f32,
    pub(crate) premultiplied: bool,
    pub(crate) surface_width: f32,
    pub(crate) surface_height: f32,
    pub(crate) bg: Vec<QuadInstance>,
    pub(crate) glyphs: Vec<glyphon::CustomGlyph>,
}

impl ChromePaint<'_> {
    pub(crate) fn rect(&mut self, x: f32, y: f32, w: f32, h: f32, color: monkeyshell_vt::Rgb, alpha: f32) {
        if w <= 0.0 || h <= 0.0 {
            return;
        }
        let (offset, size) = Renderer::pixel_rect_to_ndc(x, y, w, h, self.surface_width, self.surface_height);
        self.bg.push(QuadInstance {
            ndc_offset: offset,
            ndc_size: size,
            color: Renderer::rgb_to_color(color, alpha, self.premultiplied),
            shape: [0.0; 4],
        });
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn rounded(&mut self, x: f32, y: f32, w: f32, h: f32, radius: f32, color: monkeyshell_vt::Rgb, alpha: f32) {
        if w <= 0.0 || h <= 0.0 {
            return;
        }
        let radius = radius.min(w / 2.0).min(h / 2.0).max(0.0);
        let (offset, size) = Renderer::pixel_rect_to_ndc(x, y, w, h, self.surface_width, self.surface_height);
        self.bg.push(QuadInstance {
            ndc_offset: offset,
            ndc_size: size,
            color: Renderer::rgb_to_color(color, alpha, self.premultiplied),
            shape: [radius, w, h, if self.premultiplied { 1.0 } else { 0.0 }],
        });
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn shadow(&mut self, x: f32, y: f32, w: f32, h: f32, radius: f32, alpha_strength: f32, scale: f32) {
        for (spread, dy, weight) in [(10.0, 10.0, 0.18), (6.0, 7.0, 0.22), (2.5, 4.0, 0.30)] {
            let spread = spread * scale;
            self.rounded(
                x - spread,
                y - spread + dy * scale,
                w + spread * 2.0,
                h + spread * 2.0,
                radius + spread,
                monkeyshell_vt::Rgb { r: 0, g: 0, b: 0 },
                (alpha_strength * weight).clamp(0.0, 1.0),
            );
        }
    }

    pub(crate) fn icon(&mut self, icon: Icon, x: f32, y: f32, size: f32, color: monkeyshell_vt::Rgb) {
        let metrics = glyphon::Metrics::new(size, size);
        let c = icon_char(icon);
        let Some(id) = Renderer::glyph_id_for_char(
            self.glyph_cache,
            c,
            self.font_system,
            self.swash_cache,
            metrics,
            self.attrs,
            f32::MAX,
            f32::MAX,
        ) else {
            return;
        };
        let Some(entry) = self.glyph_cache.entries.get(id as usize).and_then(|e| e.as_ref()) else {
            return;
        };
        let (w, h) = (entry.width as f32, entry.height as f32);
        self.glyphs.push(glyphon::CustomGlyph {
            id,
            left: (x - (w - size) / 2.0).round(),
            top: (y - (h - size) / 2.0).round(),
            width: w,
            height: h,
            color: Some(rgb_glyph_color(color)),
            snap_to_physical_pixel: true,
            metadata: 0,
        });
    }

    pub(crate) fn text(&mut self, text: &str, x: f32, y_center: f32, color: monkeyshell_vt::Rgb, clip: Option<(f32, f32, f32, f32)>) -> f32 {
        let top = y_center - self.cell_height / 2.0;
        let baseline = top + self.baseline;
        self.text_with(text, x, baseline, self.metrics, self.cell_width, color, clip)
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn text_with(
        &mut self,
        text: &str,
        x: f32,
        baseline: f32,
        metrics: glyphon::Metrics,
        cell_width: f32,
        color: monkeyshell_vt::Rgb,
        clip: Option<(f32, f32, f32, f32)>,
    ) -> f32 {
        let mut pen_x = x;
        for c in text.chars() {
            if let Some(id) = Renderer::glyph_id_for_char(
                self.glyph_cache,
                c,
                self.font_system,
                self.swash_cache,
                metrics,
                self.attrs,
                f32::MAX,
                f32::MAX,
            ) && let Some(entry) = self.glyph_cache.entries.get(id as usize).and_then(|e| e.as_ref())
            {
                let glyph = glyphon::CustomGlyph {
                    id,
                    left: pen_x + entry.left as f32,
                    top: baseline - entry.top as f32,
                    width: entry.width as f32,
                    height: entry.height as f32,
                    color: Some(rgb_glyph_color(color)),
                    snap_to_physical_pixel: true,
                    metadata: 0,
                };
                if clip.is_none_or(|rect| Renderer::rect_fully_within(Renderer::glyph_pixel_rect(&glyph), rect)) {
                    self.glyphs.push(glyph);
                }
            }
            pen_x += cell_width;
        }
        pen_x
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_bar_is_36_px_at_the_base_font_and_grows_with_larger_cells() {
        assert_eq!(tab_bar_height(16.0), 36.0);
        assert_eq!(tab_bar_height(12.0), 36.0);
        assert_eq!(tab_bar_height(32.0), 72.0);
        assert_eq!(tab_bar_height(f32::NAN), 36.0);
    }

    #[test]
    fn toolbar_rects_are_right_aligned_with_a_margin_and_do_not_overlap() {
        let rects = toolbar_rects(800.0, 4, 16.0);
        assert_eq!(rects.len(), 4);
        let last = rects[3];
        assert_eq!(last.0 + last.1, 792.0);
        for pair in rects.windows(2) {
            assert!(pair[0].0 + pair[0].1 < pair[1].0);
        }
        assert_eq!(toolbar_width(4, 16.0), 4.0 * 28.0 + 3.0 * 2.0 + 16.0);
        assert_eq!(toolbar_width(0, 16.0), 0.0);
        assert!(rects[0].0 >= 800.0 - toolbar_width(4, 16.0));
    }

    #[test]
    fn popup_placement_flips_at_the_right_and_bottom_edges_and_never_leaves_the_window() {
        let (x, y) = place_popup(700.0, 500.0, 272.0, 300.0, 800.0, 600.0, 36.0, true);
        assert!(x + 272.0 <= 800.0 - 8.0, "{x}");
        assert!(y + 300.0 <= 600.0 - 8.0 && y >= 36.0, "{y}");
        assert_eq!(x, 700.0 - 272.0);
        assert_eq!(y, 200.0);
    }

    #[test]
    fn popup_placement_keeps_a_pointer_anchored_menu_where_it_fits() {
        assert_eq!(place_popup(100.0, 200.0, 272.0, 300.0, 1280.0, 800.0, 36.0, true), (100.0, 200.0));
    }

    #[test]
    fn a_popup_taller_than_the_window_sticks_below_the_bar_instead_of_going_under_it() {
        let (_, y) = place_popup(10.0, 300.0, 200.0, 900.0, 800.0, 600.0, 36.0, true);
        assert_eq!(y, 36.0);
    }

    #[test]
    fn a_popup_wider_than_the_window_is_pinned_to_the_left_margin() {
        let (x, _) = place_popup(300.0, 100.0, 900.0, 100.0, 800.0, 600.0, 36.0, true);
        assert_eq!(x, 8.0);
    }

    #[test]
    fn a_tab_anchored_popup_does_not_flip_and_sits_under_the_bar() {
        let (x, y) = place_popup(120.0, 40.0, 232.0, 150.0, 800.0, 600.0, 36.0, false);
        assert_eq!((x, y), (120.0, 40.0));
    }

    #[test]
    fn icon_chars_round_trip_and_stay_in_the_private_plane() {
        for icon in icons::ALL {
            let c = icon_char(icon);
            assert!(c as u32 >= ICON_PRIVATE_BASE);
            assert_eq!(icon_from_char(c), Some(icon));
        }
        assert_eq!(icon_from_char('a'), None);
        assert_eq!(icon_from_char('\u{10F0FF}'), None);
    }

    #[test]
    fn a_rasterized_icon_has_ink_and_stays_inside_its_bitmap() {
        for icon in icons::ALL {
            let glyph = rasterize_icon(icon, 16.0).unwrap_or_else(|| panic!("{icon:?}"));
            assert_eq!(glyph.data.len(), glyph.width as usize * glyph.height as usize);
            assert!(glyph.data.iter().filter(|a| **a > 128).count() >= 6, "{icon:?} has no ink");
            let edge_ink: u32 = (0..glyph.width as usize)
                .map(|i| glyph.data[i] as u32 + glyph.data[(glyph.height as usize - 1) * glyph.width as usize + i] as u32)
                .sum();
            assert_eq!(edge_ink, 0, "{icon:?} touches the border");
        }
    }

    #[test]
    fn icon_rasterizing_rejects_degenerate_sizes() {
        assert!(rasterize_icon(Icon::X, 0.0).is_none());
        assert!(rasterize_icon(Icon::X, f32::NAN).is_none());
        assert!(rasterize_icon(Icon::X, 2.0).is_none());
        assert!(rasterize_icon(Icon::X, 1e9).is_some());
    }

    #[test]
    fn the_derived_chrome_palette_separates_bar_tab_and_hover_fills() {
        let dark = ChromeColors::derive(
            monkeyshell_vt::Rgb { r: 40, g: 44, b: 52 },
            monkeyshell_vt::Rgb { r: 220, g: 223, b: 228 },
            monkeyshell_vt::Rgb { r: 97, g: 175, b: 239 },
        );
        assert!(dark.dark);
        let fills = [dark.bg, dark.s1, dark.s2, dark.s3, dark.s4];
        for i in 0..fills.len() {
            for j in i + 1..fills.len() {
                assert_ne!(fills[i], fills[j], "{i} {j}");
            }
        }
    }
}
