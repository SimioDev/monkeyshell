use std::sync::OnceLock;

use egui::epaint::PathShape;
use egui::{Color32, Painter, Pos2, Rect, Response, Sense, Shape, Stroke, Ui, Vec2, pos2, vec2};

use crate::metrics;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Icon {
    Plus,
    X,
    ChevronRight,
    ChevronUp,
    ChevronDown,
    Search,
    SplitVertical,
    SplitHorizontal,
    Copy,
    Paste,
    Select,
    Trash,
    Branch,
    Sparkle,
    Sliders,
    Terminal,
    Check,
    File,
    Pulse,
    Warn,
    Layout,
    Plug,
    Keyboard,
    Info,
    Drop,
    User,
    Refresh,
    ArrowUp,
    ArrowDown,
    Return,
    Zoom,
    Broadcast,
    Rename,
    Folder,
    Worktree,
    Upload,
    Bell,
    Tab,
    Server,
}

pub const ALL: [Icon; 39] = [
    Icon::Plus,
    Icon::X,
    Icon::ChevronRight,
    Icon::ChevronUp,
    Icon::ChevronDown,
    Icon::Search,
    Icon::SplitVertical,
    Icon::SplitHorizontal,
    Icon::Copy,
    Icon::Paste,
    Icon::Select,
    Icon::Trash,
    Icon::Branch,
    Icon::Sparkle,
    Icon::Sliders,
    Icon::Terminal,
    Icon::Check,
    Icon::File,
    Icon::Pulse,
    Icon::Warn,
    Icon::Layout,
    Icon::Plug,
    Icon::Keyboard,
    Icon::Info,
    Icon::Drop,
    Icon::User,
    Icon::Refresh,
    Icon::ArrowUp,
    Icon::ArrowDown,
    Icon::Return,
    Icon::Zoom,
    Icon::Broadcast,
    Icon::Rename,
    Icon::Folder,
    Icon::Worktree,
    Icon::Upload,
    Icon::Bell,
    Icon::Tab,
    Icon::Server,
];

