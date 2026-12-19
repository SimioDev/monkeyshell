use winit::dpi::PhysicalSize;
use winit::window::Fullscreen;

use crate::cli::{Geometry, LaunchRequest};
use crate::tab_bar::tab_bar_height;

#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct WindowPlan {
    pub(crate) maximize: bool,
    pub(crate) fullscreen: bool,
    pub(crate) borderless: bool,
    pub(crate) geometry: Option<Geometry>,
    pub(crate) title: Option<String>,
}

impl WindowPlan {
    pub(crate) fn from_request(request: &LaunchRequest) -> WindowPlan {
        WindowPlan {
            maximize: request.maximize,
            fullscreen: request.fullscreen,
            borderless: request.borderless,
            geometry: request.geometry,
            title: request.title.clone(),
        }
    }

    pub(crate) fn wants_geometry_position(&self) -> bool {
        matches!(self.geometry, Some(Geometry::Cells { position: Some(_), .. }))
    }

    pub(crate) fn fullscreen_mode(&self) -> Option<Fullscreen> {
        self.fullscreen.then_some(Fullscreen::Borderless(None))
    }
}

const SIZE_MARGIN_PX: f32 = 1.0;

pub(crate) fn grid_to_size(rows: u16, cols: u16, cell_size: (f32, f32), chrome_cell_height: f32) -> (u32, u32) {
    let padding = 2.0 * monkeyshell_renderer::CONTENT_PADDING_PX;
    let width = (cols as f32 * cell_size.0 + padding + SIZE_MARGIN_PX).ceil();
    let height = (rows as f32 * cell_size.1 + padding + tab_bar_height(chrome_cell_height) + SIZE_MARGIN_PX).ceil();
    (width as u32, height as u32)
}

pub(crate) fn startup_size(
    plan: &WindowPlan,
    cell_size: (f32, f32),
    chrome_cell_height: f32,
    scale_factor: f64,
) -> Option<PhysicalSize<u32>> {
    if plan.maximize || plan.fullscreen {
        return None;
    }
    match plan.geometry? {
        Geometry::Cells { cols, rows, .. } => {
            let (width, height) = grid_to_size(rows, cols, cell_size, chrome_cell_height);
            Some(PhysicalSize::new(width, height))
        }
        Geometry::Pixels { width, height } => {
            let scale = if scale_factor.is_finite() && scale_factor > 0.0 { scale_factor } else { 1.0 };
            Some(PhysicalSize::new(
                ((width as f64 * scale).round() as u32).max(1),
                ((height as f64 * scale).round() as u32).max(1),
            ))
        }
    }
}

pub(crate) fn fullscreen_target(currently_fullscreen: bool) -> Option<Fullscreen> {
    if currently_fullscreen { None } else { Some(Fullscreen::Borderless(None)) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::size_to_grid;

    fn cells(cols: u16, rows: u16) -> WindowPlan {
        WindowPlan { geometry: Some(Geometry::Cells { cols, rows, position: None }), ..WindowPlan::default() }
    }

    #[test]
    fn grid_to_size_is_the_inverse_of_size_to_grid_for_many_cell_metrics() {
        let metrics = [(7.0, 15.0), (8.4, 17.3), (9.0, 18.0), (10.5, 21.25), (13.2, 27.9), (6.1, 12.7), (16.0, 33.0)];
        for cell in metrics {
            for (rows, cols) in [(1u16, 2u16), (24, 80), (30, 100), (50, 212), (500, 1000)] {
                let (width, height) = grid_to_size(rows, cols, cell, 18.0);
                let inner_width = width as f32 - 2.0 * monkeyshell_renderer::CONTENT_PADDING_PX;
                let inner_height = height as f32 - 2.0 * monkeyshell_renderer::CONTENT_PADDING_PX - tab_bar_height(18.0);
                assert_eq!(size_to_grid(inner_width as u32, inner_height as u32, cell), (rows, cols), "{cell:?} {rows}x{cols}");
            }
        }
    }

    #[test]
    fn a_cell_geometry_becomes_a_physical_size() {
        let size = startup_size(&cells(100, 30), (9.0, 18.0), 18.0, 1.0).unwrap();
        let (width, height) = grid_to_size(30, 100, (9.0, 18.0), 18.0);
        assert_eq!((size.width, size.height), (width, height));
    }

    #[test]
    fn a_pixel_geometry_is_scaled_by_the_scale_factor() {
        let plan = WindowPlan { geometry: Some(Geometry::Pixels { width: 800, height: 600 }), ..WindowPlan::default() };
        let size = startup_size(&plan, (9.0, 18.0), 18.0, 2.0).unwrap();
        assert_eq!((size.width, size.height), (1600, 1200));
    }

    #[test]
    fn a_broken_scale_factor_falls_back_to_one() {
        let plan = WindowPlan { geometry: Some(Geometry::Pixels { width: 800, height: 600 }), ..WindowPlan::default() };
        for scale in [0.0, -1.0, f64::NAN, f64::INFINITY] {
            let size = startup_size(&plan, (9.0, 18.0), 18.0, scale).unwrap();
            assert_eq!((size.width, size.height), (800, 600));
        }
    }

    #[test]
    fn maximize_and_fullscreen_win_over_the_geometry() {
        let mut plan = cells(100, 30);
        plan.maximize = true;
        assert!(startup_size(&plan, (9.0, 18.0), 18.0, 1.0).is_none());
        plan.maximize = false;
        plan.fullscreen = true;
        assert!(startup_size(&plan, (9.0, 18.0), 18.0, 1.0).is_none());
    }

    #[test]
    fn no_geometry_means_no_requested_size() {
        assert!(startup_size(&WindowPlan::default(), (9.0, 18.0), 18.0, 1.0).is_none());
    }

    #[test]
    fn the_plan_is_built_from_the_request_and_detects_a_position() {
        let request = LaunchRequest {
            maximize: true,
            borderless: true,
            title: Some("x".into()),
            geometry: Some(Geometry::Cells { cols: 80, rows: 24, position: Some((5, 5)) }),
            ..LaunchRequest::default()
        };
        let plan = WindowPlan::from_request(&request);
        assert!(plan.maximize && plan.borderless && !plan.fullscreen);
        assert!(plan.wants_geometry_position());
        assert!(!cells(80, 24).wants_geometry_position());
        assert_eq!(plan.title.as_deref(), Some("x"));
    }

    #[test]
    fn fullscreen_mode_only_when_requested() {
        assert!(WindowPlan::default().fullscreen_mode().is_none());
        assert!(WindowPlan { fullscreen: true, ..WindowPlan::default() }.fullscreen_mode().is_some());
    }

    #[test]
    fn the_toggle_target_alternates() {
        assert!(fullscreen_target(false).is_some());
        assert!(fullscreen_target(true).is_none());
    }
}
