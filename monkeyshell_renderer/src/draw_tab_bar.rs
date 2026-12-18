use super::*;

pub fn tab_status_dot_size(cell_height: f32) -> f32 {
    (cell_height * 0.5).max(4.0)
}

pub fn tab_status_dot_extent(cell_width: f32, cell_height: f32) -> f32 {
    tab_status_dot_size(cell_height) + cell_width * 0.5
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
        let mut bg = Vec::new();
        let mut glyphs = Vec::new();

        if tab_bar.width <= 0.0 || tab_bar.height <= 0.0 {
            return (bg, glyphs);
        }

        let bar_background = Self::shade_rgb(default_bg, -8);
        let button_background = Self::shade_rgb(default_bg, -16);
        let active_tab_background = Self::blend_rgb(default_bg, accent, 0.3);
        let inactive_tab_background = Self::blend_rgb(default_bg, default_fg, 0.1);
        let inactive_text = Self::blend_rgb(default_fg, default_bg, 0.35);
        let tab_gap = 1.0_f32;
        let underline_height = 2.0_f32.min(tab_bar.height);

        let (strip_offset, strip_size) = Self::pixel_rect_to_ndc(
            tab_bar.x,
            tab_bar.y,
            tab_bar.width,
            tab_bar.height,
            surface_width,
            surface_height,
        );
        bg.push(QuadInstance {
            ndc_offset: strip_offset,
            ndc_size: strip_size,
            color: Self::rgb_to_color(bar_background, 1.0, premultiplied_alpha),
        });

        let button_width = tab_bar.new_tab_button_width.max(0.0);
        if button_width > 0.0 {
            let (button_offset, button_size) = Self::pixel_rect_to_ndc(
                tab_bar.x,
                tab_bar.y,
                button_width,
                tab_bar.height,
                surface_width,
                surface_height,
            );
            bg.push(QuadInstance {
                ndc_offset: button_offset,
                ndc_size: button_size,
                color: Self::rgb_to_color(button_background, 1.0, premultiplied_alpha),
            });

            let text_top = tab_bar.y + (tab_bar.height - cell_height).max(0.0) / 2.0;
            let pen_y_baseline = text_top + baseline;
            let pen_x = tab_bar.x + (button_width - cell_width).max(0.0) / 2.0;
            if let Some(id) = Self::glyph_id_for_char(glyph_cache, '+', font_system, swash_cache, metrics, attrs, f32::MAX, f32::MAX)
                && let Some(entry) = glyph_cache.entries.get(id as usize).and_then(|e| e.as_ref())
            {
                glyphs.push(glyphon::CustomGlyph {
                    id,
                    left: pen_x + entry.left as f32,
                    top: pen_y_baseline - entry.top as f32,
                    width: entry.width as f32,
                    height: entry.height as f32,
                    color: Some(glyphon::Color::rgb(default_fg.r, default_fg.g, default_fg.b)),
                    snap_to_physical_pixel: true,
                    metadata: 0,
                });
            }
        }

        let text_padding = cell_width * 0.5;
        let close_button_width = tab_bar.close_button_width.max(0.0);
        let mut tab_x = tab_bar.x + button_width;

        for (i, label) in tab_bar.labels.iter().enumerate() {
            let tab_width = tab_bar.widths.get(i).copied().unwrap_or(0.0);

            let is_active = tab_bar.active == i;
            let (tab_offset, tab_size) = Self::pixel_rect_to_ndc(
                tab_x,
                tab_bar.y,
                (tab_width - tab_gap).max(0.0),
                tab_bar.height,
                surface_width,
                surface_height,
            );
            bg.push(QuadInstance {
                ndc_offset: tab_offset,
                ndc_size: tab_size,
                color: Self::rgb_to_color(
                    if is_active { active_tab_background } else { inactive_tab_background },
                    1.0,
                    premultiplied_alpha,
                ),
            });
            if is_active {
                let (line_offset, line_size) = Self::pixel_rect_to_ndc(
                    tab_x,
                    tab_bar.y + tab_bar.height - underline_height,
                    (tab_width - tab_gap).max(0.0),
                    underline_height,
                    surface_width,
                    surface_height,
                );
                bg.push(QuadInstance {
                    ndc_offset: line_offset,
                    ndc_size: line_size,
                    color: Self::rgb_to_color(accent, 1.0, premultiplied_alpha),
                });
            }
            let text_color = if is_active { default_fg } else { inactive_text };

            let text_top = tab_bar.y + (tab_bar.height - cell_height).max(0.0) / 2.0;
            let pen_y_baseline = text_top + baseline;
            let tab_rect = (tab_x, tab_bar.y, tab_width, tab_bar.height);

            let btn_width = close_button_width.min(tab_width);
            let label_area_width = (tab_width - btn_width).max(0.0);
            let status = tab_bar
                .statuses
                .get(i)
                .copied()
                .flatten()
                .filter(|status| *status != monkeyshell_vt::AgentStatus::Idle);
            let dot_extent = if status.is_some() { tab_status_dot_extent(cell_width, cell_height) } else { 0.0 };
            let label_pixel_width = label.chars().count() as f32 * cell_width + dot_extent;
            let centered_start = tab_x + ((label_area_width - label_pixel_width) / 2.0).max(text_padding);
            if let Some(status) = status {
                let dot = tab_status_dot_size(cell_height);
                let (dot_offset, dot_size) = Self::pixel_rect_to_ndc(
                    centered_start,
                    tab_bar.y + (tab_bar.height - dot) / 2.0,
                    dot,
                    dot,
                    surface_width,
                    surface_height,
                );
                bg.push(QuadInstance {
                    ndc_offset: dot_offset,
                    ndc_size: dot_size,
                    color: Self::rgb_to_color(agent_status_color(status), 1.0, premultiplied_alpha),
                });
            }
            let mut pen_x = centered_start + dot_extent;

            for c in label.chars() {
                if let Some(id) = Self::glyph_id_for_char(glyph_cache, c, font_system, swash_cache, metrics, attrs, f32::MAX, f32::MAX)
                    && let Some(entry) = glyph_cache.entries.get(id as usize).and_then(|e| e.as_ref())
                {
                    let glyph = glyphon::CustomGlyph {
                        id,
                        left: pen_x + entry.left as f32,
                        top: pen_y_baseline - entry.top as f32,
                        width: entry.width as f32,
                        height: entry.height as f32,
                        color: Some(glyphon::Color::rgb(text_color.r, text_color.g, text_color.b)),
                        snap_to_physical_pixel: true,
                        metadata: 0,
                    };
                    if Self::rect_fully_within(Self::glyph_pixel_rect(&glyph), tab_rect) {
                        glyphs.push(glyph);
                    }
                }
                pen_x += cell_width;
            }

            if btn_width > 0.0 {
                let btn_x = tab_x + tab_width - btn_width;
                let pen_x = btn_x + (btn_width - cell_width).max(0.0) / 2.0;
                if let Some(id) =
                    Self::glyph_id_for_char(glyph_cache, '×', font_system, swash_cache, metrics, attrs, f32::MAX, f32::MAX)
                    && let Some(entry) = glyph_cache.entries.get(id as usize).and_then(|e| e.as_ref())
                {
                    let glyph = glyphon::CustomGlyph {
                        id,
                        left: pen_x + entry.left as f32,
                        top: pen_y_baseline - entry.top as f32,
                        width: entry.width as f32,
                        height: entry.height as f32,
                        color: Some(glyphon::Color::rgb(text_color.r, text_color.g, text_color.b)),
                        snap_to_physical_pixel: true,
                        metadata: 0,
                    };
                    if Self::rect_fully_within(Self::glyph_pixel_rect(&glyph), tab_rect) {
                        glyphs.push(glyph);
                    }
                }
            }

            tab_x += tab_width;
        }

        (bg, glyphs)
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
            new_tab_button_width: 20.0,
            close_button_width: 18.0,
            labels,
            widths,
            statuses,
            active: 0,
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
        assert!((shift - tab_status_dot_extent(10.0, 20.0) / 2.0).abs() < 1.0, "{shift}");
    }

    #[test]
    fn inactive_tabs_have_their_own_background_and_dimmer_text_than_the_active_one() {
        let (bg, glyphs) = render(&["abc", "def"], &[200.0, 200.0], &[]);
        let bar = bg[0].color;
        let colors: Vec<_> = bg.iter().map(|quad| quad.color).collect();
        let distinct = colors.iter().enumerate().filter(|(i, c)| !colors[..*i].contains(c)).count();
        assert!(distinct >= 4, "bar, active, underline and inactive must all differ: {colors:?}");
        let inactive_quads = bg
            .iter()
            .filter(|quad| quad.ndc_offset[0] > -0.5 && quad.ndc_offset[0] < -0.4 && quad.color != bar)
            .count();
        assert_eq!(inactive_quads, 1);
        let active_text = glyphs.iter().find(|g| g.left > 20.0 && g.left < 200.0).unwrap().color;
        let inactive_text = glyphs.iter().find(|g| g.left > 225.0 && g.left < 400.0).unwrap().color;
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
        let second_tab_start = 20.0 + 200.0;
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
}
