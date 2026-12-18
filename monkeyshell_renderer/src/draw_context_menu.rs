use super::*;
use crate::chrome::{ChromeColors, ChromePaint, menu_padding, ui_scale};
use monkeyshell_ui::icons::Icon;

pub fn menu_frame_rect(menu: &ContextMenuView<'_>, cell_height: f32) -> Option<(f32, f32, f32, f32)> {
    if menu.items.is_empty() || menu.item_height <= 0.0 || menu.width <= 0.0 {
        return None;
    }
    let pad = menu_padding(cell_height);
    Some((
        menu.x - pad,
        menu.y - pad,
        menu.width + pad * 2.0,
        menu.item_height * menu.items.len() as f32 + pad * 2.0,
    ))
}

impl<'window> Renderer<'window> {
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn build_context_menu_render(
        glyph_cache: &mut GlyphCache,
        font_system: &mut glyphon::FontSystem,
        swash_cache: &mut glyphon::SwashCache,
        metrics: glyphon::Metrics,
        attrs: &glyphon::Attrs,
        cell_width: f32,
        cell_height: f32,
        baseline: f32,
        premultiplied_alpha: bool,
        surface_width: f32,
        surface_height: f32,
        default_bg: monkeyshell_vt::Rgb,
        default_fg: monkeyshell_vt::Rgb,
        accent: monkeyshell_vt::Rgb,
        menu: &ContextMenuView<'_>,
    ) -> (Vec<QuadInstance>, Vec<glyphon::CustomGlyph>) {
        let Some((frame_x, frame_y, frame_w, frame_h)) = Self::menu_frame(menu, cell_height) else {
            return (Vec::new(), Vec::new());
        };
        let colors = ChromeColors::derive(default_bg, default_fg, accent);
        let s = ui_scale(cell_height);
        let mut paint = ChromePaint {
            glyph_cache,
            font_system,
            swash_cache,
            attrs,
            metrics,
            cell_width,
            cell_height,
            baseline,
            premultiplied: premultiplied_alpha,
            surface_width,
            surface_height,
            bg: Vec::new(),
            glyphs: Vec::new(),
        };

        let radius = 10.0 * s;
        paint.shadow(frame_x, frame_y, frame_w, frame_h, radius, colors.shadow_alpha as f32 / 255.0 * 2.2, s);
        paint.rounded(frame_x - 1.0, frame_y - 1.0, frame_w + 2.0, frame_h + 2.0, radius + 1.0, colors.line2, 1.0);
        paint.rounded(frame_x, frame_y, frame_w, frame_h, radius, colors.s2, 1.0);

        let icon_size = 16.0 * s;
        let side = 10.0 * s;
        for (i, item) in menu.items.iter().enumerate() {
            let row_y = menu.y + menu.item_height * i as f32;
            let hovered = menu.highlighted == Some(i) && !item.disabled;
            if hovered {
                paint.rounded(menu.x, row_y + 1.0, menu.width, menu.item_height - 2.0, 6.0 * s, colors.s4, 1.0);
            }
            if menu.separators.contains(&i) && i > 0 {
                paint.rect(menu.x + 8.0 * s, row_y - 0.5, menu.width - 16.0 * s, 1.0, colors.line2, 1.0);
            }
            let center_y = row_y + menu.item_height / 2.0;
            let dim = if item.disabled { 0.45 } else { 1.0 };
            let blend = |c: monkeyshell_vt::Rgb| Renderer::blend_rgb(colors.s2, c, dim);
            let (text_color, icon_color) = if hovered && item.danger {
                (colors.danger, colors.danger)
            } else if item.icon == Some(Icon::Sparkle) {
                (blend(colors.text1), blend(colors.accent_text))
            } else {
                (blend(colors.text1), blend(colors.text2))
            };
            let mut label_x = menu.x + side;
            if let Some(icon) = item.icon {
                paint.icon(icon, menu.x + side, center_y - icon_size / 2.0, icon_size, icon_color);
            }
            label_x += icon_size + side;
            let shortcut_w = item.shortcut.map_or(0.0, |sc| sc.chars().count() as f32 * cell_width);
            let label_room = menu.width - (label_x - menu.x) - side - if shortcut_w > 0.0 { shortcut_w + side } else { 0.0 };
            let chars = (label_room / cell_width).floor().max(0.0) as usize;
            let label = crate::draw_pane_titles::fit_title(item.label, chars);
            paint.text(&label, label_x, center_y, text_color, None);
            if let Some(shortcut) = item.shortcut {
                paint.text(shortcut, menu.x + menu.width - side - shortcut_w, center_y, blend(colors.text3), None);
            }
        }

        (paint.bg, paint.glyphs)
    }

    pub(crate) fn menu_frame(menu: &ContextMenuView<'_>, cell_height: f32) -> Option<(f32, f32, f32, f32)> {
        menu_frame_rect(menu, cell_height)
    }

    #[cfg(test)]
    pub(crate) fn menu_pixel_rect(menu: &ContextMenuView<'_>) -> Option<(f32, f32, f32, f32)> {
        if menu.items.is_empty() || menu.item_height <= 0.0 || menu.width <= 0.0 {
            return None;
        }
        let total_height = menu.item_height * menu.items.len() as f32;
        Some((menu.x, menu.y, menu.width, total_height))
    }
}