#[derive(Debug, Clone, Copy)]
enum Prim {
    Path(&'static str),
    Circle(f32, f32, f32),
    Rect(f32, f32, f32, f32, f32),
    DashedRect(f32, f32, f32, f32, f32),
}

fn prims(icon: Icon) -> &'static [Prim] {
    use Prim::{Circle, DashedRect, Path, Rect as R};
    match icon {
        Icon::Plus => &[Path("M8 3.5v9M3.5 8h9")],
        Icon::X => &[Path("M4 4l8 8M12 4l-8 8")],
        Icon::ChevronRight => &[Path("M6 3.5L10.5 8 6 12.5")],
        Icon::ChevronUp => &[Path("M3.5 10L8 5.5 12.5 10")],
        Icon::ChevronDown => &[Path("M3.5 6L8 10.5 12.5 6")],
        Icon::Search => &[Circle(7.0, 7.0, 4.25), Path("M10.2 10.2l3.3 3.3")],
        Icon::SplitVertical => &[R(2.0, 3.0, 12.0, 10.0, 2.0), Path("M8 3v10")],
        Icon::SplitHorizontal => &[R(2.0, 3.0, 12.0, 10.0, 2.0), Path("M2 8h12")],
        Icon::Copy => &[
            R(5.5, 5.5, 8.0, 8.0, 1.75),
            Path(
                "M10.5 5.5V4.25a1.75 1.75 0 0 0-1.75-1.75h-4.5A1.75 1.75 0 0 0 2.5 4.25v4.5c0 .97.78 1.75 1.75 1.75H5.5",
            ),
        ],
        Icon::Paste => &[R(3.5, 3.0, 9.0, 10.5, 2.0), R(6.0, 1.75, 4.0, 2.5, 1.0)],
        Icon::Select => &[DashedRect(2.5, 2.5, 11.0, 11.0, 2.0)],
        Icon::Trash => &[Path("M3 4.5h10M6.5 4.5V3h3v1.5M4.5 4.5l.6 8.5h5.8l.6-8.5")],
        Icon::Branch => &[
            Circle(5.0, 3.75, 1.5),
            Circle(5.0, 12.25, 1.5),
            Circle(11.0, 6.25, 1.5),
            Path("M5 5.25v5.5M11 7.75c0 2-1.5 3-6 3.5"),
        ],
        Icon::Sparkle => &[
            Path(
                "M8 1.75c.45 3.4 1.9 4.85 5.25 5.25-3.35.4-4.8 1.85-5.25 5.25C7.55 8.85 6.1 7.4 2.75 7 6.1 6.6 7.55 5.15 8 1.75z",
            ),
            Path("M12.5 11.5v3M11 13h3"),
        ],
        Icon::Sliders => &[
            Path("M2.5 5h5.5M11 5h2.5M2.5 11h2.5M8 11h5.5"),
            Circle(9.5, 5.0, 1.5),
            Circle(6.5, 11.0, 1.5),
        ],
        Icon::Terminal => &[
            R(1.75, 2.75, 12.5, 10.5, 2.0),
            Path("M4.75 6.25L7 8l-2.25 1.75M8.5 10h2.75"),
        ],
        Icon::Check => &[Path("M3.5 8.5l3 3 6-7")],
        Icon::File => &[Path("M4 2.5h5l3 3v8H4z"), Path("M9 2.5v3h3")],
        Icon::Pulse => &[Path("M1.75 8h3l1.5-4.5 3 9L11 8h3.25")],
        Icon::Warn => &[Path("M8 2.5l6 10.5H2z"), Path("M8 6.5v3M8 11.25v.01")],
        Icon::Layout => &[R(2.0, 3.0, 12.0, 10.0, 2.0), Path("M6 3v10M6 8h8")],
        Icon::Plug => &[Path(
            "M6 2v3.25M10 2v3.25M4.25 5.25h7.5V8a3.75 3.75 0 0 1-7.5 0zM8 11.75V14",
        )],
        Icon::Keyboard => &[
            R(1.5, 3.75, 13.0, 8.5, 2.0),
            Path("M4.5 6.75h.01M7 6.75h.01M9.5 6.75h.01M12 6.75h.01M5 9.5h6"),
        ],
        Icon::Info => &[Circle(8.0, 8.0, 6.0), Path("M8 7.25v3.5M8 5.2v.01")],
        Icon::Drop => &[Path(
            "M8 2c2.6 3.1 4.1 4.9 4.1 7.1a4.1 4.1 0 0 1-8.2 0C3.9 6.9 5.4 5.1 8 2z",
        )],
        Icon::User => &[
            Circle(8.0, 5.5, 2.75),
            Path("M2.75 13.5c.6-2.6 2.6-3.9 5.25-3.9s4.65 1.3 5.25 3.9"),
        ],
        Icon::Refresh => &[Path("M13 8a5 5 0 1 1-1.5-3.55M13 2.75V5.5h-2.75")],
        Icon::ArrowUp => &[Path("M8 13V3.5M4 7.25L8 3.25l4 4")],
        Icon::ArrowDown => &[Path("M8 3v9.5M4 8.75l4 4 4-4")],
        Icon::Return => &[Path(
            "M13 3.5v4a1.5 1.5 0 0 1-1.5 1.5H3M5.75 6.25L3 9l2.75 2.75",
        )],
        Icon::Zoom => &[Path(
            "M2.5 6V2.5H6M10 2.5h3.5V6M13.5 10v3.5H10M6 13.5H2.5V10",
        )],
        Icon::Broadcast => &[
            Circle(8.0, 8.0, 1.5),
            Path(
                "M4.9 4.9a4.4 4.4 0 0 0 0 6.2M11.1 4.9a4.4 4.4 0 0 1 0 6.2M2.9 2.9a7.2 7.2 0 0 0 0 10.2M13.1 2.9a7.2 7.2 0 0 1 0 10.2",
            ),
        ],
        Icon::Rename => &[Path("M2.5 13.5h3L13 6l-3-3-7.5 7.5zM9 4l3 3")],
        Icon::Folder => &[Path(
            "M1.75 4.5a1.5 1.5 0 0 1 1.5-1.5h3l1.5 1.75h4.5a1.5 1.5 0 0 1 1.5 1.5V11.5a1.5 1.5 0 0 1-1.5 1.5H3.25a1.5 1.5 0 0 1-1.5-1.5z",
        )],
        Icon::Worktree => &[
            Circle(4.5, 3.75, 1.5),
            Circle(4.5, 12.25, 1.5),
            Path("M4.5 5.25v5.5M8.5 8.5h5M11 6v5"),
        ],
        Icon::Upload => &[Path(
            "M8 10.5V2.75M4.75 5.75L8 2.5l3.25 3.25M2.5 10.5v2a1 1 0 0 0 1 1h9a1 1 0 0 0 1-1v-2",
        )],
        Icon::Bell => &[Path("M4 11.5V7a4 4 0 0 1 8 0v4.5l1 1H3zM6.5 14.25h3")],
        Icon::Server => &[
            R(2.0, 2.5, 12.0, 4.25, 1.5),
            R(2.0, 9.25, 12.0, 4.25, 1.5),
            Path("M4.75 4.625h.01M4.75 11.375h.01M8.5 4.625h3M8.5 11.375h3"),
        ],
        Icon::Tab => &[Path(
            "M2 12.5v-8a1.5 1.5 0 0 1 1.5-1.5h3.25l1 1.5h4.75a1.5 1.5 0 0 1 1.5 1.5v6.5a1.5 1.5 0 0 1-1.5 1.5h-9A1.5 1.5 0 0 1 2 12.5z",
        )],
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Poly {
    pub points: Vec<[f32; 2]>,
    pub closed: bool,
    pub dashed: bool,
}

struct PathParser<'a> {
    chars: &'a [u8],
    at: usize,
}

impl PathParser<'_> {
    fn skip_separators(&mut self) {
        while self.at < self.chars.len()
            && (self.chars[self.at] == b' ' || self.chars[self.at] == b',')
        {
            self.at += 1;
        }
    }

