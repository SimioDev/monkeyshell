use super::*;
use crate::chrome::{ChromeColors, ChromePaint, ui_scale};

pub fn pane_title_bar_height(cell_height: f32) -> f32 {
    (24.0 * ui_scale(cell_height)).ceil()
}

pub fn pane_title_close_width(cell_width: f32) -> f32 {
    cell_width * 3.0
}

pub(crate) fn fit_title(text: &str, max_chars: usize) -> String {
    let count = text.chars().count();
    if count <= max_chars {
        return text.to_string();
    }
    match max_chars {
        0 => String::new(),
        1 => "…".to_string(),
        _ => {
            let mut kept: String = text.chars().take(max_chars - 1).collect();
            kept.push('…');
            kept
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct TitleColors {
    pub active: Option<monkeyshell_vt::Rgb>,
    pub inactive: Option<monkeyshell_vt::Rgb>,
    pub broadcast: Option<monkeyshell_vt::Rgb>,
}

impl TitleColors {
    pub fn from_appearance(appearance: &monkeyshell_config::Appearance) -> TitleColors {
        TitleColors {
            active: appearance.title_active_color,
            inactive: appearance.title_inactive_color,
            broadcast: appearance.title_broadcast_color,
        }
    }
}

pub fn pane_title_colors(
    focused: bool,
    broadcast: bool,
    default_bg: monkeyshell_vt::Rgb,
    default_fg: monkeyshell_vt::Rgb,
    accent: monkeyshell_vt::Rgb,
    colors: &TitleColors,
) -> (monkeyshell_vt::Rgb, monkeyshell_vt::Rgb) {
    let palette = ChromeColors::derive(default_bg, default_fg, accent);
    let custom = if broadcast && colors.broadcast.is_some() {
        colors.broadcast
    } else if focused {
        colors.active
    } else {
        colors.inactive
    };
    let background = custom.unwrap_or(palette.s1);
    let readable = match custom {
        Some(color) => cursor_text_color(color, default_fg),
        None => palette.text1,
    };
    let foreground = if custom.is_some() {
        if focused || (broadcast && colors.broadcast.is_some()) {
            readable
        } else {
            Renderer::blend_rgb(readable, background, 0.45)
        }
    } else if focused {
        palette.text1
    } else {
        palette.text3
    };
    (background, foreground)
}

pub fn pane_title_chip_chars(branch: &str, title_width: f32, cell_width: f32, cell_height: f32) -> usize {
    let s = ui_scale(cell_height);
    let small = cell_width * CHIP_TEXT_SCALE;
    let room = title_width * 0.45 - 6.0 * s * 2.0 - 12.0 * s - 4.0 * s;
    if small <= 0.0 || room <= 0.0 {
        return 0;
    }
    ((room / small).floor() as usize).min(branch.chars().count())
}

const CHIP_TEXT_SCALE: f32 = 0.85;

impl<'window> Renderer<'window> {
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn build_pane_titles_render(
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
        _divider: monkeyshell_vt::Rgb,
        title_colors: &TitleColors,
        titles: &[PaneTitleView<'_>],
    ) -> (Vec<QuadInstance>, Vec<glyphon::CustomGlyph>) {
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
        let small_metrics =
            glyphon::Metrics::new(metrics.font_size * CHIP_TEXT_SCALE, metrics.line_height * CHIP_TEXT_SCALE);
        let small_cell = cell_width * CHIP_TEXT_SCALE;

        for title in titles {
            if title.width <= 0.0 || title.height <= 0.0 {
                continue;
            }
            let (background, foreground) =
                pane_title_colors(title.focused, title.broadcast, default_bg, default_fg, accent, title_colors);
            paint.rect(title.x, title.y, title.width, title.height, background, 1.0);
            paint.rect(title.x, title.y + title.height - 1.0, title.width, 1.0, colors.line, 1.0);
            if title.focused {
                paint.rect(title.x, title.y + title.height - 2.0 * s, title.width, 2.0 * s, accent, 1.0);
            }

            let center_y = title.y + (title.height - 1.0) / 2.0;
            let close_visible = title.focused || title.hovered || title.close_hovered;
            let close_size = 18.0 * s;
            let right_edge = title.x + title.width - 4.0 * s;
            let close_x = right_edge - close_size;
            let mut limit = if close_visible { close_x - 6.0 * s } else { title.x + title.width - 8.0 * s };

            if close_visible {
                let icon_size = 10.0 * s;
                let cy = center_y - close_size / 2.0;
                if title.close_hovered {
                    paint.rounded(close_x, cy, close_size, close_size, 5.0 * s, colors.s4, 1.0);
                }
                let color = if title.close_hovered { colors.text1 } else { colors.text3 };
                paint.icon(
                    monkeyshell_ui::icons::Icon::X,
                    close_x + (close_size - icon_size) / 2.0,
                    cy + (close_size - icon_size) / 2.0,
                    icon_size,
                    color,
                );
            }

            if let Some(branch) = title.branch.filter(|branch| !branch.is_empty()) {
                let chars = pane_title_chip_chars(branch, title.width, cell_width, cell_height);
                if chars >= 1 {
                    let text = crate::draw_pane_titles::fit_title(branch, chars);
                    let text_w = text.chars().count() as f32 * small_cell;
                    let chip_h = 18.0 * s;
                    let chip_w = 6.0 * s + 12.0 * s + 4.0 * s + text_w + 6.0 * s;
                    let chip_x = limit - chip_w;
                    let chip_y = center_y - chip_h / 2.0;
                    paint.rounded(chip_x, chip_y, chip_w, chip_h, 4.0 * s, colors.s3, 1.0);
                    paint.icon(
                        monkeyshell_ui::icons::Icon::Branch,
                        chip_x + 6.0 * s,
                        center_y - 6.0 * s,
                        12.0 * s,
                        colors.text2,
                    );
                    let small_baseline = center_y - cell_height * CHIP_TEXT_SCALE / 2.0 + baseline * CHIP_TEXT_SCALE;
                    paint.text_with(
                        &text,
                        chip_x + 6.0 * s + 12.0 * s + 4.0 * s,
                        small_baseline,
                        small_metrics,
                        small_cell,
                        colors.text2,
                        None,
                    );
                    limit = chip_x - 8.0 * s;
                }
            }

            let left = title.x + 10.0 * s;
            let status = title.status.filter(|status| *status != monkeyshell_vt::AgentStatus::Idle);
            let dot = (title.height * 0.34).max(4.0);
            let dot_extent = if status.is_some() { dot + cell_width * 0.5 } else { 0.0 };
            let free = (limit - left).max(0.0);
            let fitted = crate::draw_pane_titles::fit_title(title.text, ((free - dot_extent).max(0.0) / cell_width).floor() as usize);
            let group_width = dot_extent + fitted.chars().count() as f32 * cell_width;
            let group_x = left + ((free - group_width) / 2.0).max(0.0);
            if let Some(status) = status {
                paint.rounded(group_x, center_y - dot / 2.0, dot, dot, dot / 2.0, agent_status_color(status), 1.0);
            }
            paint.text(&fitted, group_x + dot_extent, center_y, foreground, None);
        }

        (paint.bg, paint.glyphs)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn render(titles: &[PaneTitleView<'_>]) -> (Vec<QuadInstance>, Vec<glyphon::CustomGlyph>) {
        let mut font_system = glyphon::FontSystem::new();
        let metrics = glyphon::Metrics::new(16.0, 20.0);
        let attrs = glyphon::Attrs::new().family(Renderer::resolve_family("monospace"));
        let mut swash_cache = glyphon::SwashCache::new();
        let mut glyph_cache = GlyphCache::default();
        Renderer::build_pane_titles_render(
            &mut glyph_cache,
            &mut font_system,
            &mut swash_cache,
            metrics,
            &attrs,
            10.0,
            16.0,
            13.0,
            false,
            800.0,
            600.0,
            monkeyshell_vt::Rgb { r: 0, g: 0, b: 0 },
            monkeyshell_vt::Rgb { r: 255, g: 255, b: 255 },
            monkeyshell_vt::Rgb { r: 128, g: 128, b: 128 },
            monkeyshell_vt::Rgb { r: 60, g: 60, b: 60 },
            &TitleColors::default(),
            titles,
        )
    }

    fn title(text: &str, focused: bool, width: f32) -> PaneTitleView<'_> {
        PaneTitleView {
            x: 0.0,
            y: 40.0,
            width,
            height: 24.0,
            text,
            branch: None,
            focused,
            broadcast: false,
            status: None,
            hovered: false,
            close_hovered: false,
        }
    }

    fn ndc_x(quad: &QuadInstance) -> f32 {
        (quad.ndc_offset[0] + 1.0) / 2.0 * 800.0
    }

    #[test]
    fn the_title_bar_is_24_px_tall_at_the_base_font() {
        assert_eq!(pane_title_bar_height(16.0), 24.0);
        assert_eq!(pane_title_bar_height(32.0), 48.0);
    }

    #[test]
    fn fit_title_keeps_short_text_and_ellipsizes_long_text_to_the_limit() {
        assert_eq!(fit_title("zsh", 10), "zsh");
        assert_eq!(fit_title("abcdefghij", 6), "abcde…");
        assert_eq!(fit_title("abcdefghij", 1), "…");
        assert_eq!(fit_title("abc", 0), "");
        assert_eq!(fit_title("áéíóúñ", 4), "áéí…");
    }

    #[test]
    fn a_focused_title_draws_a_background_a_hairline_an_accent_underline_a_label_and_a_close_icon() {
        let (bg, glyphs) = render(&[title("zsh", true, 300.0)]);
        assert_eq!(bg.len(), 3);
        assert_eq!(glyphs.len(), 4, "three label glyphs plus the close icon");
    }

    #[test]
    fn an_unfocused_idle_title_has_no_underline_and_no_close_icon() {
        let (bg, glyphs) = render(&[title("zsh", false, 300.0)]);
        assert_eq!(bg.len(), 2);
        assert_eq!(glyphs.len(), 3);
        let (hover_bg, hover_glyphs) = render(&[PaneTitleView { hovered: true, ..title("zsh", false, 300.0) }]);
        assert_eq!(hover_bg.len(), 2);
        assert_eq!(hover_glyphs.len(), 4);
        let (close_bg, _) = render(&[PaneTitleView { close_hovered: true, ..title("zsh", false, 300.0) }]);
        assert_eq!(close_bg.len(), 3);
    }

    #[test]
    fn every_title_bar_is_drawn_independently() {
        let (bg, _) = render(&[title("one", true, 300.0), title("two", false, 300.0)]);
        assert_eq!(bg.len(), 5);
    }

    #[test]
    fn focus_is_an_accent_underline_not_a_filled_block() {
        let (focused, _) = render(&[title("a", true, 300.0)]);
        let (idle, _) = render(&[title("a", false, 300.0)]);
        assert_eq!(focused[0].color, idle[0].color);
        let accent = Renderer::rgb_to_color(monkeyshell_vt::Rgb { r: 128, g: 128, b: 128 }, 1.0, false);
        assert!(focused.iter().filter(|quad| quad.color[..3] == accent[..3]).count() >= 1);
        assert!(idle.iter().all(|quad| quad.color[..3] != accent[..3]));
    }

    #[test]
    fn a_long_title_is_truncated_so_it_never_reaches_the_close_button() {
        let long = "x".repeat(200);
        let (_, glyphs) = render(&[title(&long, true, 200.0)]);
        let close_left = 200.0 - 4.0 - 18.0;
        let label_glyphs: Vec<_> = glyphs.iter().filter(|glyph| glyph.left < close_left - 2.0).collect();
        assert!(!label_glyphs.is_empty());
        let rightmost = label_glyphs.iter().map(|glyph| glyph.left + glyph.width).fold(0.0f32, f32::max);
        assert!(rightmost <= close_left + 1.0, "{rightmost} vs {close_left}");
    }

    #[test]
    fn an_agent_status_adds_a_rounded_dot_and_pushes_the_label_right() {
        let plain = title("zsh", false, 300.0);
        let with_status = PaneTitleView { status: Some(monkeyshell_vt::AgentStatus::Working), ..title("zsh", false, 300.0) };
        let (plain_bg, plain_glyphs) = render(&[plain]);
        let (status_bg, status_glyphs) = render(&[with_status]);
        assert_eq!(status_bg.len(), plain_bg.len() + 1);
        assert!(status_bg.last().unwrap().shape[0] > 0.0);
        assert!(status_glyphs[0].left > plain_glyphs[0].left - 20.0);
        assert_eq!(status_glyphs.len(), plain_glyphs.len());
    }

    #[test]
    fn an_idle_agent_shows_no_dot_so_plain_shells_have_no_stray_mark() {
        let idle = PaneTitleView { status: Some(monkeyshell_vt::AgentStatus::Idle), ..title("zsh", false, 300.0) };
        let (idle_bg, idle_glyphs) = render(&[idle]);
        let (plain_bg, plain_glyphs) = render(&[title("zsh", false, 300.0)]);
        assert_eq!(idle_bg.len(), plain_bg.len());
        assert_eq!(idle_glyphs[0].left, plain_glyphs[0].left);
    }

    #[test]
    fn different_agent_statuses_use_different_dot_colors() {
        let working = PaneTitleView { status: Some(monkeyshell_vt::AgentStatus::Working), ..title("a", false, 300.0) };
        let blocked = PaneTitleView { status: Some(monkeyshell_vt::AgentStatus::Blocked), ..title("a", false, 300.0) };
        let (a, _) = render(&[working]);
        let (b, _) = render(&[blocked]);
        assert_ne!(a.last().unwrap().color, b.last().unwrap().color);
    }

    #[test]
    fn a_short_title_is_centered_between_the_left_edge_and_the_close_button() {
        let (_, glyphs) = render(&[title("abcd", true, 400.0)]);
        let close_left = 400.0 - 4.0 - 18.0 - 6.0;
        let label: Vec<_> = glyphs.iter().filter(|glyph| glyph.left < close_left).collect();
        let first = label.first().unwrap();
        let last = label.last().unwrap();
        let middle = (first.left + last.left + last.width) / 2.0;
        let expected = (10.0 + close_left) / 2.0;
        assert!((middle - expected).abs() < 8.0, "{middle} vs {expected}");
    }

    #[test]
    fn a_dot_and_label_are_centered_together_as_one_group() {
        let with_status = PaneTitleView { status: Some(monkeyshell_vt::AgentStatus::Working), ..title("abcd", true, 400.0) };
        let (bg, glyphs) = render(&[with_status]);
        let close_left = 400.0 - 4.0 - 18.0 - 6.0;
        let dot_x = ndc_x(bg.last().unwrap());
        let last = glyphs.iter().rfind(|glyph| glyph.left < close_left).unwrap();
        let group_middle = (dot_x + last.left + last.width) / 2.0;
        let expected = (10.0 + close_left) / 2.0;
        assert!((group_middle - expected).abs() < 8.0, "{group_middle} vs {expected}");
    }

    #[test]
    fn a_branch_draws_a_chip_with_an_icon_and_never_reaches_the_close_button() {
        let plain = title("zsh", true, 400.0);
        let with_branch = PaneTitleView { branch: Some("main"), ..title("zsh", true, 400.0) };
        let (plain_bg, plain_glyphs) = render(&[plain]);
        let (branch_bg, branch_glyphs) = render(&[with_branch]);
        assert_eq!(branch_bg.len(), plain_bg.len() + 1);
        assert!(branch_glyphs.len() > plain_glyphs.len());
        let long = "y".repeat(120);
        let crowded = PaneTitleView { branch: Some("release-branch"), ..title(&long, true, 220.0) };
        let (_, glyphs) = render(&[crowded]);
        let close_left = 220.0 - 4.0 - 18.0;
        let beyond: Vec<_> = glyphs.iter().filter(|g| g.left + g.width > close_left + 1.0 && g.left < close_left).collect();
        assert!(beyond.is_empty());
    }

    #[test]
    fn the_chip_text_is_capped_so_a_long_branch_cannot_swallow_the_title() {
        assert_eq!(pane_title_chip_chars("main", 400.0, 10.0, 16.0), 4);
        let long = "feature/".to_string() + &"x".repeat(80);
        assert!(pane_title_chip_chars(&long, 400.0, 10.0, 16.0) < 30);
        assert_eq!(pane_title_chip_chars("main", 20.0, 10.0, 20.0), 0);
        assert_eq!(pane_title_chip_chars("main", 400.0, 0.0, 20.0), 0);
    }

    #[test]
    fn a_title_with_spaces_does_not_trigger_the_fallback_font_scan() {
        let mut font_system = glyphon::FontSystem::new();
        let metrics = glyphon::Metrics::new(16.0, 20.0);
        let attrs = glyphon::Attrs::new().family(Renderer::resolve_family("monospace"));
        let mut swash_cache = glyphon::SwashCache::new();
        let mut glyph_cache = GlyphCache::default();
        let titles = [title("cargo test -p monkeyshell", true, 600.0)];
        let (_, glyphs) = Renderer::build_pane_titles_render(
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
            600.0,
            monkeyshell_vt::Rgb { r: 0, g: 0, b: 0 },
            monkeyshell_vt::Rgb { r: 255, g: 255, b: 255 },
            monkeyshell_vt::Rgb { r: 128, g: 128, b: 128 },
            monkeyshell_vt::Rgb { r: 60, g: 60, b: 60 },
            &TitleColors::default(),
            &titles,
        );
        assert!(!glyphs.is_empty());
        assert!(!glyph_cache.fallback_families_by_char.contains_key(&' '));
    }

    #[test]
    fn an_empty_or_zero_size_title_bar_draws_nothing() {
        let (bg, glyphs) = render(&[title("x", true, 0.0)]);
        assert!(bg.is_empty() && glyphs.is_empty());
    }

    const T_BG: monkeyshell_vt::Rgb = monkeyshell_vt::Rgb { r: 0, g: 0, b: 0 };
    const T_FG: monkeyshell_vt::Rgb = monkeyshell_vt::Rgb { r: 255, g: 255, b: 255 };
    const T_ACCENT: monkeyshell_vt::Rgb = monkeyshell_vt::Rgb { r: 128, g: 128, b: 128 };

    fn rgb(r: u8, g: u8, b: u8) -> monkeyshell_vt::Rgb {
        monkeyshell_vt::Rgb { r, g, b }
    }

    #[test]
    fn default_title_colors_use_the_chrome_surface_with_two_text_levels() {
        let none = TitleColors::default();
        let palette = ChromeColors::derive(T_BG, T_FG, T_ACCENT);
        let (bg, fg) = pane_title_colors(true, false, T_BG, T_FG, T_ACCENT, &none);
        assert_eq!(bg, palette.s1);
        assert_eq!(fg, palette.text1);
        let (bg, fg) = pane_title_colors(false, false, T_BG, T_FG, T_ACCENT, &none);
        assert_eq!(bg, palette.s1);
        assert_eq!(fg, palette.text3);
        assert_eq!(pane_title_colors(false, true, T_BG, T_FG, T_ACCENT, &none), (bg, fg));
    }

    #[test]
    fn custom_active_and_inactive_colors_replace_the_background() {
        let colors = TitleColors { active: Some(rgb(200, 30, 30)), inactive: Some(rgb(20, 20, 90)), broadcast: None };
        let (active_bg, active_fg) = pane_title_colors(true, false, T_BG, T_FG, T_ACCENT, &colors);
        assert_eq!(active_bg, rgb(200, 30, 30));
        assert_eq!(active_fg, T_FG);
        let (inactive_bg, inactive_fg) = pane_title_colors(false, false, T_BG, T_FG, T_ACCENT, &colors);
        assert_eq!(inactive_bg, rgb(20, 20, 90));
        assert_eq!(inactive_fg, Renderer::blend_rgb(T_FG, inactive_bg, 0.45));
    }

    #[test]
    fn a_light_custom_background_gets_dark_text() {
        let colors = TitleColors { active: Some(rgb(250, 250, 240)), ..TitleColors::default() };
        let (_, fg) = pane_title_colors(true, false, T_BG, T_FG, T_ACCENT, &colors);
        assert_eq!(fg, rgb(0, 0, 0));
    }

    #[test]
    fn the_broadcast_color_wins_over_active_and_inactive_only_while_broadcasting() {
        let colors = TitleColors { active: Some(rgb(1, 1, 1)), inactive: Some(rgb(2, 2, 2)), broadcast: Some(rgb(200, 100, 0)) };
        for focused in [true, false] {
            let (bg, _) = pane_title_colors(focused, true, T_BG, T_FG, T_ACCENT, &colors);
            assert_eq!(bg, rgb(200, 100, 0));
        }
        let (bg, _) = pane_title_colors(true, false, T_BG, T_FG, T_ACCENT, &colors);
        assert_eq!(bg, rgb(1, 1, 1));
    }

    #[test]
    fn title_bars_are_drawn_with_the_computed_background() {
        let (bg, _) = render(&[title("zsh", true, 300.0)]);
        let expected = pane_title_colors(true, false, T_BG, T_FG, T_ACCENT, &TitleColors::default()).0;
        assert_eq!(bg[0].color, Renderer::rgb_to_color(expected, 1.0, false));
    }
}
