use super::*;
use crate::chrome::ChromeColors;
use monkeyshell_ui::scrollbar::{self, Rect, ScrollbarDraw};

fn rounded_quad(
    rect: Rect,
    radius: f32,
    color: monkeyshell_vt::Rgb,
    alpha: f32,
    premultiplied: bool,
    surface: (f32, f32),
) -> Option<QuadInstance> {
    if rect.w <= 0.0 || rect.h <= 0.0 || alpha <= 0.0 {
        return None;
    }
    let radius = radius.min(rect.w / 2.0).min(rect.h / 2.0).max(0.0);
    let (ndc_offset, ndc_size) =
        Renderer::pixel_rect_to_ndc(rect.x, rect.y, rect.w, rect.h, surface.0, surface.1);
    Some(QuadInstance {
        ndc_offset,
        ndc_size,
        color: Renderer::rgb_to_color(color, alpha, premultiplied),
        shape: [radius, rect.w, rect.h, if premultiplied { 1.0 } else { 0.0 }],
    })
}

impl<'window> Renderer<'window> {
    pub fn set_scrollbars(&mut self, scrollbars: Vec<ScrollbarDraw>) {
        self.scrollbars = scrollbars;
    }

    pub(crate) fn scrollbar_quads(
        draws: &[ScrollbarDraw],
        default_bg: monkeyshell_vt::Rgb,
        default_fg: monkeyshell_vt::Rgb,
        accent: monkeyshell_vt::Rgb,
        premultiplied: bool,
        surface: (f32, f32),
    ) -> Vec<QuadInstance> {
        let tone = ChromeColors::derive(default_bg, default_fg, accent).text2;
        let mut quads = Vec::new();
        for draw in draws {
            let paint = scrollbar::paint(tone, accent, draw.hot, draw.dragging, draw.fade);
            let track = draw.geometry.track;
            let radius = track.w / 2.0;
            quads.extend(rounded_quad(track, radius, paint.track.0, paint.track.1, premultiplied, surface));
            for y in &draw.marks {
                let height = scrollbar::MARK_HEIGHT_PX.max(1.0);
                let mark = Rect::new(track.x + 1.0, y - height / 2.0, track.w - 2.0, height);
                quads.extend(rounded_quad(mark, 1.0, paint.mark.0, paint.mark.1, premultiplied, surface));
            }
            quads.extend(rounded_quad(draw.geometry.thumb, radius, paint.thumb.0, paint.thumb.1, premultiplied, surface));
        }
        quads
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use monkeyshell_ui::scrollbar::Geometry;

    fn draw(hot: bool, dragging: bool, fade: f32, marks: Vec<f32>) -> ScrollbarDraw {
        ScrollbarDraw {
            geometry: Geometry {
                track: Rect::new(680.0, 52.0, 8.0, 396.0),
                thumb: Rect::new(680.0, 100.0, 8.0, 60.0),
                zone: Rect::new(676.0, 50.0, 14.0, 400.0),
            },
            marks,
            hot,
            dragging,
            fade,
        }
    }

    fn quads(draws: &[ScrollbarDraw]) -> Vec<QuadInstance> {
        let bg = monkeyshell_vt::Rgb { r: 10, g: 10, b: 10 };
        let fg = monkeyshell_vt::Rgb { r: 220, g: 220, b: 220 };
        let accent = monkeyshell_vt::Rgb { r: 80, g: 140, b: 250 };
        Renderer::scrollbar_quads(draws, bg, fg, accent, false, (800.0, 500.0))
    }

    #[test]
    fn a_bar_is_a_rounded_track_and_a_rounded_thumb() {
        let out = quads(&[draw(false, false, 1.0, vec![])]);
        assert_eq!(out.len(), 2);
        assert!(out.iter().all(|quad| quad.shape[0] > 0.0));
        assert!((out[0].shape[0] - 4.0).abs() < 0.01);
        assert!(out[1].color[3] > out[0].color[3]);
    }

    #[test]
    fn each_mark_adds_one_small_quad_between_the_track_and_the_thumb() {
        let out = quads(&[draw(false, false, 1.0, vec![120.0, 300.0])]);
        assert_eq!(out.len(), 4);
        assert!(out[1].shape[2] < out[3].shape[2]);
    }

    #[test]
    fn a_fully_faded_bar_draws_nothing() {
        assert!(quads(&[draw(false, false, 0.0, vec![200.0])]).is_empty());
    }

    #[test]
    fn hover_and_drag_make_the_thumb_more_opaque() {
        let idle = quads(&[draw(false, false, 1.0, vec![])]);
        let hot = quads(&[draw(true, false, 1.0, vec![])]);
        let drag = quads(&[draw(true, true, 1.0, vec![])]);
        assert!(hot[1].color[3] > idle[1].color[3]);
        assert!(drag[1].color[3] > hot[1].color[3]);
    }

    #[test]
    fn several_panes_each_get_their_own_bar() {
        let out = quads(&[draw(false, false, 1.0, vec![]), draw(true, false, 1.0, vec![])]);
        assert_eq!(out.len(), 4);
    }
}