    fn peek_command(&mut self) -> Option<u8> {
        self.skip_separators();
        self.chars
            .get(self.at)
            .copied()
            .filter(u8::is_ascii_alphabetic)
    }

    fn has_number(&mut self) -> bool {
        self.skip_separators();
        self.chars
            .get(self.at)
            .is_some_and(|c| c.is_ascii_digit() || *c == b'-' || *c == b'.')
    }

    fn number(&mut self) -> Option<f32> {
        self.skip_separators();
        let start = self.at;
        if self.chars.get(self.at) == Some(&b'-') {
            self.at += 1;
        }
        let mut seen_dot = false;
        while let Some(&c) = self.chars.get(self.at) {
            if c.is_ascii_digit() {
                self.at += 1;
            } else if c == b'.' && !seen_dot {
                seen_dot = true;
                self.at += 1;
            } else {
                break;
            }
        }
        std::str::from_utf8(&self.chars[start..self.at])
            .ok()?
            .parse()
            .ok()
    }

    fn flag(&mut self) -> Option<bool> {
        self.skip_separators();
        let c = *self.chars.get(self.at)?;
        self.at += 1;
        Some(c == b'1')
    }
}

fn arc_points(
    from: [f32; 2],
    radii: [f32; 2],
    rotation: f32,
    large: bool,
    sweep: bool,
    to: [f32; 2],
) -> Vec<[f32; 2]> {
    let (x1, y1) = (f64::from(from[0]), f64::from(from[1]));
    let (x2, y2) = (f64::from(to[0]), f64::from(to[1]));
    let (mut rx, mut ry) = (f64::from(radii[0]).abs(), f64::from(radii[1]).abs());
    if (x1 - x2).abs() < 1e-9 && (y1 - y2).abs() < 1e-9 {
        return Vec::new();
    }
    if rx < 1e-9 || ry < 1e-9 {
        return vec![to];
    }
    let phi = f64::from(rotation).to_radians();
    let (cos_phi, sin_phi) = (phi.cos(), phi.sin());
    let dx = (x1 - x2) / 2.0;
    let dy = (y1 - y2) / 2.0;
    let x1p = cos_phi * dx + sin_phi * dy;
    let y1p = -sin_phi * dx + cos_phi * dy;
    let lambda = x1p * x1p / (rx * rx) + y1p * y1p / (ry * ry);
    if lambda > 1.0 {
        let scale = lambda.sqrt();
        rx *= scale;
        ry *= scale;
    }
    let numerator = rx * rx * ry * ry - rx * rx * y1p * y1p - ry * ry * x1p * x1p;
    let denominator = rx * rx * y1p * y1p + ry * ry * x1p * x1p;
    let mut factor = if denominator.abs() < 1e-12 {
        0.0
    } else {
        (numerator / denominator).max(0.0).sqrt()
    };
    if large == sweep {
        factor = -factor;
    }
    let cxp = factor * rx * y1p / ry;
    let cyp = -factor * ry * x1p / rx;
    let cx = cos_phi * cxp - sin_phi * cyp + (x1 + x2) / 2.0;
    let cy = sin_phi * cxp + cos_phi * cyp + (y1 + y2) / 2.0;
    let angle = |ux: f64, uy: f64, vx: f64, vy: f64| -> f64 {
        let dot = ux * vx + uy * vy;
        let len = (ux * ux + uy * uy).sqrt() * (vx * vx + vy * vy).sqrt();
        let mut a = (dot / len).clamp(-1.0, 1.0).acos();
        if ux * vy - uy * vx < 0.0 {
            a = -a;
        }
        a
    };
    let theta1 = angle(1.0, 0.0, (x1p - cxp) / rx, (y1p - cyp) / ry);
    let mut delta = angle(
        (x1p - cxp) / rx,
        (y1p - cyp) / ry,
        (-x1p - cxp) / rx,
        (-y1p - cyp) / ry,
    );
    if !sweep && delta > 0.0 {
        delta -= std::f64::consts::TAU;
    } else if sweep && delta < 0.0 {
        delta += std::f64::consts::TAU;
    }
    let steps = ((delta.abs() / (std::f64::consts::PI / 12.0)).ceil() as usize).max(2);
    (1..=steps)
        .map(|i| {
            let t = theta1 + delta * i as f64 / steps as f64;
            let (ex, ey) = (rx * t.cos(), ry * t.sin());
            [
                (cos_phi * ex - sin_phi * ey + cx) as f32,
                (sin_phi * ex + cos_phi * ey + cy) as f32,
            ]
        })
        .collect()
}

