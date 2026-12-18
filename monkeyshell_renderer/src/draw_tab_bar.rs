use super::*;
use crate::chrome::{ChromeColors, ChromePaint, TabHover, ui_scale};
use monkeyshell_ui::icons::Icon;

pub fn tab_status_dot_size(cell_height: f32) -> f32 {
    (cell_height * 0.5).max(4.0)
}

pub fn tab_status_dot_extent(cell_width: f32, cell_height: f32) -> f32 {
    tab_status_dot_size(cell_height) + cell_width * 0.5
}

pub fn tab_label_chars(tab_width: f32, status: bool, cell_width: f32, cell_height: f32) -> usize {
    let s = ui_scale(cell_height);
    let dot = if status { tab_status_dot_extent(cell_width, cell_height) } else { 0.0 };
    let room = tab_width - 12.0 * s - 8.0 * s - 18.0 * s - 6.0 * s - dot;
    if room <= 0.0 || cell_width <= 0.0 { 0 } else { (room / cell_width).floor() as usize }
}

pub fn toolbar_tooltip_rect(
    bar: &TabBarView<'_>,
    cell_width: f32,
    cell_height: f32,
) -> Option<(f32, f32, f32, f32)> {
    let TabHover::Toolbar(index) = bar.hover else {
        return None;
    };
    let icon = bar.toolbar.get(index)?;
    let s = ui_scale(cell_height);
    let chars = icon.tooltip.chars().count() + icon.shortcut.map_or(0, |sc| 2 + sc.chars().count());
    let width = chars as f32 * cell_width + 16.0 * s;
    let height = 26.0 * s;
    let x = (icon.x + icon.width - width).clamp(4.0, (bar.width - width - 4.0).max(4.0));
    Some((x, bar.y + bar.height + 4.0 * s, width, height))
}