pub fn parse_path(data: &str) -> Vec<Poly> {
    let mut parser = PathParser {
        chars: data.as_bytes(),
        at: 0,
    };
    let mut polys: Vec<Poly> = Vec::new();
    let mut current: Vec<[f32; 2]> = Vec::new();
    let mut pos = [0.0_f32, 0.0_f32];
    let mut start = pos;
    let mut command = b' ';

    fn flush(polys: &mut Vec<Poly>, current: &mut Vec<[f32; 2]>, closed: bool) {
        if current.len() >= 2 || (current.len() == 1 && closed) {
            polys.push(Poly {
                points: std::mem::take(current),
                closed,
                dashed: false,
            });
        } else {
            current.clear();
        }
    }

    while parser.at < parser.chars.len() {
        if let Some(next) = parser.peek_command() {
            parser.at += 1;
            command = next;
            if command == b'Z' || command == b'z' {
                flush(&mut polys, &mut current, true);
                pos = start;
                continue;
            }
        } else if !parser.has_number() {
            break;
        }
        let relative = command.is_ascii_lowercase();
        let base = if relative { pos } else { [0.0, 0.0] };
        match command.to_ascii_uppercase() {
            b'M' => {
                let (Some(x), Some(y)) = (parser.number(), parser.number()) else {
                    break;
                };
                flush(&mut polys, &mut current, false);
                pos = [base[0] + x, base[1] + y];
                start = pos;
                current.push(pos);
                command = if relative { b'l' } else { b'L' };
            }
            b'L' => {
                let (Some(x), Some(y)) = (parser.number(), parser.number()) else {
                    break;
                };
                pos = [base[0] + x, base[1] + y];
                current.push(pos);
            }
            b'H' => {
                let Some(x) = parser.number() else { break };
                pos = [base[0] + x, pos[1]];
                current.push(pos);
            }
            b'V' => {
                let Some(y) = parser.number() else { break };
                pos = [pos[0], base[1] + y];
                current.push(pos);
            }
            b'C' => {
                let mut v = [0.0_f32; 6];
                let mut ok = true;
                for slot in &mut v {
                    match parser.number() {
                        Some(n) => *slot = n,
                        None => ok = false,
                    }
                }
                if !ok {
                    break;
                }
                let p0 = pos;
                let p1 = [base[0] + v[0], base[1] + v[1]];
                let p2 = [base[0] + v[2], base[1] + v[3]];
                let p3 = [base[0] + v[4], base[1] + v[5]];
                for i in 1..=8 {
                    let t = i as f32 / 8.0;
                    let u = 1.0 - t;
                    let point = |k: usize| {
                        u * u * u * p0[k]
                            + 3.0 * u * u * t * p1[k]
                            + 3.0 * u * t * t * p2[k]
                            + t * t * t * p3[k]
                    };
                    current.push([point(0), point(1)]);
                }
                pos = p3;
            }
            b'A' => {
                let (Some(rx), Some(ry), Some(rot)) =
                    (parser.number(), parser.number(), parser.number())
                else {
                    break;
                };
                let (Some(large), Some(sweep)) = (parser.flag(), parser.flag()) else {
                    break;
                };
                let (Some(x), Some(y)) = (parser.number(), parser.number()) else {
                    break;
                };
                let to = [base[0] + x, base[1] + y];
                current.extend(arc_points(pos, [rx, ry], rot, large, sweep, to));
                pos = to;
            }
            _ => break,
        }
    }
    flush(&mut polys, &mut current, false);
    polys
}

fn circle_points(cx: f32, cy: f32, r: f32) -> Vec<[f32; 2]> {
    (0..24)
        .map(|i| {
            let t = i as f32 / 24.0 * std::f32::consts::TAU;
            [cx + r * t.cos(), cy + r * t.sin()]
        })
        .collect()
}

fn rect_points(x: f32, y: f32, w: f32, h: f32, r: f32) -> Vec<[f32; 2]> {
    let r = r.min(w / 2.0).min(h / 2.0);
    let corners = [
        (x + w - r, y + r, -90.0_f32),
        (x + w - r, y + h - r, 0.0),
        (x + r, y + h - r, 90.0),
        (x + r, y + r, 180.0),
    ];
    let mut out = Vec::new();
    for (cx, cy, start) in corners {
        for i in 0..=4 {
            let t = (start + 90.0 * i as f32 / 4.0).to_radians();
            out.push([cx + r * t.cos(), cy + r * t.sin()]);
        }
    }
    out
}

pub fn polys(icon: Icon) -> Vec<Poly> {
    let mut out = Vec::new();
    for prim in prims(icon) {
        match *prim {
            Prim::Path(data) => out.extend(parse_path(data)),
            Prim::Circle(cx, cy, r) => out.push(Poly {
                points: circle_points(cx, cy, r),
                closed: true,
                dashed: false,
            }),
            Prim::Rect(x, y, w, h, r) => out.push(Poly {
                points: rect_points(x, y, w, h, r),
                closed: true,
                dashed: false,
            }),
            Prim::DashedRect(x, y, w, h, r) => {
                let mut points = rect_points(x, y, w, h, r);
                points.push(points[0]);
                out.push(Poly {
                    points,
                    closed: false,
                    dashed: true,
                });
            }
        }
    }
    out
}

fn cached(icon: Icon) -> &'static [Poly] {
    static CACHE: OnceLock<Vec<Vec<Poly>>> = OnceLock::new();
    let index = ALL
        .iter()
        .position(|candidate| *candidate == icon)
        .unwrap_or(0);
    &CACHE.get_or_init(|| ALL.iter().map(|icon| polys(*icon)).collect())[index]
}

pub fn paint_in(painter: &Painter, rect: Rect, icon: Icon, color: Color32) {
    let scale = rect.width().min(rect.height()) / metrics::ICON;
    let origin = rect.center() - vec2(metrics::ICON, metrics::ICON) * 0.5 * scale;
    let width = (1.5 * scale).max(1.0);
    let stroke = Stroke::new(width, color);
    let map = |p: &[f32; 2]| -> Pos2 { origin + vec2(p[0], p[1]) * scale };
    for poly in cached(icon) {
        let points: Vec<Pos2> = poly.points.iter().map(map).collect();
        let is_dot = points.len() >= 2
            && points
                .windows(2)
                .all(|w| (w[0] - w[1]).length() < 0.05 * scale);
        if is_dot {
            painter.circle_filled(points[0], width / 2.0, color);
        } else if poly.dashed {
            painter.extend(Shape::dashed_line(
                &points,
                stroke,
                2.2 * scale,
                2.2 * scale,
            ));
        } else if poly.closed {
            painter.add(PathShape::closed_line(points, stroke));
        } else {
            painter.add(PathShape::line(points, stroke));
        }
    }
}