impl<'window> Renderer<'window> {
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn build_tab_bar_render(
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
        tab_bar: &TabBarView<'_>,
    ) -> (Vec<QuadInstance>, Vec<glyphon::CustomGlyph>) {
        if tab_bar.width <= 0.0 || tab_bar.height <= 0.0 {
            return (Vec::new(), Vec::new());
        }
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

        let bar_x = tab_bar.x;
        let bar_y = tab_bar.y;
        let bar_w = tab_bar.width;
        let bar_h = tab_bar.height;
        paint.rect(bar_x, bar_y, bar_w, bar_h, colors.s1, 1.0);
        paint.rect(bar_x, bar_y + bar_h - 1.0, bar_w, 1.0, colors.line, 1.0);

        let gap = 2.0 * s;
        let radius = 8.0 * s;
        let mut tab_x = bar_x + tab_bar.lead;
        for (i, label) in tab_bar.labels.iter().enumerate() {
            let slot = tab_bar.widths.get(i).copied().unwrap_or(0.0);
            let width = (slot - gap).max(0.0);
            let is_active = tab_bar.active == i;
            let hovered = matches!(tab_bar.hover, TabHover::Tab(t) | TabHover::TabClose(t) if t == i);
            let close_hovered = tab_bar.hover == TabHover::TabClose(i);
            let status = tab_bar
                .statuses
                .get(i)
                .copied()
                .flatten()
                .filter(|status| *status != monkeyshell_vt::AgentStatus::Idle);

            let (top, height) = if is_active {
                (bar_y + 4.0 * s, bar_h - 4.0 * s)
            } else {
                (bar_y + 4.0 * s, 28.0 * s)
            };
            let fill = if is_active {
                colors.bg
            } else if hovered {
                colors.s4
            } else {
                colors.s3
            };
            if is_active {
                paint.rounded(tab_x, top, width, height, radius, colors.line2, 1.0);
                paint.rect(tab_x, top + radius, width, height - radius, colors.line2, 1.0);
                paint.rounded(tab_x + 1.0, top + 1.0, width - 2.0, radius * 2.0, radius - 1.0, colors.bg, 1.0);
                paint.rect(tab_x + 1.0, top + 1.0 + radius, width - 2.0, height - radius - 1.0, colors.bg, 1.0);
                paint.rounded(tab_x + radius, top, (width - radius * 2.0).max(0.0), 2.0 * s, s, colors.accent, 1.0);
            } else {
                paint.rounded(tab_x, top, width, height, radius, fill, 1.0);
            }

            let center_y = if is_active { top + height / 2.0 + s } else { top + height / 2.0 };
            let mut content_x = tab_x + 12.0 * s;
            if let Some(status) = status {
                let dot = tab_status_dot_size(cell_height);
                paint.rounded(content_x, center_y - dot / 2.0, dot, dot, dot / 2.0, agent_status_color(status), 1.0);
                content_x += tab_status_dot_extent(cell_width, cell_height);
            }
            let text_color = if is_active || hovered { colors.text1 } else { colors.text2 };
            let chars = tab_label_chars(width + gap, status.is_some(), cell_width, cell_height);
            let fitted = crate::draw_pane_titles::fit_title(label, chars);
            let tab_rect = (tab_x, bar_y, width, bar_h);
            paint.text(&fitted, content_x, center_y, text_color, Some(tab_rect));

            if tab_bar.close_button_width > 0.0 && width > 60.0 * s {
                let size = 18.0 * s;
                let cx = tab_x + width - 8.0 * s - size;
                let cy = center_y - size / 2.0;
                let visible_strong = is_active || hovered;
                if close_hovered {
                    paint.rounded(cx, cy, size, size, 5.0 * s, Renderer::blend_rgb(fill, colors.text1, 0.2), 1.0);
                }
                let color = if close_hovered {
                    colors.text1
                } else if visible_strong {
                    colors.text2
                } else {
                    Renderer::blend_rgb(colors.text3, fill, 0.45)
                };
                paint.icon(Icon::X, cx + (size - 12.0 * s) / 2.0, cy + (size - 12.0 * s) / 2.0, 12.0 * s, color);
            }

            tab_x += slot;
        }

        if tab_bar.new_tab_button_width > 0.0 {
            let size = 28.0 * s;
            let bx = tab_x + 2.0 * s;
            let by = bar_y + (bar_h - size) / 2.0;
            let hovered = tab_bar.hover == TabHover::NewTab;
            if hovered {
                paint.rounded(bx, by, size, size, 6.0 * s, colors.s3, 1.0);
            }
            let color = if hovered { colors.text1 } else { colors.text2 };
            paint.icon(Icon::Plus, bx + (size - 16.0 * s) / 2.0, by + (size - 16.0 * s) / 2.0, 16.0 * s, color);
        }

        for (i, button) in tab_bar.toolbar.iter().enumerate() {
            let size = button.width;
            let by = bar_y + (bar_h - size) / 2.0;
            let hovered = tab_bar.hover == TabHover::Toolbar(i);
            if hovered {
                paint.rounded(button.x, by, size, size, 6.0 * s, colors.s3, 1.0);
            }
            let color = if hovered { colors.text1 } else { colors.text2 };
            paint.icon(button.icon, button.x + (size - 16.0 * s) / 2.0, by + (size - 16.0 * s) / 2.0, 16.0 * s, color);
            if let Some(count) = button.badge.filter(|count| *count > 0) {
                let text = if count > 9 { "9+".to_string() } else { count.to_string() };
                let small = 0.72;
                let small_metrics = glyphon::Metrics::new(metrics.font_size * small, metrics.line_height * small);
                let small_cell = cell_width * small;
                let badge_h = 14.0 * s;
                let badge_w = (text.chars().count() as f32 * small_cell + 6.0 * s).max(badge_h);
                let bx = button.x + size - badge_w + 2.0 * s;
                let by = by - 1.0 * s;
                paint.rounded(bx, by, badge_w, badge_h, badge_h / 2.0, colors.warning, 1.0);
                let text_w = text.chars().count() as f32 * small_cell;
                let baseline_small = by + badge_h / 2.0 - cell_height * small / 2.0 + baseline * small;
                paint.text_with(
                    &text,
                    bx + (badge_w - text_w) / 2.0,
                    baseline_small,
                    small_metrics,
                    small_cell,
                    monkeyshell_vt::Rgb { r: 24, g: 24, b: 24 },
                    None,
                );
            }
        }

        if let Some((tx, ty, tw, th)) = toolbar_tooltip_rect(tab_bar, cell_width, cell_height)
            && let TabHover::Toolbar(index) = tab_bar.hover
            && let Some(button) = tab_bar.toolbar.get(index)
        {
            paint.shadow(tx, ty, tw, th, 8.0 * s, colors.shadow_alpha as f32 / 255.0 * 2.0, s);
            paint.rounded(tx - 1.0, ty - 1.0, tw + 2.0, th + 2.0, 8.0 * s + 1.0, colors.line2, 1.0);
            paint.rounded(tx, ty, tw, th, 8.0 * s, colors.s2, 1.0);
            let cy = ty + th / 2.0;
            let end = paint.text(button.tooltip, tx + 8.0 * s, cy, colors.text1, None);
            if let Some(shortcut) = button.shortcut {
                paint.text(shortcut, end + 2.0 * cell_width, cy, colors.text3, None);
            }
        }

        (paint.bg, paint.glyphs)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use monkeyshell_vt::AgentStatus;

    fn render(labels: &[&str], widths: &[f32], statuses: &[Option<AgentStatus>]) -> (Vec<QuadInstance>, Vec<glyphon::CustomGlyph>) {
        let mut font_system = glyphon::FontSystem::new();
        let metrics = glyphon::Metrics::new(16.0, 20.0);
        let attrs = glyphon::Attrs::new().family(Renderer::resolve_family("monospace"));
        let mut swash_cache = glyphon::SwashCache::new();
        let mut glyph_cache = GlyphCache::default();
        let tab_bar = TabBarView {
            x: 0.0,
            y: 0.0,
            width: 800.0,
            height: 36.0,
            lead: 8.0,
            new_tab_button_width: 30.0,
            close_button_width: 28.0,
            labels,
            widths,
            statuses,
            active: 0,
            hover: TabHover::None,
            toolbar: &[],
        };
        Renderer::build_tab_bar_render(
            &mut glyph_cache,
            &mut font_system,
            &mut swash_cache,
            metrics,
            &attrs,
            10.0,
            20.0,
            16.0,
            false,
            800.0,
            36.0,
            monkeyshell_vt::Rgb { r: 0, g: 0, b: 0 },
            monkeyshell_vt::Rgb { r: 255, g: 255, b: 255 },
            monkeyshell_vt::Rgb { r: 128, g: 128, b: 128 },
            &tab_bar,
        )
    }

    #[test]
    fn a_tab_with_an_agent_status_draws_one_extra_quad_and_shifts_its_label_right() {
        let (plain_bg, plain_glyphs) = render(&["abc"], &[200.0], &[]);
        let (bg, glyphs) = render(&["abc"], &[200.0], &[Some(AgentStatus::Working)]);
        assert_eq!(bg.len(), plain_bg.len() + 1);
        assert_eq!(glyphs.len(), plain_glyphs.len());
        let first_label = |g: &[glyphon::CustomGlyph]| g.iter().find(|glyph| glyph.left >= 20.0).unwrap().left;
        let shift = first_label(&glyphs) - first_label(&plain_glyphs);
        assert!((shift - tab_status_dot_extent(10.0, 20.0)).abs() < 1.0, "{shift}");
    }

    #[test]
    fn inactive_tabs_have_their_own_background_and_dimmer_text_than_the_active_one() {
        let (bg, glyphs) = render(&["abc", "def"], &[200.0, 200.0], &[]);
        let colors: Vec<_> = bg.iter().map(|quad| quad.color).collect();
        let distinct = colors.iter().enumerate().filter(|(i, c)| !colors[..*i].contains(c)).count();
        assert!(distinct >= 5, "bar, hairline, outline, active fill, accent and inactive must differ: {colors:?}");
        let bar = bg[0].color;
        let inactive_fill = bg.last().unwrap().color;
        assert_ne!(inactive_fill, bar, "an inactive tab must not blend into the bar");
        let active_text = glyphs.iter().find(|g| g.left > 15.0 && g.left < 200.0).unwrap().color;
        let inactive_text = glyphs.iter().find(|g| g.left > 215.0 && g.left < 400.0).unwrap().color;
        assert_ne!(active_text, inactive_text);
    }

    #[test]
    fn idle_or_missing_statuses_draw_no_dot() {
        let (plain_bg, plain_glyphs) = render(&["abc", "def"], &[200.0, 200.0], &[]);
        let (bg, glyphs) = render(&["abc", "def"], &[200.0, 200.0], &[Some(AgentStatus::Idle), None]);
        assert_eq!(bg.len(), plain_bg.len());
        assert_eq!(glyphs.iter().map(|g| g.left).collect::<Vec<_>>(), plain_glyphs.iter().map(|g| g.left).collect::<Vec<_>>());
    }

    #[test]
    fn the_dot_color_depends_on_the_status() {
        let (working, _) = render(&["abc"], &[200.0], &[Some(AgentStatus::Working)]);
        let (blocked, _) = render(&["abc"], &[200.0], &[Some(AgentStatus::Blocked)]);
        let (error, _) = render(&["abc"], &[200.0], &[Some(AgentStatus::Error)]);
        let (done, _) = render(&["abc"], &[200.0], &[Some(AgentStatus::Done)]);
        let last = |bg: &Vec<QuadInstance>| bg.last().unwrap().color;
        let colors = [last(&working), last(&blocked), last(&error), last(&done)];
        for i in 0..colors.len() {
            for j in (i + 1)..colors.len() {
                assert_ne!(colors[i], colors[j]);
            }
        }
    }

    #[test]
    fn the_dot_sits_left_of_the_label_inside_its_own_tab() {
        let (bg, glyphs) = render(&["abc", "def"], &[200.0, 200.0], &[None, Some(AgentStatus::Done)]);
        let dot = bg.last().unwrap();
        let dot_x = (dot.ndc_offset[0] + 1.0) / 2.0 * 800.0;
        let second_tab_start = 8.0 + 200.0;
        assert!(dot_x >= second_tab_start && dot_x < second_tab_start + 200.0);
        let second_label_first = glyphs.iter().filter(|g| g.left >= second_tab_start).map(|g| g.left).fold(f32::MAX, f32::min);
        assert!(dot_x < second_label_first);
    }

    #[test]
    fn a_status_beyond_the_label_count_is_ignored() {
        let (bg, _) = render(&["abc"], &[200.0], &[None, Some(AgentStatus::Error)]);
        let (plain, _) = render(&["abc"], &[200.0], &[]);
        assert_eq!(bg.len(), plain.len());
    }

    #[test]
    #[ignore]
    fn chrome_timing() {
        let mut font_system = glyphon::FontSystem::new();
        let metrics = glyphon::Metrics::new(16.0, 20.0);
        let attrs = glyphon::Attrs::new().family(Renderer::resolve_family("monospace"));
        let mut swash_cache = glyphon::SwashCache::new();
        let mut glyph_cache = GlyphCache::default();
        let labels: Vec<String> = (0..8).map(|i| format!("gopenux@host:/tmp/project/tab-{i}")).collect();
        let refs: Vec<&str> = labels.iter().map(String::as_str).collect();
        let widths = vec![140.0; 8];
        let tab_bar = TabBarView {
            x: 0.0,
            y: 0.0,
            width: 1280.0,
            height: 36.0,
            lead: 8.0,
            new_tab_button_width: 30.0,
            close_button_width: 28.0,
            labels: &refs,
            widths: &widths,
            statuses: &[],
            active: 0,
            hover: TabHover::None,
            toolbar: &[],
        };
        let mut run = || {
            Renderer::build_tab_bar_render(
                &mut glyph_cache,
                &mut font_system,
                &mut swash_cache,
                metrics,
                &attrs,
                8.0,
                16.0,
                13.0,
                false,
                1280.0,
                800.0,
                monkeyshell_vt::Rgb { r: 40, g: 44, b: 52 },
                monkeyshell_vt::Rgb { r: 255, g: 255, b: 255 },
                monkeyshell_vt::Rgb { r: 94, g: 158, b: 255 },
                &tab_bar,
            )
        };
        for _ in 0..50 {
            run();
        }
        let n = 3000;
        let start = std::time::Instant::now();
        for _ in 0..n {
            run();
        }
        println!("TABBAR_US_PER_FRAME {:.1}", start.elapsed().as_secs_f64() * 1e6 / n as f64);
    }
}