pub fn icon(ui: &mut Ui, icon: Icon, size: f32, color: Color32) -> Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
    if ui.is_rect_visible(rect) {
        paint_in(ui.painter(), rect, icon, color);
    }
    response
}

pub fn bounds(icon: Icon) -> Option<Rect> {
    let mut rect: Option<Rect> = None;
    for poly in polys(icon) {
        for p in poly.points {
            let point = pos2(p[0], p[1]);
            rect = Some(match rect {
                Some(r) => r.union(Rect::from_min_max(point, point)),
                None => Rect::from_min_max(point, point),
            });
        }
    }
    rect
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn straight_commands_parse_absolute_and_relative() {
        let polys = parse_path("M8 3.5v9M3.5 8h9");
        assert_eq!(polys.len(), 2);
        assert_eq!(polys[0].points, vec![[8.0, 3.5], [8.0, 12.5]]);
        assert_eq!(polys[1].points, vec![[3.5, 8.0], [12.5, 8.0]]);
    }

    #[test]
    fn implicit_lineto_after_move_and_close_are_handled() {
        let polys = parse_path("M4 2.5h5l3 3v8H4z");
        assert_eq!(polys.len(), 1);
        assert!(polys[0].closed);
        assert_eq!(polys[0].points.first(), Some(&[4.0, 2.5]));
        assert_eq!(polys[0].points[2], [12.0, 5.5]);
        let polys = parse_path("M6 3.5L10.5 8 6 12.5");
        assert_eq!(polys[0].points, vec![[6.0, 3.5], [10.5, 8.0], [6.0, 12.5]]);
    }

    #[test]
    fn arcs_end_exactly_at_the_requested_point_and_stay_on_the_circle() {
        let polys = parse_path("M13 8a5 5 0 1 1-1.5-3.55");
        let points = &polys[0].points;
        let last = points[points.len() - 1];
        assert!((last[0] - 11.5).abs() < 1e-3 && (last[1] - 4.45).abs() < 1e-3);
        let center = [8.0_f32, 8.0_f32];
        for p in points {
            let d = ((p[0] - center[0]).powi(2) + (p[1] - center[1]).powi(2)).sqrt();
            assert!((d - 5.0).abs() < 0.05, "{p:?} is {d} from the center");
        }
    }

    #[test]
    fn zero_length_segments_survive_as_dots() {
        let polys = parse_path("M8 7.25v3.5M8 5.2v.01");
        assert_eq!(polys.len(), 2);
        assert!((polys[1].points[0][1] - polys[1].points[1][1]).abs() < 0.02);
    }

    #[test]
    fn malformed_path_data_never_panics() {
        for data in [
            "",
            "M",
            "M1",
            "L5",
            "a1 2 3",
            "Mx y",
            "M1 1 A5 5 0 2 2",
            "M0 0 Q1 1",
            "zzz",
            "M1,1,2",
            "M1 1 C",
        ] {
            let _ = parse_path(data);
        }
    }

    #[test]
    fn every_icon_has_geometry_inside_the_16_pixel_grid() {
        for icon in ALL {
            let rect = bounds(icon).unwrap_or_else(|| panic!("{icon:?} is empty"));
            assert!(rect.min.x >= 0.0 && rect.min.y >= 0.0, "{icon:?} {rect:?}");
            assert!(
                rect.max.x <= 16.0 && rect.max.y <= 16.0,
                "{icon:?} {rect:?}"
            );
            assert!(
                rect.width() >= 3.0 && rect.height() >= 3.0,
                "{icon:?} {rect:?}"
            );
        }
    }

    #[test]
    fn the_icon_list_has_no_duplicates() {
        for (i, a) in ALL.iter().enumerate() {
            for b in &ALL[i + 1..] {
                assert_ne!(a, b);
            }
        }
        assert_eq!(ALL.len(), 39);
    }

    #[test]
    fn painting_every_icon_emits_shapes_without_panicking() {
        let ctx = egui::Context::default();
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            for icon in ALL {
                let (rect, _) = ui.allocate_exact_size(Vec2::splat(16.0), Sense::hover());
                paint_in(ui.painter(), rect, icon, Color32::WHITE);
            }
        });
        output.textures_delta.clear();
        assert!(output.shapes.len() >= ALL.len());
    }
}
