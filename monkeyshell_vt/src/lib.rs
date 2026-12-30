//! Minimal public API around a vendored copy of `alacritty_terminal` 0.25.1's
//! VT100/xterm parsing engine (grid, cell model, ANSI state machine).
//!
//! The vendored sources live under `src/vendored/` (see `vendor/LICENSE` and
//! `vendor/NOTICE` for the upstream Apache-2.0 attribution required for that
//! vendoring). Everything in `vendored` is a private implementation detail;
//! this file is the only public surface callers should depend on.

// The vendored sources address the `vte` crate as `crate::vte` (matching
// upstream alacritty_terminal's own `pub use vte;` at its crate root), so it
// must be reachable under that path here too.
#[allow(clippy::single_component_path_imports)]
use vte;

// The vendored engine carries more surface (selection, vi-mode cursor
// motion, regex search) than this crate's minimal Vt/Cell/Rgb API exposes
// today — it's kept rather than trimmed, matching the vendoring goal of
// being able to grow into it later without re-fetching upstream. `dead_code`
// is expected and allowed here rather than upstream code being pruned.
#[allow(dead_code)]
#[path = "vendored/event.rs"]
mod event;
#[allow(dead_code)]
#[path = "vendored/grid/mod.rs"]
mod grid;
#[allow(dead_code)]
#[path = "vendored/index.rs"]
mod index;
#[allow(dead_code, clippy::collapsible_if)]
#[path = "vendored/selection.rs"]
mod selection;
#[allow(dead_code, clippy::collapsible_if, clippy::manual_is_multiple_of)]
#[path = "vendored/term/mod.rs"]
mod term;
#[allow(dead_code)]
#[path = "vendored/vi_mode.rs"]
mod vi_mode;

use std::cell::{Cell as StdCell, RefCell};
use std::rc::Rc;
use std::str;
use std::time::{Duration, Instant};

mod graphics;
mod snapshot;
pub use graphics::{CellSize, Image, Placement};
mod heuristics;
pub use heuristics::{HeuristicProfile, HeuristicTracker};
use heuristics::{AgentSignal, AttentionScanner};

use event::{Event, EventListener};
use grid::Dimensions;
use grid::Scroll as VendoredScroll;
use index::{Column, Line, Point, Side};
use selection::{Selection as VendoredSelection, SelectionType as VendoredSelectionType};
use term::test::TermSize;
use term::{ClipboardType, Config, Term, TermDamage, TermMode};
use vte::ansi::{ClearMode, Color, CursorShape as VteCursorShape, Handler, NamedColor};

/// Plain RGB color: publicly constructible, no alacritty-internal context
/// needed to build one. Re-exported from the vendored engine's own `vte`
/// dependency rather than redefined, so a later `Theme` type can reuse it
/// directly without a conversion layer.
pub use vte::ansi::Rgb;

pub const PALETTE_LEN: usize = 16;

pub const DEFAULT_PALETTE: [Rgb; PALETTE_LEN] = [
    Rgb { r: 0x1d, g: 0x1f, b: 0x21 },
    Rgb { r: 0xcc, g: 0x66, b: 0x66 },
    Rgb { r: 0xb5, g: 0xbd, b: 0x68 },
    Rgb { r: 0xf0, g: 0xc6, b: 0x74 },
    Rgb { r: 0x81, g: 0xa2, b: 0xbe },
    Rgb { r: 0xb2, g: 0x94, b: 0xbb },
    Rgb { r: 0x8a, g: 0xbe, b: 0xb7 },
    Rgb { r: 0xc5, g: 0xc8, b: 0xc6 },
    Rgb { r: 0x66, g: 0x66, b: 0x66 },
    Rgb { r: 0xd5, g: 0x4e, b: 0x53 },
    Rgb { r: 0xb9, g: 0xca, b: 0x4a },
    Rgb { r: 0xe7, g: 0xc5, b: 0x47 },
    Rgb { r: 0x7a, g: 0xa6, b: 0xda },
    Rgb { r: 0xc3, g: 0x97, b: 0xd8 },
    Rgb { r: 0x70, g: 0xc0, b: 0xb1 },
    Rgb { r: 0xea, g: 0xea, b: 0xea },
];

pub fn effective_bold(bold: bool, allow_bold: bool) -> bool {
    bold && allow_bold
}

fn brighten_for_bold(color: Color, bold: bool, bold_is_bright: bool) -> Color {
    if !(bold && bold_is_bright) {
        return color;
    }
    match color {
        Color::Named(named) => match named {
            NamedColor::Black => Color::Named(NamedColor::BrightBlack),
            NamedColor::Red => Color::Named(NamedColor::BrightRed),
            NamedColor::Green => Color::Named(NamedColor::BrightGreen),
            NamedColor::Yellow => Color::Named(NamedColor::BrightYellow),
            NamedColor::Blue => Color::Named(NamedColor::BrightBlue),
            NamedColor::Magenta => Color::Named(NamedColor::BrightMagenta),
            NamedColor::Cyan => Color::Named(NamedColor::BrightCyan),
            NamedColor::White => Color::Named(NamedColor::BrightWhite),
            other => Color::Named(other),
        },
        Color::Indexed(index @ 0..=7) => Color::Indexed(index + 8),
        other => other,
    }
}

/// A single resolved terminal grid cell: character plus concrete colors.
///
/// Colors are always resolved to a concrete `Rgb` here (never left as a
/// palette index or named color) so callers never need engine-internal
/// context to render a cell.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cell {
    pub c: char,
    pub fg: Rgb,
    pub bg: Rgb,
    pub inverse: bool,
    pub wide_spacer: bool,
    pub selected: bool,
    pub bold: bool,
    pub underline: bool,
    pub dim: bool,
    pub hidden: bool,
    pub italic: bool,
    pub strikeout: bool,
    pub search_match: bool,
    pub search_active_match: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SearchMatch {
    pub absolute_line: i64,
    pub start_col: u16,
    pub end_col: u16,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Damage {
    Full,
    Partial(Vec<(u16, u16, u16)>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scroll {
    Delta(i32),
    PageUp,
    PageDown,
    Top,
    Bottom,
}

const FALLBACK_FOREGROUND: Rgb = Rgb {
    r: 0xd3,
    g: 0xd7,
    b: 0xcf,
};
const FALLBACK_BACKGROUND: Rgb = Rgb {
    r: 0x00,
    g: 0x00,
    b: 0x00,
};

impl Default for Cell {
    fn default() -> Self {
        Cell {
            c: ' ',
            fg: resolve_color(
                Color::Named(NamedColor::Foreground),
                FALLBACK_FOREGROUND,
                FALLBACK_BACKGROUND,
                &DEFAULT_PALETTE,
            ),
            bg: resolve_color(
                Color::Named(NamedColor::Background),
                FALLBACK_FOREGROUND,
                FALLBACK_BACKGROUND,
                &DEFAULT_PALETTE,
            ),
            inverse: false,
            wide_spacer: false,
            selected: false,
            bold: false,
            underline: false,
            dim: false,
            hidden: false,
            italic: false,
            strikeout: false,
            search_match: false,
            search_active_match: false,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum AgentStatus {
    #[default]
    Idle,
    Working,
    Done,
    Blocked,
    Error,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CursorShape {
    Block,
    HollowBlock,
    Beam,
    Underline,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SelectionKind {
    Simple,
    Block,
    Semantic,
    Lines,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CellEdge {
    Left,
    Right,
}

fn to_vendored_selection_type(kind: SelectionKind) -> VendoredSelectionType {
    match kind {
        SelectionKind::Simple => VendoredSelectionType::Simple,
        SelectionKind::Block => VendoredSelectionType::Block,
        SelectionKind::Semantic => VendoredSelectionType::Semantic,
        SelectionKind::Lines => VendoredSelectionType::Lines,
    }
}

fn to_vendored_side(edge: CellEdge) -> Side {
    match edge {
        CellEdge::Left => Side::Left,
        CellEdge::Right => Side::Right,
    }
}

#[derive(Clone, Default)]
struct TermEventSink {
    bell: Rc<StdCell<bool>>,
    title: Rc<RefCell<Option<String>>>,
    clipboard_store: Rc<RefCell<Option<String>>>,
    pty_write: Rc<RefCell<Vec<u8>>>,
}

const AGENT_STATUS_OSC_CODE: &[u8] = b"7501";
const AGENT_STATUS_PROBE_PAYLOAD: &[u8] = b"?";
const AGENT_STATUS_PROBE_REPLY: &[u8] =
    b"\x1b]7501;?:states=idle,working,done,blocked,error:kinds=permission,question,auth\x1b\\";
const AGENT_STATUS_SCAN_CODE_CAP: usize = 16;
const AGENT_STATUS_SCAN_PAYLOAD_CAP: usize = 4096;

#[derive(Clone, Copy, PartialEq, Eq)]
enum AgentStatusScanState {
    Ground,
    Escape,
    OscCode,
    OscPayload,
    OscPayloadEscape,
    OscPayloadOther,
    OscPayloadOtherEscape,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum AgentScanEvent {
    Probe,
    Report(Vec<u8>),
}

#[derive(Clone)]
struct AgentStatusScanner {
    state: AgentStatusScanState,
    code_buf: Vec<u8>,
    payload_buf: Vec<u8>,
}

impl Default for AgentStatusScanner {
    fn default() -> Self {
        AgentStatusScanner {
            state: AgentStatusScanState::Ground,
            code_buf: Vec::new(),
            payload_buf: Vec::new(),
        }
    }
}

impl AgentStatusScanner {
    fn finish_payload(&self) -> Option<AgentScanEvent> {
        if self.payload_buf == AGENT_STATUS_PROBE_PAYLOAD {
            Some(AgentScanEvent::Probe)
        } else {
            Some(AgentScanEvent::Report(self.payload_buf.clone()))
        }
    }

    fn feed_byte(&mut self, byte: u8) -> Option<AgentScanEvent> {
        match self.state {
            AgentStatusScanState::Ground => {
                if byte == 0x1b {
                    self.state = AgentStatusScanState::Escape;
                }
            }
            AgentStatusScanState::Escape => {
                if byte == b']' {
                    self.code_buf.clear();
                    self.state = AgentStatusScanState::OscCode;
                } else {
                    self.state = AgentStatusScanState::Ground;
                }
            }
            AgentStatusScanState::OscCode => match byte {
                b';' => {
                    self.payload_buf.clear();
                    if self.code_buf == AGENT_STATUS_OSC_CODE {
                        self.state = AgentStatusScanState::OscPayload;
                    } else {
                        self.state = AgentStatusScanState::OscPayloadOther;
                    }
                }
                0x07 | 0x18 | 0x1a => {
                    self.state = AgentStatusScanState::Ground;
                }
                0x1b => {
                    self.state = AgentStatusScanState::Escape;
                }
                _ => {
                    if self.code_buf.len() < AGENT_STATUS_SCAN_CODE_CAP {
                        self.code_buf.push(byte);
                    } else {
                        self.state = AgentStatusScanState::Ground;
                    }
                }
            },
            AgentStatusScanState::OscPayload => match byte {
                0x07 => {
                    self.state = AgentStatusScanState::Ground;
                    return self.finish_payload();
                }
                0x18 | 0x1a => {
                    self.state = AgentStatusScanState::Ground;
                }
                0x1b => {
                    self.state = AgentStatusScanState::OscPayloadEscape;
                }
                _ => {
                    if self.payload_buf.len() < AGENT_STATUS_SCAN_PAYLOAD_CAP {
                        self.payload_buf.push(byte);
                    } else {
                        self.state = AgentStatusScanState::Ground;
                    }
                }
            },
            AgentStatusScanState::OscPayloadEscape => {
                let event = if byte == b'\\' { self.finish_payload() } else { None };
                if byte == b']' {
                    self.code_buf.clear();
                    self.state = AgentStatusScanState::OscCode;
                    return None;
                }
                self.state = if byte == 0x1b {
                    AgentStatusScanState::Escape
                } else {
                    AgentStatusScanState::Ground
                };
                return event;
            }
            AgentStatusScanState::OscPayloadOther => match byte {
                0x07 | 0x18 | 0x1a => {
                    self.state = AgentStatusScanState::Ground;
                }
                0x1b => {
                    self.state = AgentStatusScanState::OscPayloadOtherEscape;
                }
                _ => {}
            },
            AgentStatusScanState::OscPayloadOtherEscape => {
                self.state = if byte == b'\\' {
                    AgentStatusScanState::Ground
                } else if byte == 0x1b {
                    AgentStatusScanState::Escape
                } else if byte == b']' {
                    self.code_buf.clear();
                    AgentStatusScanState::OscCode
                } else {
                    AgentStatusScanState::Ground
                };
            }
        }
        None
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AgentKind {
    Permission,
    Question,
    Auth,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct AgentReport {
    pub status: AgentStatus,
    pub kind: Option<AgentKind>,
    pub app: Option<String>,
}

const AGENT_REPORT_MAX_ID_DEPTH: usize = 8;
const AGENT_REPORT_MAX_ID_BYTES: usize = 128;
const AGENT_REPORT_MAX_APP_BYTES: usize = 128;
const AGENT_REPORT_MAX_CHILDREN: usize = 64;

#[derive(Debug, PartialEq, Eq)]
enum AgentReportChange {
    Set(AgentReport),
    Clear,
}

#[derive(Debug, PartialEq, Eq)]
struct ParsedAgentReport {
    id: Option<String>,
    change: AgentReportChange,
}

fn valid_agent_report_id(id: &str) -> bool {
    id.len() <= AGENT_REPORT_MAX_ID_BYTES
        && id.split('/').count() <= AGENT_REPORT_MAX_ID_DEPTH
        && id.split('/').all(|segment| !segment.is_empty())
}

fn parse_agent_report(payload: &[u8]) -> Option<ParsedAgentReport> {
    let text = str::from_utf8(payload).ok()?;
    let mut state_value: Option<&str> = None;
    let mut id: Option<&str> = None;
    let mut kind_value: Option<&str> = None;
    let mut progress_value: Option<&str> = None;
    let mut app: Option<&str> = None;
    for field in text.split(':') {
        let Some((key, value)) = field.split_once('=') else {
            continue;
        };
        match key {
            "state" => state_value = Some(value),
            "id" => id = Some(value),
            "kind" => kind_value = Some(value),
            "progress" => progress_value = Some(value),
            "app" => app = Some(value),
            _ => {}
        }
    }
    if let Some(id) = id
        && !valid_agent_report_id(id)
    {
        return None;
    }
    if let Some(app) = app
        && app.len() > AGENT_REPORT_MAX_APP_BYTES
    {
        return None;
    }
    if let Some(progress) = progress_value {
        match progress.parse::<u8>() {
            Ok(value) if value <= 100 => {}
            _ => return None,
        }
    }
    let kind = match kind_value {
        None => None,
        Some("permission") => Some(AgentKind::Permission),
        Some("question") => Some(AgentKind::Question),
        Some("auth") => Some(AgentKind::Auth),
        Some(_) => return None,
    };
    let status = match state_value? {
        "idle" => AgentStatus::Idle,
        "working" => AgentStatus::Working,
        "done" => AgentStatus::Done,
        "blocked" => AgentStatus::Blocked,
        "error" => AgentStatus::Error,
        "clear" => {
            return Some(ParsedAgentReport {
                id: id.map(str::to_string),
                change: AgentReportChange::Clear,
            });
        }
        _ => return None,
    };
    Some(ParsedAgentReport {
        id: id.map(str::to_string),
        change: AgentReportChange::Set(AgentReport {
            status,
            kind: if status == AgentStatus::Blocked { kind } else { None },
            app: app.map(str::to_string),
        }),
    })
}

fn agent_urgency(status: AgentStatus) -> u8 {
    match status {
        AgentStatus::Blocked => 4,
        AgentStatus::Error => 3,
        AgentStatus::Working => 2,
        AgentStatus::Done => 1,
        AgentStatus::Idle => 0,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Block {
    pub start_line: i64,
    pub end_line: Option<i64>,
    pub exit_code: Option<i32>,
    pub in_progress: bool,
    pub command_start: Option<(i64, u16)>,
    pub output_start_line: Option<i64>,
    pub started_at: Option<Instant>,
    pub finished_at: Option<Instant>,
}

impl Block {
    pub fn duration(&self) -> Option<Duration> {
        match (self.started_at, self.finished_at) {
            (Some(start), Some(end)) => Some(end.saturating_duration_since(start)),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScrollMetrics {
    pub history: usize,
    pub offset: usize,
    pub rows: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PromptDirection {
    Previous,
    Next,
}

pub fn prompt_jump_target(blocks: &[Block], top_line: i64, direction: PromptDirection) -> Option<i64> {
    match direction {
        PromptDirection::Previous => blocks
            .iter()
            .map(|block| block.start_line)
            .filter(|line| *line < top_line)
            .max(),
        PromptDirection::Next => blocks
            .iter()
            .map(|block| block.start_line)
            .filter(|line| *line > top_line)
            .min(),
    }
}

const MAX_PENDING_FINISHED_BLOCKS: usize = 64;
const MAX_EDITING_LINE_ROWS: i64 = 200;
const MAX_EDITING_LINE_CHARS: usize = 8192;

const BLOCK_MARK_OSC_CODE: &[u8] = b"133";
const BLOCK_MARK_SCAN_CODE_CAP: usize = 16;
const BLOCK_MARK_SCAN_PAYLOAD_CAP: usize = 64;
const MAX_TRACKED_BLOCKS: usize = 10_000;

#[derive(Clone, Copy, PartialEq, Eq)]
enum BlockMark {
    PromptStart,
    CommandStart,
    CommandExecuted,
    CommandFinished(Option<i32>),
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum BlockMarkScanState {
    Ground,
    Escape,
    OscCode,
    OscPayload,
    OscPayloadEscape,
    OscPayloadOther,
    OscPayloadOtherEscape,
}

#[derive(Clone)]
struct BlockMarkScanner {
    state: BlockMarkScanState,
    code_buf: Vec<u8>,
    payload_buf: Vec<u8>,
}

impl Default for BlockMarkScanner {
    fn default() -> Self {
        BlockMarkScanner {
            state: BlockMarkScanState::Ground,
            code_buf: Vec::new(),
            payload_buf: Vec::new(),
        }
    }
}

impl BlockMarkScanner {
    fn feed_byte(&mut self, byte: u8) -> Option<BlockMark> {
        match self.state {
            BlockMarkScanState::Ground => {
                if byte == 0x1b {
                    self.state = BlockMarkScanState::Escape;
                }
                None
            }
            BlockMarkScanState::Escape => {
                if byte == b']' {
                    self.code_buf.clear();
                    self.state = BlockMarkScanState::OscCode;
                } else {
                    self.state = BlockMarkScanState::Ground;
                }
                None
            }
            BlockMarkScanState::OscCode => self.feed_osc_code_byte(byte),
            BlockMarkScanState::OscPayload => self.feed_osc_payload_byte(byte),
            BlockMarkScanState::OscPayloadEscape => self.feed_osc_payload_escape_byte(byte),
            BlockMarkScanState::OscPayloadOther => {
                match byte {
                    0x07 | 0x18 | 0x1a => {
                        self.state = BlockMarkScanState::Ground;
                    }
                    0x1b => {
                        self.state = BlockMarkScanState::OscPayloadOtherEscape;
                    }
                    _ => {}
                }
                None
            }
            BlockMarkScanState::OscPayloadOtherEscape => {
                self.state = if byte == b'\\' {
                    BlockMarkScanState::Ground
                } else if byte == 0x1b {
                    BlockMarkScanState::Escape
                } else if byte == b']' {
                    self.code_buf.clear();
                    BlockMarkScanState::OscCode
                } else {
                    BlockMarkScanState::Ground
                };
                None
            }
        }
    }

    fn feed_osc_code_byte(&mut self, byte: u8) -> Option<BlockMark> {
        match byte {
            b';' => {
                self.payload_buf.clear();
                if self.code_buf == BLOCK_MARK_OSC_CODE {
                    self.state = BlockMarkScanState::OscPayload;
                } else {
                    self.state = BlockMarkScanState::OscPayloadOther;
                }
            }
            0x07 | 0x18 | 0x1a => {
                self.state = BlockMarkScanState::Ground;
            }
            0x1b => {
                self.state = BlockMarkScanState::Escape;
            }
            _ => {
                if self.code_buf.len() < BLOCK_MARK_SCAN_CODE_CAP {
                    self.code_buf.push(byte);
                } else {
                    self.state = BlockMarkScanState::Ground;
                }
            }
        }
        None
    }

    fn feed_osc_payload_byte(&mut self, byte: u8) -> Option<BlockMark> {
        match byte {
            0x07 => {
                let mark = Self::parse_payload(&self.payload_buf);
                self.state = BlockMarkScanState::Ground;
                mark
            }
            0x18 | 0x1a => {
                self.state = BlockMarkScanState::Ground;
                None
            }
            0x1b => {
                self.state = BlockMarkScanState::OscPayloadEscape;
                None
            }
            _ => {
                if self.payload_buf.len() < BLOCK_MARK_SCAN_PAYLOAD_CAP {
                    self.payload_buf.push(byte);
                } else {
                    self.state = BlockMarkScanState::Ground;
                }
                None
            }
        }
    }

    fn feed_osc_payload_escape_byte(&mut self, byte: u8) -> Option<BlockMark> {
        let mark = if byte == b'\\' {
            Self::parse_payload(&self.payload_buf)
        } else if byte == b']' {
            self.code_buf.clear();
            self.state = BlockMarkScanState::OscCode;
            return None;
        } else {
            None
        };
        self.state = if byte == 0x1b {
            BlockMarkScanState::Escape
        } else {
            BlockMarkScanState::Ground
        };
        mark
    }

    fn parse_payload(payload: &[u8]) -> Option<BlockMark> {
        let text = str::from_utf8(payload).ok()?;
        let mut parts = text.split(';');
        match parts.next()? {
            "A" => Some(BlockMark::PromptStart),
            "B" => Some(BlockMark::CommandStart),
            "C" => Some(BlockMark::CommandExecuted),
            "D" => {
                let exit_code = parts.next().and_then(|value| value.parse::<i32>().ok());
                Some(BlockMark::CommandFinished(exit_code))
            }
            _ => None,
        }
    }
}

const CWD_OSC_CODE: &[u8] = b"7";
const CWD_SCAN_CODE_CAP: usize = 16;
const CWD_SCAN_PAYLOAD_CAP: usize = 8192;

#[derive(Clone, Copy, PartialEq, Eq)]
enum CwdScanState {
    Ground,
    Escape,
    OscCode,
    OscPayload,
    OscPayloadEscape,
    OscPayloadOther,
    OscPayloadOtherEscape,
}

#[derive(Clone)]
struct CwdScanner {
    state: CwdScanState,
    code_buf: Vec<u8>,
    payload_buf: Vec<u8>,
}

impl Default for CwdScanner {
    fn default() -> Self {
        CwdScanner {
            state: CwdScanState::Ground,
            code_buf: Vec::new(),
            payload_buf: Vec::new(),
        }
    }
}

impl CwdScanner {
    fn feed(&mut self, bytes: &[u8], cwd: &mut Option<String>) {
        for &byte in bytes {
            self.feed_byte(byte, cwd);
        }
    }

    fn feed_byte(&mut self, byte: u8, cwd: &mut Option<String>) {
        match self.state {
            CwdScanState::Ground => {
                if byte == 0x1b {
                    self.state = CwdScanState::Escape;
                }
            }
            CwdScanState::Escape => {
                if byte == b']' {
                    self.code_buf.clear();
                    self.state = CwdScanState::OscCode;
                } else {
                    self.state = CwdScanState::Ground;
                }
            }
            CwdScanState::OscCode => match byte {
                b';' => {
                    self.payload_buf.clear();
                    if self.code_buf == CWD_OSC_CODE {
                        self.state = CwdScanState::OscPayload;
                    } else {
                        self.state = CwdScanState::OscPayloadOther;
                    }
                }
                0x07 | 0x18 | 0x1a => {
                    self.state = CwdScanState::Ground;
                }
                0x1b => {
                    self.state = CwdScanState::Escape;
                }
                _ => {
                    if self.code_buf.len() < CWD_SCAN_CODE_CAP {
                        self.code_buf.push(byte);
                    } else {
                        self.state = CwdScanState::Ground;
                    }
                }
            },
            CwdScanState::OscPayload => match byte {
                0x07 => {
                    Self::apply_payload(&self.payload_buf, cwd);
                    self.state = CwdScanState::Ground;
                }
                0x18 | 0x1a => {
                    self.state = CwdScanState::Ground;
                }
                0x1b => {
                    self.state = CwdScanState::OscPayloadEscape;
                }
                _ => {
                    if self.payload_buf.len() < CWD_SCAN_PAYLOAD_CAP {
                        self.payload_buf.push(byte);
                    } else {
                        self.state = CwdScanState::Ground;
                    }
                }
            },
            CwdScanState::OscPayloadEscape => {
                if byte == b'\\' {
                    Self::apply_payload(&self.payload_buf, cwd);
                } else if byte == b']' {
                    self.code_buf.clear();
                    self.state = CwdScanState::OscCode;
                    return;
                }
                self.state = if byte == 0x1b {
                    CwdScanState::Escape
                } else {
                    CwdScanState::Ground
                };
            }
            CwdScanState::OscPayloadOther => match byte {
                0x07 | 0x18 | 0x1a => {
                    self.state = CwdScanState::Ground;
                }
                0x1b => {
                    self.state = CwdScanState::OscPayloadOtherEscape;
                }
                _ => {}
            },
            CwdScanState::OscPayloadOtherEscape => {
                self.state = if byte == b'\\' {
                    CwdScanState::Ground
                } else if byte == 0x1b {
                    CwdScanState::Escape
                } else if byte == b']' {
                    self.code_buf.clear();
                    CwdScanState::OscCode
                } else {
                    CwdScanState::Ground
                };
            }
        }
    }

    fn apply_payload(payload: &[u8], cwd: &mut Option<String>) {
        let Ok(text) = str::from_utf8(payload) else {
            return;
        };
        let Some(path) = parse_osc7_path(text) else {
            return;
        };
        *cwd = Some(path);
    }
}

fn parse_osc7_path(payload: &str) -> Option<String> {
    let rest = payload.strip_prefix("file://")?;
    let idx = rest.find('/')?;
    Some(windows_drive_path(percent_decode(&rest[idx..])))
}

fn windows_drive_path(path: String) -> String {
    let bytes = path.as_bytes();
    let drive_form = bytes.len() >= 3
        && bytes[0] == b'/'
        && bytes[1].is_ascii_alphabetic()
        && bytes[2] == b':'
        && (bytes.len() == 3 || bytes[3] == b'/');
    if !drive_form {
        return path;
    }
    let mut native = path[1..].replace('/', "\\");
    if native.len() == 2 {
        native.push('\\');
    }
    native
}

fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            let hi = (bytes[i + 1] as char).to_digit(16);
            let lo = (bytes[i + 2] as char).to_digit(16);
            if let (Some(hi), Some(lo)) = (hi, lo) {
                out.push(((hi << 4) | lo) as u8);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

pub const KITTY_FLAG_DISAMBIGUATE: u8 = 1;
pub const KITTY_FLAG_REPORT_EVENT_TYPES: u8 = 2;
pub const KITTY_FLAG_REPORT_ALTERNATE_KEYS: u8 = 4;
pub const KITTY_FLAG_REPORT_ALL_KEYS: u8 = 8;
pub const KITTY_FLAG_REPORT_ASSOCIATED_TEXT: u8 = 16;

const KITTY_STACK_MAX: usize = 20;
const KITTY_SCAN_PARAM_CAP: usize = 32;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum KittyScanEvent {
    Query,
    Set { flags: u8, mode: u8 },
    Push { flags: u8 },
    Pop { count: u32 },
}

const SYNC_UPDATE_PARAMS_CAP: usize = 8;
const SYNC_UPDATE_MAX_HOLD: Duration = Duration::from_millis(250);

#[derive(Clone, Copy, PartialEq, Eq)]
enum SyncUpdateScanState {
    Ground,
    Escape,
    Bracket,
    Params,
}

#[derive(Clone)]
struct SyncUpdateScanner {
    state: SyncUpdateScanState,
    params: Vec<u8>,
}

impl Default for SyncUpdateScanner {
    fn default() -> Self {
        SyncUpdateScanner { state: SyncUpdateScanState::Ground, params: Vec::new() }
    }
}

impl SyncUpdateScanner {
    fn feed(&mut self, bytes: &[u8]) -> Option<bool> {
        let mut result = None;
        for &byte in bytes {
            if let Some(active) = self.feed_byte(byte) {
                result = Some(active);
            }
        }
        result
    }

    fn feed_byte(&mut self, byte: u8) -> Option<bool> {
        match self.state {
            SyncUpdateScanState::Ground => {
                if byte == 0x1b {
                    self.state = SyncUpdateScanState::Escape;
                }
                None
            }
            SyncUpdateScanState::Escape => {
                self.state = if byte == b'[' {
                    SyncUpdateScanState::Bracket
                } else {
                    SyncUpdateScanState::Ground
                };
                None
            }
            SyncUpdateScanState::Bracket => {
                if byte == b'?' {
                    self.params.clear();
                    self.state = SyncUpdateScanState::Params;
                } else {
                    self.state = SyncUpdateScanState::Ground;
                }
                None
            }
            SyncUpdateScanState::Params => match byte {
                b'0'..=b'9' => {
                    if self.params.len() < SYNC_UPDATE_PARAMS_CAP {
                        self.params.push(byte);
                    }
                    None
                }
                b'h' | b'l' => {
                    self.state = SyncUpdateScanState::Ground;
                    (self.params == b"2026").then_some(byte == b'h')
                }
                0x1b => {
                    self.state = SyncUpdateScanState::Escape;
                    None
                }
                _ => {
                    self.state = SyncUpdateScanState::Ground;
                    None
                }
            },
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum KittyScanState {
    Ground,
    Escape,
    CsiFirst,
    CsiMatched,
    CsiOther,
}

#[derive(Clone)]
struct KittyScanner {
    state: KittyScanState,
    marker: u8,
    param_buf: Vec<u8>,
}

impl Default for KittyScanner {
    fn default() -> Self {
        KittyScanner {
            state: KittyScanState::Ground,
            marker: 0,
            param_buf: Vec::new(),
        }
    }
}

fn is_csi_final_byte(byte: u8) -> bool {
    (0x40..=0x7e).contains(&byte)
}

fn parse_kitty_param_u8(s: &str) -> Option<u8> {
    if s.is_empty() {
        return None;
    }
    s.parse::<u32>().ok().map(|value| value.min(u8::MAX as u32) as u8)
}

impl KittyScanner {
    fn feed_byte(&mut self, byte: u8) -> Option<KittyScanEvent> {
        match self.state {
            KittyScanState::Ground => {
                if byte == 0x1b {
                    self.state = KittyScanState::Escape;
                }
                None
            }
            KittyScanState::Escape => {
                if byte == 0x1b {
                } else if byte == b'[' {
                    self.state = KittyScanState::CsiFirst;
                } else {
                    self.state = KittyScanState::Ground;
                }
                None
            }
            KittyScanState::CsiFirst => self.feed_csi_first_byte(byte),
            KittyScanState::CsiMatched => self.feed_csi_matched_byte(byte),
            KittyScanState::CsiOther => {
                match byte {
                    0x18 | 0x1a => self.state = KittyScanState::Ground,
                    0x1b => self.state = KittyScanState::Escape,
                    other if is_csi_final_byte(other) => self.state = KittyScanState::Ground,
                    _ => {}
                }
                None
            }
        }
    }

    fn feed_csi_first_byte(&mut self, byte: u8) -> Option<KittyScanEvent> {
        match byte {
            b'=' | b'?' | b'>' | b'<' => {
                self.marker = byte;
                self.param_buf.clear();
                self.state = KittyScanState::CsiMatched;
            }
            0x18 | 0x1a => {
                self.state = KittyScanState::Ground;
            }
            0x1b => {
                self.state = KittyScanState::Escape;
            }
            other if is_csi_final_byte(other) => {
                self.state = KittyScanState::Ground;
            }
            _ => {
                self.state = KittyScanState::CsiOther;
            }
        }
        None
    }

    fn feed_csi_matched_byte(&mut self, byte: u8) -> Option<KittyScanEvent> {
        match byte {
            0x18 | 0x1a => {
                self.state = KittyScanState::Ground;
                self.param_buf.clear();
                None
            }
            0x1b => {
                self.state = KittyScanState::Escape;
                self.param_buf.clear();
                None
            }
            b'u' => {
                let event = Self::parse_event(self.marker, &self.param_buf);
                self.state = KittyScanState::Ground;
                self.param_buf.clear();
                event
            }
            other if is_csi_final_byte(other) => {
                self.state = KittyScanState::Ground;
                self.param_buf.clear();
                None
            }
            b'0'..=b'9' | b';' => {
                if self.param_buf.len() < KITTY_SCAN_PARAM_CAP {
                    self.param_buf.push(byte);
                } else {
                    self.state = KittyScanState::CsiOther;
                }
                None
            }
            _ => {
                self.state = KittyScanState::Ground;
                self.param_buf.clear();
                None
            }
        }
    }

    fn parse_event(marker: u8, buf: &[u8]) -> Option<KittyScanEvent> {
        let text = str::from_utf8(buf).ok()?;
        let mut parts = text.split(';');
        match marker {
            b'?' => Some(KittyScanEvent::Query),
            b'=' => {
                let flags = parts.next().and_then(parse_kitty_param_u8).unwrap_or(0);
                let mode = parts.next().and_then(parse_kitty_param_u8).unwrap_or(1);
                Some(KittyScanEvent::Set { flags, mode })
            }
            b'>' => {
                let flags = parts.next().and_then(parse_kitty_param_u8).unwrap_or(0);
                Some(KittyScanEvent::Push { flags })
            }
            b'<' => {
                let count = parts
                    .next()
                    .and_then(|s| if s.is_empty() { None } else { s.parse::<u32>().ok() })
                    .unwrap_or(1);
                Some(KittyScanEvent::Pop { count })
            }
            _ => None,
        }
    }
}

fn apply_kitty_event_to_stack(stack: &mut Vec<u8>, pending_writes: &mut Vec<u8>, event: KittyScanEvent) {
    match event {
        KittyScanEvent::Query => {
            let flags = stack.last().copied().unwrap_or(0);
            pending_writes.extend_from_slice(format!("\x1b[?{flags}u").as_bytes());
        }
        KittyScanEvent::Set { flags, mode } => {
            let base = stack.last().copied().unwrap_or(0);
            let new_flags = match mode {
                2 => base | flags,
                3 => base & !flags,
                _ => flags,
            };
            match stack.last_mut() {
                Some(top) => *top = new_flags,
                None => stack.push(new_flags),
            }
        }
        KittyScanEvent::Push { flags } => {
            if stack.len() >= KITTY_STACK_MAX {
                stack.remove(0);
            }
            stack.push(flags);
        }
        KittyScanEvent::Pop { count } => {
            for _ in 0..count {
                if stack.pop().is_none() {
                    break;
                }
            }
        }
    }
}

pub fn semantic_escape_chars_for(word_chars: &str) -> String {
    let mut escape: String = (0u8..=0x7f)
        .map(char::from)
        .filter(|c| !c.is_ascii_alphanumeric() && !c.is_ascii_control() || *c == '\t')
        .filter(|c| !word_chars.contains(*c))
        .collect();
    if !word_chars.contains('│') {
        escape.push('│');
    }
    escape
}

const TITLE_MAX_CHARS: usize = 256;

fn sanitize_title(title: &str) -> String {
    title.chars().filter(|c| !c.is_control()).take(TITLE_MAX_CHARS).collect()
}

impl EventListener for TermEventSink {
    fn send_event(&self, event: Event) {
        match event {
            Event::Bell => self.bell.set(true),
            Event::Title(title) => *self.title.borrow_mut() = Some(sanitize_title(&title)),
            Event::ResetTitle => *self.title.borrow_mut() = None,
            Event::ClipboardStore(ClipboardType::Clipboard, text) => {
                *self.clipboard_store.borrow_mut() = Some(text)
            }
            Event::PtyWrite(text) => self.pty_write.borrow_mut().extend_from_slice(text.as_bytes()),
            _ => {}
        }
    }
}

#[derive(Clone, Debug)]
pub struct ImagePlacement {
    pub image: Image,
    pub viewport_row: i32,
    pub col: u16,
    pub cols: u16,
    pub rows: u16,
    pub src_x: u32,
    pub src_y: u32,
    pub src_w: u32,
    pub src_h: u32,
    pub offset_x: u32,
    pub offset_y: u32,
    pub z: i32,
}

fn scrollback_slack(limit: usize) -> usize {
    if limit == 0 { 0 } else { (limit / 8).max(64) }
}

fn engine_history(limit: usize) -> usize {
    limit + scrollback_slack(limit)
}

/// VT100/xterm engine instance: a grid of cells driven by an ANSI parser.
pub struct Vt {
    term: Term<TermEventSink>,
    term_options: Config,
    scrollback_user_limit: usize,
    parser: vte::ansi::Processor,
    default_fg: Rgb,
    default_bg: Rgb,
    palette: [Rgb; PALETTE_LEN],
    bold_is_bright: bool,
    allow_bold: bool,
    selection_damaged: bool,
    events: TermEventSink,
    title: Option<String>,
    agent_root: Option<AgentReport>,
    agent_children: Vec<(String, AgentReport)>,
    agent_status_scanner: AgentStatusScanner,
    attention_scanner: AttentionScanner,
    heuristics: HeuristicTracker,
    block_mark_scanner: BlockMarkScanner,
    blocks: Vec<Block>,
    finished_blocks: Vec<Block>,
    cwd: Option<String>,
    cwd_scanner: CwdScanner,
    search_matches: Vec<SearchMatch>,
    search_active: Option<usize>,
    apc_scanner: graphics::ApcScanner,
    graphics: graphics::GraphicsState,
    kitty_scanner: KittyScanner,
    kitty_main_stack: Vec<u8>,
    kitty_alt_stack: Vec<u8>,
    pending_writes: Vec<u8>,
    osc52_clipboard_copy: Option<String>,
    sync_update_scanner: SyncUpdateScanner,
    sync_update_active: bool,
    sync_update_started_at: Option<Instant>,
}

impl Vt {
    /// Create a new terminal of the given size, blank and in default state.
    pub fn new(rows: u16, cols: u16, default_fg: Rgb, default_bg: Rgb) -> Vt {
        let size = TermSize::new(usable_cols(cols) as usize, rows as usize);
        let events = TermEventSink::default();
        let mut term_options = Config::default();
        let scrollback_user_limit = term_options.scrolling_history;
        term_options.scrolling_history = engine_history(scrollback_user_limit);
        let term = Term::new(term_options.clone(), &size, events.clone());
        Vt {
            term,
            term_options,
            scrollback_user_limit,
            parser: vte::ansi::Processor::new(),
            default_fg,
            default_bg,
            palette: DEFAULT_PALETTE,
            bold_is_bright: false,
            allow_bold: true,
            selection_damaged: false,
            events,
            title: None,
            agent_root: None,
            agent_children: Vec::new(),
            agent_status_scanner: AgentStatusScanner::default(),
            attention_scanner: AttentionScanner::default(),
            heuristics: HeuristicTracker::default(),
            block_mark_scanner: BlockMarkScanner::default(),
            blocks: Vec::new(),
            finished_blocks: Vec::new(),
            cwd: None,
            cwd_scanner: CwdScanner::default(),
            search_matches: Vec::new(),
            search_active: None,
            apc_scanner: graphics::ApcScanner::default(),
            graphics: graphics::GraphicsState::default(),
            kitty_scanner: KittyScanner::default(),
            kitty_main_stack: Vec::new(),
            kitty_alt_stack: Vec::new(),
            pending_writes: Vec::new(),
            osc52_clipboard_copy: None,
            sync_update_scanner: SyncUpdateScanner::default(),
            sync_update_active: false,
            sync_update_started_at: None,
        }
    }

    /// Feed raw bytes from the PTY into the parser. Accepts partial UTF-8
    /// sequences split across calls; the underlying parser carries decoder
    /// state between calls.
    pub fn feed(&mut self, bytes: &[u8]) {
        self.feed_at(bytes, Instant::now());
    }

    pub fn feed_at(&mut self, bytes: &[u8], now: Instant) {
        let slack = scrollback_slack(self.scrollback_user_limit);
        if slack == 0 || self.alt_screen_active() {
            self.feed_segment(bytes, now);
            return;
        }
        let per_segment = (slack / 2).max(1);
        let mut rest = bytes;
        while !rest.is_empty() {
            let mut end = rest.len();
            let mut lines = 0usize;
            for (idx, &byte) in rest.iter().enumerate() {
                if byte == b'\n' {
                    lines += 1;
                    if lines >= per_segment {
                        end = idx + 1;
                        break;
                    }
                }
            }
            let (segment, tail) = rest.split_at(end);
            self.feed_segment(segment, now);
            self.trim_scrollback();
            rest = tail;
        }
    }

    fn trim_scrollback(&mut self) {
        if self.alt_screen_active() {
            return;
        }
        let limit = self.scrollback_user_limit;
        let slack = scrollback_slack(limit);
        let history = self.term.grid().history_size();
        if slack == 0 || history < limit + slack / 2 {
            return;
        }
        let grid = self.term.grid_mut();
        grid.update_history(limit);
        grid.update_history(limit + slack);
        let dropped = history.saturating_sub(self.term.grid().history_size());
        self.shift_absolute_lines(dropped as i64);
        self.selection_damaged = true;
    }

    fn shift_absolute_lines(&mut self, dropped: i64) {
        if dropped <= 0 {
            return;
        }
        self.graphics.shift_lines(dropped);
        self.search_matches.retain_mut(|m| {
            m.absolute_line -= dropped;
            m.absolute_line >= 0
        });
        self.search_active = None;
        let shift_block = |block: &mut Block| {
            block.start_line -= dropped;
            block.end_line = block.end_line.map(|line| line - dropped);
            block.command_start = block.command_start.map(|(line, col)| (line - dropped, col));
            block.output_start_line = block.output_start_line.map(|line| line - dropped);
        };
        for block in self.blocks.iter_mut().chain(self.finished_blocks.iter_mut()) {
            shift_block(block);
        }
        self.blocks.retain(|block| block.end_line.is_none_or(|end| end >= 0));
        self.finished_blocks.retain(|block| block.end_line.is_none_or(|end| end >= 0));
    }

    fn feed_segment(&mut self, bytes: &[u8], now: Instant) {
        let mut cursor = 0usize;
        let mut signals: Vec<AgentSignal> = Vec::new();
        for (idx, &byte) in bytes.iter().enumerate() {
            if let Some(signal) = self.attention_scanner.feed_byte(byte) {
                signals.push(signal);
            }
            let block_mark = self.block_mark_scanner.feed_byte(byte);
            let kitty_event = self.kitty_scanner.feed_byte(byte);
            let agent_event = self.agent_status_scanner.feed_byte(byte);
            let graphics_event = self.apc_scanner.feed_byte(byte);
            if block_mark.is_some() || kitty_event.is_some() || agent_event.is_some() || graphics_event.is_some() {
                self.parser.advance(&mut self.term, &bytes[cursor..=idx]);
                cursor = idx + 1;
                self.drain_engine_writes();
                if let Some(event) = agent_event {
                    self.apply_agent_event(event);
                }
                if let Some(mark) = block_mark {
                    self.apply_block_mark(mark);
                }
                if let Some(event) = kitty_event {
                    self.apply_kitty_event(event);
                }
                if let Some(event) = graphics_event {
                    self.apply_graphics_event(event);
                }
            }
        }
        self.parser.advance(&mut self.term, &bytes[cursor..]);
        if !self.alt_screen_active() {
            self.graphics.clear_alt_placements();
        }
        let new_title = self.events.title.borrow().clone();
        let title_changed = new_title != self.title;
        self.title = new_title;
        for signal in signals {
            self.heuristics.on_signal(signal);
        }
        if title_changed && let Some(title) = self.title.as_deref() {
            self.heuristics.on_title(title);
        }
        self.heuristics.on_output(bytes.len(), now);
        if let Some(text) = self.events.clipboard_store.borrow_mut().take() {
            self.osc52_clipboard_copy = Some(text);
        }
        if let Some(active) = self.sync_update_scanner.feed(bytes) {
            self.sync_update_active = active;
            self.sync_update_started_at = if active { Some(Instant::now()) } else { None };
        }
        self.drain_engine_writes();
        self.cwd_scanner.feed(bytes, &mut self.cwd);
    }

    fn apply_graphics_event(&mut self, event: graphics::ScanEvent) {
        match event {
            graphics::ScanEvent::EraseDisplay(mode) => {
                let alt = self.alt_screen_active();
                let from_line = (mode == 2).then(|| self.term.grid().history_size() as i64);
                self.graphics.erase_screen(alt, from_line);
            }
            graphics::ScanEvent::Graphics(payload) => {
                let outcome = self.graphics.handle(&payload);
                if let Some(reply) = outcome.reply {
                    self.pending_writes.extend_from_slice(&reply);
                }
                if let Some((mode, image_id, placement_id)) = outcome.delete {
                    let line = self.current_absolute_cursor_line();
                    let col = self.current_cursor_column();
                    self.graphics.delete(mode, image_id, placement_id, line, col);
                }
                if let Some(request) = outcome.place {
                    self.place_image(request);
                }
            }
        }
    }

    fn place_image(&mut self, request: graphics::PlaceRequest) {
        let Some((cols, rows)) = self.graphics.resolve_size(&request) else {
            return;
        };
        let line = self.current_absolute_cursor_line();
        let col = self.current_cursor_column();
        self.graphics.add_placement(Placement {
            image_id: request.image_id,
            placement_id: request.placement_id,
            line,
            col,
            cols,
            rows,
            src_x: request.src_x,
            src_y: request.src_y,
            src_w: request.src_w,
            src_h: request.src_h,
            offset_x: request.offset_x,
            offset_y: request.offset_y,
            z: request.z,
            alt_screen: self.alt_screen_active(),
        });
        if !request.keep_cursor {
            let mut advance = vec![b'\n'; rows.saturating_sub(1) as usize];
            advance.extend_from_slice(format!("\x1b[{cols}C").as_bytes());
            self.parser.advance(&mut self.term, &advance);
        }
    }

    pub fn set_cell_size(&mut self, width: u32, height: u32) {
        self.graphics.cell = CellSize {
            width: width.max(1),
            height: height.max(1),
        };
    }

    pub fn graphics_revision(&self) -> u64 {
        self.graphics.revision
    }

    pub fn image_placements(&self) -> Vec<ImagePlacement> {
        let grid = self.term.grid();
        let history = grid.history_size() as i64;
        let offset = grid.display_offset() as i64;
        let screen_lines = grid.screen_lines() as i64;
        let alt = self.alt_screen_active();
        let mut out: Vec<ImagePlacement> = self
            .graphics
            .placements
            .iter()
            .filter(|placement| placement.alt_screen == alt)
            .filter_map(|placement| {
                let row = placement.line - history + offset;
                if row + placement.rows as i64 <= 0 || row >= screen_lines {
                    return None;
                }
                let image = self.graphics.image(placement.image_id)?;
                Some(ImagePlacement {
                    image: image.clone(),
                    viewport_row: row as i32,
                    col: placement.col,
                    cols: placement.cols,
                    rows: placement.rows,
                    src_x: placement.src_x,
                    src_y: placement.src_y,
                    src_w: placement.src_w,
                    src_h: placement.src_h,
                    offset_x: placement.offset_x,
                    offset_y: placement.offset_y,
                    z: placement.z,
                })
            })
            .collect();
        out.sort_by_key(|placement| placement.z);
        out
    }

    fn drain_engine_writes(&mut self) {
        let mut engine_writes = self.events.pty_write.borrow_mut();
        if !engine_writes.is_empty() {
            self.pending_writes.append(&mut engine_writes);
        }
    }

    fn apply_agent_event(&mut self, event: AgentScanEvent) {
        match event {
            AgentScanEvent::Probe => self.pending_writes.extend_from_slice(AGENT_STATUS_PROBE_REPLY),
            AgentScanEvent::Report(payload) => {
                if let Some(parsed) = parse_agent_report(&payload) {
                    self.apply_agent_report(parsed);
                }
            }
        }
    }

    fn apply_agent_report(&mut self, parsed: ParsedAgentReport) {
        match (parsed.id, parsed.change) {
            (None, AgentReportChange::Set(report)) => self.agent_root = Some(report),
            (None, AgentReportChange::Clear) => {
                self.agent_root = None;
                self.agent_children.clear();
            }
            (Some(id), AgentReportChange::Set(report)) => {
                if let Some(entry) = self.agent_children.iter_mut().find(|(existing, _)| *existing == id) {
                    entry.1 = report;
                } else if self.agent_children.len() < AGENT_REPORT_MAX_CHILDREN {
                    self.agent_children.push((id, report));
                }
            }
            (Some(id), AgentReportChange::Clear) => {
                self.agent_children.retain(|(existing, _)| *existing != id);
            }
        }
    }

    pub fn agent_report(&self) -> AgentReport {
        if let Some(root) = &self.agent_root {
            return root.clone();
        }
        self.agent_children
            .iter()
            .map(|(_, report)| report)
            .max_by_key(|report| agent_urgency(report.status))
            .cloned()
            .unwrap_or_default()
    }

    pub fn agent_report_received(&self) -> bool {
        self.agent_root.is_some() || !self.agent_children.is_empty()
    }

    pub fn set_heuristic_profile(&mut self, profile: Option<HeuristicProfile>) {
        if self.heuristics.profile() == profile.as_ref() {
            return;
        }
        self.heuristics.set_profile(profile);
        if let Some(title) = self.title.as_deref() {
            self.heuristics.on_title(title);
        }
    }

    pub fn note_user_input_at(&mut self, now: Instant) {
        self.heuristics.on_user_input(now);
    }

    pub fn note_user_input(&mut self) {
        self.note_user_input_at(Instant::now());
    }

    pub fn heuristic_status_at(&self, now: Instant) -> Option<AgentStatus> {
        self.heuristics.status_at(now)
    }

    pub fn heuristic_status(&self) -> Option<AgentStatus> {
        self.heuristic_status_at(Instant::now())
    }

    pub fn drop_transient_agent_status(&mut self) {
        self.heuristics.drop_transient(Instant::now());
        let reset = |report: &mut AgentReport| {
            if matches!(report.status, AgentStatus::Working | AgentStatus::Blocked) {
                report.status = AgentStatus::Idle;
                report.kind = None;
            }
        };
        if let Some(root) = self.agent_root.as_mut() {
            reset(root);
        }
        for (_, report) in &mut self.agent_children {
            reset(report);
        }
    }

    fn apply_kitty_event(&mut self, event: KittyScanEvent) {
        if self.alt_screen_active() {
            apply_kitty_event_to_stack(&mut self.kitty_alt_stack, &mut self.pending_writes, event);
        } else {
            apply_kitty_event_to_stack(&mut self.kitty_main_stack, &mut self.pending_writes, event);
        }
    }

    pub fn kitty_flags(&self) -> u8 {
        let stack = if self.alt_screen_active() {
            &self.kitty_alt_stack
        } else {
            &self.kitty_main_stack
        };
        stack.last().copied().unwrap_or(0)
    }

    pub fn take_pending_writes(&mut self) -> Vec<u8> {
        std::mem::take(&mut self.pending_writes)
    }

    pub fn take_osc52_clipboard_copy(&mut self) -> Option<String> {
        self.osc52_clipboard_copy.take()
    }

    pub fn sync_update_held(&mut self) -> bool {
        if self.sync_update_active
            && let Some(started_at) = self.sync_update_started_at
            && started_at.elapsed() > SYNC_UPDATE_MAX_HOLD
        {
            self.sync_update_active = false;
            self.sync_update_started_at = None;
        }
        self.sync_update_active
    }

    fn current_absolute_cursor_line(&self) -> i64 {
        let grid = self.term.grid();
        grid.cursor.point.line.0 as i64 + grid.history_size() as i64
    }

    fn current_cursor_column(&self) -> u16 {
        self.term.grid().cursor.point.column.0.min(u16::MAX as usize) as u16
    }

    fn apply_block_mark(&mut self, mark: BlockMark) {
        match mark {
            BlockMark::PromptStart => {
                self.drop_transient_agent_status();
                let abs = self.current_absolute_cursor_line();
                if let Some(last) = self.blocks.last_mut()
                    && last.in_progress
                {
                    last.end_line = Some(abs);
                    last.in_progress = false;
                }
                self.blocks.push(Block {
                    start_line: abs,
                    end_line: None,
                    exit_code: None,
                    in_progress: true,
                    command_start: None,
                    output_start_line: None,
                    started_at: None,
                    finished_at: None,
                });
                if self.blocks.len() > MAX_TRACKED_BLOCKS {
                    self.blocks.remove(0);
                }
            }
            BlockMark::CommandStart => {
                let abs = self.current_absolute_cursor_line();
                let col = self.current_cursor_column();
                if let Some(last) = self.blocks.last_mut()
                    && last.in_progress
                {
                    last.command_start = Some((abs, col));
                }
            }
            BlockMark::CommandExecuted => {
                let abs = self.current_absolute_cursor_line();
                if let Some(last) = self.blocks.last_mut()
                    && last.in_progress
                {
                    last.output_start_line = Some(abs);
                    last.started_at = Some(Instant::now());
                }
            }
            BlockMark::CommandFinished(exit_code) => {
                let mut abs = self.current_absolute_cursor_line();
                if self.current_cursor_column() > 0 {
                    abs += 1;
                }
                if let Some(last) = self.blocks.last_mut()
                    && last.in_progress
                {
                    last.end_line = Some(abs);
                    last.exit_code = exit_code;
                    last.in_progress = false;
                    last.finished_at = Some(Instant::now());
                    if last.started_at.is_some() {
                        let finished = *last;
                        if self.finished_blocks.len() >= MAX_PENDING_FINISHED_BLOCKS {
                            self.finished_blocks.remove(0);
                        }
                        self.finished_blocks.push(finished);
                    }
                }
            }
        }
    }

    pub fn take_finished_blocks(&mut self) -> Vec<Block> {
        std::mem::take(&mut self.finished_blocks)
    }

    pub fn viewport_top_line(&self) -> i64 {
        let grid = self.term.grid();
        grid.history_size() as i64 - grid.display_offset() as i64
    }

    pub fn scroll_to_line(&mut self, absolute_line: i64) {
        let history = self.term.grid().history_size() as i64;
        let offset = self.term.grid().display_offset() as i64;
        let target = (history - absolute_line).clamp(0, history);
        let delta = (target - offset).clamp(i32::MIN as i64, i32::MAX as i64) as i32;
        if delta != 0 {
            self.scroll(Scroll::Delta(delta));
        }
    }

    pub fn scroll_to_prompt(&mut self, direction: PromptDirection) -> bool {
        let top = self.viewport_top_line();
        match prompt_jump_target(&self.blocks, top, direction) {
            Some(target) => {
                self.scroll_to_line(target);
                self.viewport_top_line() != top
            }
            None => false,
        }
    }

    pub fn last_output_block_start(&self) -> Option<i64> {
        self.blocks
            .iter()
            .rev()
            .find(|block| !block.in_progress && block.output_start_line.is_some())
            .map(|block| block.start_line)
    }

    fn block_output_native_range(&self, start_line: i64) -> Option<(i64, i64)> {
        let block = *self.blocks.iter().find(|block| block.start_line == start_line)?;
        let grid = self.term.grid();
        let history_size = grid.history_size() as i64;
        let top_native = grid.topmost_line().0 as i64;
        let bottom_native = grid.bottommost_line().0 as i64;
        let output_start = block.output_start_line.unwrap_or(block.start_line + 1);
        let start_native = (output_start - history_size).max(top_native);
        let mut end_native = match block.end_line {
            Some(end) => (end - history_size - 1).min(bottom_native),
            None => bottom_native,
        };
        let cols = grid.columns();
        while end_native >= start_native && self.line_text(Line(end_native as i32), cols).is_empty() {
            end_native -= 1;
        }
        (start_native <= end_native).then_some((start_native, end_native))
    }

    pub fn block_output(&self, start_line: i64) -> Option<String> {
        let (start, end) = self.block_output_native_range(start_line)?;
        let cols = self.term.grid().columns();
        Some(
            (start..=end)
                .map(|line| self.line_text(Line(line as i32), cols))
                .collect::<Vec<_>>()
                .join("\n"),
        )
    }

    pub fn select_block_output(&mut self, start_line: i64) -> bool {
        let Some((start, end)) = self.block_output_native_range(start_line) else {
            return false;
        };
        let grid = self.term.grid();
        if grid.columns() == 0 {
            return false;
        }
        let from = Point::new(Line(start as i32), Column(0));
        let to = Point::new(Line(end as i32), grid.last_column());
        let mut selection = VendoredSelection::new(VendoredSelectionType::Simple, from, Side::Left);
        selection.update(to, Side::Right);
        self.term.selection = Some(selection);
        self.selection_damaged = true;
        true
    }

    pub fn block_command(&self, start_line: i64) -> Option<String> {
        let block = *self.blocks.iter().find(|block| block.start_line == start_line)?;
        let (cmd_line, cmd_col) = block.command_start?;
        let output_start = block.output_start_line?;
        let grid = self.term.grid();
        let history_size = grid.history_size() as i64;
        let top_native = grid.topmost_line().0 as i64;
        let bottom_native = grid.bottommost_line().0 as i64;
        let cols = grid.columns();
        let first = (cmd_line - history_size).max(top_native);
        let last = (output_start - history_size - 1).min(bottom_native).max(first);
        (first..=last.min(bottom_native)).find_map(|native| {
            let skip = if native == cmd_line - history_size { cmd_col as usize } else { 0 };
            let line = self.line_text_from(Line(native as i32), skip, cols);
            let trimmed = line.trim();
            (!trimmed.is_empty()).then(|| trimmed.to_string())
        })
    }

    pub fn block_has_command_or_output(&self, start_line: i64) -> bool {
        let Some(block) = self.blocks.iter().find(|block| block.start_line == start_line).copied() else {
            return false;
        };
        if self.block_command(start_line).is_some() {
            return true;
        }
        let (Some(_), Some(output_start)) = (block.command_start, block.output_start_line) else {
            return self.block_text(start_line).is_some_and(|text| !text.trim().is_empty());
        };
        let grid = self.term.grid();
        let history_size = grid.history_size() as i64;
        let top_native = grid.topmost_line().0 as i64;
        let bottom_native = grid.bottommost_line().0 as i64;
        let first = (output_start - history_size).max(top_native);
        let last = match block.end_line {
            Some(end) => (end - history_size - 1).min(bottom_native),
            None => bottom_native,
        };
        let cols = grid.columns();
        (first..=last).any(|native| !self.line_text(Line(native as i32), cols).trim().is_empty())
    }

    pub fn blocks(&self) -> &[Block] {
        &self.blocks
    }

    pub fn prompt_lines(&self) -> Vec<i64> {
        self.blocks.iter().map(|block| block.start_line).filter(|line| *line >= 0).collect()
    }

    pub fn scroll_metrics(&self) -> ScrollMetrics {
        let grid = self.term.grid();
        let history = grid.history_size().min(self.scrollback_user_limit);
        ScrollMetrics {
            history,
            offset: grid.display_offset().min(history),
            rows: grid.screen_lines(),
        }
    }

    pub fn set_scroll_offset(&mut self, offset: usize) {
        let metrics = self.scroll_metrics();
        let target = offset.min(metrics.history);
        let delta = target as i64 - metrics.offset as i64;
        if delta != 0 {
            self.scroll(Scroll::Delta(delta.clamp(i32::MIN as i64, i32::MAX as i64) as i32));
        }
    }

    pub fn has_prompt_marks(&self) -> bool {
        !self.blocks.is_empty()
    }

    pub fn editing_line(&self) -> Option<String> {
        if self.alt_screen_active() {
            return None;
        }
        let block = self.blocks.last().filter(|block| block.in_progress && block.output_start_line.is_none())?;
        let (start_line, start_col) = block.command_start?;
        let grid = self.term.grid();
        let cursor_line = self.current_absolute_cursor_line();
        if cursor_line < start_line || cursor_line - start_line > MAX_EDITING_LINE_ROWS {
            return None;
        }
        let history_size = grid.history_size() as i64;
        let top_native = grid.topmost_line().0 as i64;
        let cols = grid.columns();
        if cols == 0 || start_line - history_size < top_native {
            return None;
        }
        let cursor_col = grid.cursor.point.column.0.min(cols);
        let mut text = String::new();
        for absolute in start_line..=cursor_line {
            let line = Line((absolute - history_size) as i32);
            let first = if absolute == start_line { (start_col as usize).min(cols) } else { 0 };
            let last = if absolute == cursor_line { cursor_col } else { cols };
            let mut wrapped = false;
            let mut row = String::new();
            for col in first..last.max(first) {
                let cell = &grid[Point::new(line, Column(col))];
                if col + 1 == cols && cell.flags.contains(term::cell::Flags::WRAPLINE) {
                    wrapped = true;
                }
                if !cell.flags.intersects(
                    term::cell::Flags::WIDE_CHAR_SPACER | term::cell::Flags::LEADING_WIDE_CHAR_SPACER,
                ) {
                    row.push(cell.c);
                }
            }
            if absolute != cursor_line && !wrapped {
                row.truncate(row.trim_end().len());
                text.push_str(&row);
                text.push('\n');
            } else {
                text.push_str(&row);
            }
            if text.chars().count() > MAX_EDITING_LINE_CHARS {
                return None;
            }
        }
        Some(text)
    }

    pub fn block_viewport_line(&self, absolute_line: i64) -> Option<u16> {
        let grid = self.term.grid();
        let history_size = grid.history_size() as i64;
        let display_offset = grid.display_offset() as i64;
        let viewport_line = absolute_line - history_size + display_offset;
        if viewport_line < 0 {
            return None;
        }
        let viewport_line = viewport_line as usize;
        if viewport_line >= grid.screen_lines() {
            return None;
        }
        Some(viewport_line as u16)
    }

    pub fn block_divider_rows(&self) -> Vec<(u16, Option<i32>)> {
        self.blocks
            .windows(2)
            .filter_map(|pair| {
                let (previous, current) = (&pair[0], &pair[1]);
                self.block_viewport_line(current.start_line)
                    .map(|row| (row, previous.exit_code))
            })
            .collect()
    }

    fn line_text(&self, line: Line, cols: usize) -> String {
        self.line_text_from(line, 0, cols)
    }

    fn line_text_from(&self, line: Line, from_col: usize, cols: usize) -> String {
        let grid = self.term.grid();
        let mut text = String::with_capacity(cols);
        for col in from_col.min(cols)..cols {
            let cell = &grid[Point::new(line, Column(col))];
            if !cell.flags.contains(term::cell::Flags::WIDE_CHAR_SPACER) {
                text.push(cell.c);
            }
        }
        text.trim_end().to_string()
    }

    pub fn recent_text(&self, max_lines: Option<usize>) -> String {
        let grid = self.term.grid();
        let bottom = grid.bottommost_line().0 as i64;
        let top = grid.topmost_line().0 as i64;
        let cols = grid.columns();
        let available = (bottom - top + 1).max(0) as usize;
        let want = max_lines.unwrap_or_else(|| grid.screen_lines()).min(available);
        if want == 0 {
            return String::new();
        }
        let start = bottom - want as i64 + 1;
        (start..=bottom)
            .map(|line| self.line_text(Line(line as i32), cols))
            .collect::<Vec<_>>()
            .join("\n")
    }

    pub fn block_text(&self, start_line: i64) -> Option<String> {
        let block = *self.blocks.iter().find(|block| block.start_line == start_line)?;
        let grid = self.term.grid();
        let history_size = grid.history_size() as i64;
        let top_native = grid.topmost_line().0 as i64;
        let bottom_native = grid.bottommost_line().0 as i64;
        let start_native = (block.start_line - history_size).max(top_native);
        let end_native = match block.end_line {
            Some(end) => (end - history_size - 1).min(bottom_native),
            None => bottom_native,
        };
        if start_native > end_native {
            return Some(String::new());
        }
        let cols = grid.columns();
        Some(
            (start_native..=end_native)
                .map(|line| self.line_text(Line(line as i32), cols))
                .collect::<Vec<_>>()
                .join("\n"),
        )
    }

    pub fn title(&self) -> Option<&str> {
        self.title.as_deref()
    }

    pub fn agent_status(&self) -> AgentStatus {
        self.agent_report().status
    }

    pub fn cwd(&self) -> Option<&str> {
        self.cwd.as_deref()
    }

    /// Read the resolved cell at `(row, col)`. Out-of-range coordinates
    /// never panic: they return a default blank cell with theme-neutral
    /// colors instead.
    pub fn cell(&self, row: u16, col: u16) -> Cell {
        let grid = self.term.grid();
        let (row, col) = (row as usize, col as usize);
        if row >= grid.screen_lines() || col >= grid.columns() {
            return Cell::default();
        }

        let line = (row as i32 - grid.display_offset() as i32)
            .clamp(grid.topmost_line().0, grid.bottommost_line().0);
        self.cell_at(Point::new(Line(line), Column(col)))
    }

    fn cell_at(&self, point: Point) -> Cell {
        let grid = self.term.grid();
        let cell = &grid[point];
        let (search_match, search_active_match) = self.point_search_highlight(point);
        let bold = cell.flags.contains(term::cell::Flags::BOLD);
        Cell {
            c: cell.c,
            fg: resolve_color(
                brighten_for_bold(cell.fg, bold, self.bold_is_bright),
                self.default_fg,
                self.default_bg,
                &self.palette,
            ),
            bg: resolve_color(cell.bg, self.default_fg, self.default_bg, &self.palette),
            inverse: cell.flags.contains(term::cell::Flags::INVERSE),
            wide_spacer: cell.flags.contains(term::cell::Flags::WIDE_CHAR_SPACER),
            selected: self.point_selected(point),
            bold: effective_bold(bold, self.allow_bold),
            underline: cell.flags.intersects(term::cell::Flags::ALL_UNDERLINES),
            dim: cell.flags.contains(term::cell::Flags::DIM),
            hidden: cell.flags.contains(term::cell::Flags::HIDDEN),
            italic: cell.flags.contains(term::cell::Flags::ITALIC),
            strikeout: cell.flags.contains(term::cell::Flags::STRIKEOUT),
            search_match,
            search_active_match,
        }
    }

    /// Resize the terminal grid in place.
    pub fn resize(&mut self, rows: u16, cols: u16) {
        self.heuristics.on_resize(Instant::now());
        let size = TermSize::new(usable_cols(cols) as usize, rows as usize);
        self.term.resize(size);
        self.selection_damaged = true;
    }

    pub fn cursor_position(&self) -> Option<(u16, u16)> {
        let grid = self.term.grid();
        let viewport_point = term::point_to_viewport(grid.display_offset(), grid.cursor.point)?;
        if viewport_point.line >= grid.screen_lines() {
            return None;
        }
        Some((viewport_point.line as u16, viewport_point.column.0 as u16))
    }

    pub fn cursor_visible(&self) -> bool {
        self.term.mode().contains(TermMode::SHOW_CURSOR)
    }

    pub fn cursor_shape(&self) -> CursorShape {
        match self.term.cursor_style().shape {
            VteCursorShape::Underline => CursorShape::Underline,
            VteCursorShape::Beam => CursorShape::Beam,
            VteCursorShape::Block | VteCursorShape::HollowBlock | VteCursorShape::Hidden => {
                CursorShape::Block
            }
        }
    }

    pub fn cursor_blinking(&self) -> bool {
        self.term.cursor_style().blinking
    }

    pub fn set_cursor_defaults(&mut self, shape: CursorShape, blinking: bool) {
        let shape = match shape {
            CursorShape::Underline => VteCursorShape::Underline,
            CursorShape::Beam => VteCursorShape::Beam,
            CursorShape::Block | CursorShape::HollowBlock => VteCursorShape::Block,
        };
        let style = vte::ansi::CursorStyle { shape, blinking };
        if self.term_options.default_cursor_style == style {
            return;
        }
        self.term_options.default_cursor_style = style;
        self.term.set_options(self.term_options.clone());
    }

    pub fn alt_screen_active(&self) -> bool {
        self.term.mode().contains(TermMode::ALT_SCREEN)
    }

    pub fn application_cursor_keys_active(&self) -> bool {
        self.term.mode().contains(TermMode::APP_CURSOR)
    }

    pub fn bracketed_paste_active(&self) -> bool {
        self.term.mode().contains(TermMode::BRACKETED_PASTE)
    }

    pub fn focus_reporting_active(&self) -> bool {
        self.term.mode().contains(TermMode::FOCUS_IN_OUT)
    }

    pub fn mouse_reporting_active(&self) -> bool {
        self.term.mode().intersects(
            TermMode::MOUSE_REPORT_CLICK | TermMode::MOUSE_DRAG | TermMode::MOUSE_MOTION,
        )
    }

    pub fn mouse_drag_reporting_active(&self) -> bool {
        self.term.mode().intersects(TermMode::MOUSE_DRAG | TermMode::MOUSE_MOTION)
    }

    pub fn mouse_any_motion_active(&self) -> bool {
        self.term.mode().contains(TermMode::MOUSE_MOTION)
    }

    pub fn sgr_mouse_mode_active(&self) -> bool {
        self.term.mode().contains(TermMode::SGR_MOUSE)
    }

    pub fn damaged_lines(&mut self) -> Damage {
        let damage = match self.term.damage() {
            TermDamage::Full => Damage::Full,
            TermDamage::Partial(lines) => Damage::Partial(
                lines
                    .map(|bounds| (bounds.line as u16, bounds.left as u16, bounds.right as u16))
                    .collect(),
            ),
        };
        if self.selection_damaged {
            Damage::Full
        } else {
            damage
        }
    }

    pub fn reset_damage(&mut self) {
        self.term.reset_damage();
        self.selection_damaged = false;
    }

    pub fn scroll(&mut self, scroll: Scroll) {
        let scroll = match scroll {
            Scroll::Delta(count) => {
                let offset = self.term.grid().display_offset() as i32;
                let target = offset.saturating_add(count);
                let safe_count = target.saturating_sub(offset);
                VendoredScroll::Delta(safe_count)
            }
            Scroll::PageUp => VendoredScroll::PageUp,
            Scroll::PageDown => VendoredScroll::PageDown,
            Scroll::Top => VendoredScroll::Top,
            Scroll::Bottom => VendoredScroll::Bottom,
        };
        self.term.scroll_display(scroll);
    }

    pub fn set_scrollback_lines(&mut self, lines: usize) {
        if self.scrollback_user_limit == lines {
            return;
        }
        let before = (!self.alt_screen_active()).then(|| self.term.grid().history_size());
        self.scrollback_user_limit = lines;
        self.term_options.scrolling_history = engine_history(lines);
        self.term.set_options(self.term_options.clone());
        if let Some(before) = before {
            let dropped = before.saturating_sub(self.term.grid().history_size());
            self.shift_absolute_lines(dropped as i64);
        }
        self.selection_damaged = true;
    }

    pub fn scrollback_limit(&self) -> usize {
        self.scrollback_user_limit
    }

    pub fn scrollback_len(&self) -> usize {
        self.term.grid().history_size().min(self.scrollback_user_limit)
    }

    pub fn set_word_chars(&mut self, word_chars: &str) {
        let escape_chars = semantic_escape_chars_for(word_chars);
        if self.term_options.semantic_escape_chars == escape_chars {
            return;
        }
        self.term_options.semantic_escape_chars = escape_chars;
        self.term.set_options(self.term_options.clone());
    }

    pub fn is_scrolled_back(&self) -> bool {
        self.term.grid().display_offset() > 0
    }

    fn screen_point(&self, row: u16, col: u16) -> Option<Point> {
        let grid = self.term.grid();
        if grid.columns() == 0 || grid.screen_lines() == 0 {
            return None;
        }
        let col = (col as usize).min(grid.columns() - 1);
        let line = (row as i32 - grid.display_offset() as i32)
            .clamp(grid.topmost_line().0, grid.bottommost_line().0);
        Some(Point::new(Line(line), Column(col)))
    }

    fn point_selected(&self, point: Point) -> bool {
        self.term
            .selection
            .as_ref()
            .and_then(|selection| selection.to_range(&self.term))
            .is_some_and(|range| range.contains(point))
    }

    fn point_search_highlight(&self, point: Point) -> (bool, bool) {
        if self.search_matches.is_empty() {
            return (false, false);
        }
        let absolute_line = point.line.0 as i64 + self.term.grid().history_size() as i64;
        let col = point.column.0 as u16;
        let start = self
            .search_matches
            .partition_point(|m| m.absolute_line < absolute_line);
        let mut matched = false;
        for (offset, candidate) in self.search_matches[start..].iter().enumerate() {
            if candidate.absolute_line != absolute_line {
                break;
            }
            if col >= candidate.start_col && col < candidate.end_col {
                matched = true;
                if self.search_active == Some(start + offset) {
                    return (true, true);
                }
            }
        }
        (matched, false)
    }

    pub fn start_selection(&mut self, kind: SelectionKind, row: u16, col: u16, edge: CellEdge) {
        let Some(point) = self.screen_point(row, col) else {
            return;
        };
        self.term.selection = Some(VendoredSelection::new(
            to_vendored_selection_type(kind),
            point,
            to_vendored_side(edge),
        ));
        self.selection_damaged = true;
    }

    pub fn update_selection(&mut self, row: u16, col: u16, edge: CellEdge) {
        let Some(point) = self.screen_point(row, col) else {
            return;
        };
        if let Some(selection) = self.term.selection.as_mut() {
            selection.update(point, to_vendored_side(edge));
            self.selection_damaged = true;
        }
    }

    pub fn clear_selection(&mut self) {
        if self.term.selection.take().is_some() {
            self.selection_damaged = true;
        }
    }

    pub fn has_selection(&self) -> bool {
        self.term.selection.is_some()
    }

    pub fn is_cell_selected(&self, row: u16, col: u16) -> bool {
        match self.screen_point(row, col) {
            Some(point) => self.point_selected(point),
            None => false,
        }
    }

    pub fn selected_text(&self) -> Option<String> {
        self.term.selection_to_string()
    }

    pub fn select_all(&mut self) {
        let grid = self.term.grid();
        if grid.columns() == 0 || grid.screen_lines() == 0 {
            return;
        }
        let start = Point::new(grid.topmost_line(), Column(0));
        let end = Point::new(grid.bottommost_line(), grid.last_column());
        let mut selection = VendoredSelection::new(VendoredSelectionType::Simple, start, Side::Left);
        selection.update(end, Side::Right);
        self.term.selection = Some(selection);
        self.selection_damaged = true;
    }

    pub fn clear_scrollback(&mut self) {
        self.term.clear_screen(ClearMode::Saved);
        self.selection_damaged = true;
        self.blocks.clear();
    }

    pub fn set_default_colors(&mut self, fg: Rgb, bg: Rgb) {
        self.default_fg = fg;
        self.default_bg = bg;
    }

    pub fn set_palette(&mut self, palette: [Rgb; PALETTE_LEN]) {
        if self.palette == palette {
            return;
        }
        self.palette = palette;
        self.selection_damaged = true;
    }

    pub fn palette(&self) -> &[Rgb; PALETTE_LEN] {
        &self.palette
    }

    pub fn set_bold_style(&mut self, bold_is_bright: bool, allow_bold: bool) {
        if self.bold_is_bright == bold_is_bright && self.allow_bold == allow_bold {
            return;
        }
        self.bold_is_bright = bold_is_bright;
        self.allow_bold = allow_bold;
        self.selection_damaged = true;
    }

    pub fn bell_rung(&mut self) -> bool {
        self.events.bell.replace(false)
    }

    fn screen_line_text(&self, row: u16) -> Option<String> {
        let (screen_lines, cols) = {
            let grid = self.term.grid();
            (grid.screen_lines(), grid.columns())
        };
        if row as usize >= screen_lines || cols == 0 {
            return None;
        }
        let mut line = String::with_capacity(cols);
        for c in 0..cols as u16 {
            let cell = self.cell(row, c);
            line.push(if cell.wide_spacer { ' ' } else { cell.c });
        }
        Some(line)
    }

    pub fn hyperlink_at(&self, row: u16, col: u16) -> Option<String> {
        let grid = self.term.grid();
        let (row, col) = (row as usize, col as usize);
        if row >= grid.screen_lines() || col >= grid.columns() {
            return None;
        }
        let line = (row as i32 - grid.display_offset() as i32)
            .clamp(grid.topmost_line().0, grid.bottommost_line().0);
        let point = Point::new(Line(line), Column(col));
        grid[point].hyperlink().map(|link| link.uri().to_string())
    }

    pub fn url_at(&self, row: u16, col: u16) -> Option<String> {
        self.hyperlink_at(row, col).or_else(|| {
            let line = self.screen_line_text(row)?;
            url_in_text(&line, col as usize)
        })
    }

    pub fn url_span_at(&self, row: u16, col: u16) -> Option<(u16, u16)> {
        self.hyperlink_spans_in_row(row).into_iter().find(|&(s, e)| col >= s && col < e).or_else(
            || {
                let line = self.screen_line_text(row)?;
                let (start, end) = url_span_in_text(&line, col as usize)?;
                Some((start as u16, end as u16))
            },
        )
    }

    pub fn url_spans_in_row(&self, row: u16) -> Vec<(u16, u16)> {
        let mut spans = self.hyperlink_spans_in_row(row);
        let Some(line) = self.screen_line_text(row) else {
            return spans;
        };
        for (start, end, _) in find_url_matches(&line) {
            let (start, end) = (start as u16, end as u16);
            if !spans.iter().any(|&(s, e)| start < e && end > s) {
                spans.push((start, end));
            }
        }
        spans
    }

    fn hyperlink_spans_in_row(&self, row: u16) -> Vec<(u16, u16)> {
        let grid = self.term.grid();
        let row = row as usize;
        if row >= grid.screen_lines() {
            return Vec::new();
        }
        let line = (row as i32 - grid.display_offset() as i32)
            .clamp(grid.topmost_line().0, grid.bottommost_line().0);
        let cols = grid.columns();
        let mut spans = Vec::new();
        let mut col = 0usize;
        while col < cols {
            let Some(uri) = grid[Point::new(Line(line), Column(col))].hyperlink() else {
                col += 1;
                continue;
            };
            let start = col;
            let mut end = col + 1;
            while end < cols
                && grid[Point::new(Line(line), Column(end))].hyperlink().as_ref() == Some(&uri)
            {
                end += 1;
            }
            spans.push((start as u16, end as u16));
            col = end;
        }
        spans
    }

    fn compute_search_matches(&self, pattern: &str) -> Vec<SearchMatch> {
        if pattern.is_empty() {
            return Vec::new();
        }
        let grid = self.term.grid();
        let history_size = grid.history_size() as i64;
        let cols = grid.columns();
        let top = grid.topmost_line().0;
        let bottom = grid.bottommost_line().0;
        if cols == 0 || top > bottom {
            return Vec::new();
        }
        let mut matches = Vec::new();
        for native in top..=bottom {
            let text = self.line_text(Line(native), cols);
            for (start, end) in find_matches(&text, pattern) {
                matches.push(SearchMatch {
                    absolute_line: native as i64 + history_size,
                    start_col: start as u16,
                    end_col: end as u16,
                });
            }
        }
        matches
    }

    pub fn set_search_query(&mut self, pattern: &str) -> Option<SearchMatch> {
        self.search_matches = self.compute_search_matches(pattern);
        self.search_active = if self.search_matches.is_empty() { None } else { Some(0) };
        self.selection_damaged = true;
        self.active_search_match()
    }

    pub fn clear_search(&mut self) {
        if !self.search_matches.is_empty() {
            self.selection_damaged = true;
        }
        self.search_matches.clear();
        self.search_active = None;
    }

    pub fn search_match_count(&self) -> usize {
        self.search_matches.len()
    }

    pub fn search_active_index(&self) -> Option<usize> {
        self.search_active
    }

    pub fn active_search_match(&self) -> Option<SearchMatch> {
        self.search_active.and_then(|index| self.search_matches.get(index)).copied()
    }

    pub fn search_next_match(&mut self) -> Option<SearchMatch> {
        if self.search_matches.is_empty() {
            return None;
        }
        let next = self.search_active.map(|i| (i + 1) % self.search_matches.len()).unwrap_or(0);
        self.search_active = Some(next);
        self.selection_damaged = true;
        self.active_search_match()
    }

    pub fn search_prev_match(&mut self) -> Option<SearchMatch> {
        if self.search_matches.is_empty() {
            return None;
        }
        let len = self.search_matches.len();
        let prev = self.search_active.map(|i| (i + len - 1) % len).unwrap_or(len - 1);
        self.search_active = Some(prev);
        self.selection_damaged = true;
        self.active_search_match()
    }

    pub fn reveal_absolute_line(&mut self, absolute_line: i64) {
        let (history_size, display_offset, screen_lines) = {
            let grid = self.term.grid();
            (
                grid.history_size() as i64,
                grid.display_offset() as i64,
                grid.screen_lines() as i64,
            )
        };
        let native_line = absolute_line - history_size;
        let viewport_line = native_line + display_offset;
        if viewport_line >= 0 && viewport_line < screen_lines {
            return;
        }
        let target_viewport = screen_lines / 2;
        let new_display_offset = target_viewport - native_line;
        let delta = (new_display_offset - display_offset) as i32;
        self.scroll(Scroll::Delta(delta));
    }
}

const URL_SCHEMES: [&str; 2] = ["https://", "http://"];
const URL_TRAILING_TRIM: &str = ".,;:!?'\"";

fn is_url_body_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || "-._~:/?#@!$&'*+,;=%".contains(c)
}

fn find_url_matches(text: &str) -> Vec<(usize, usize, String)> {
    let chars: Vec<char> = text.chars().collect();
    let mut matches = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        let scheme_len = URL_SCHEMES.iter().find_map(|scheme| {
            let scheme_chars: Vec<char> = scheme.chars().collect();
            if chars[i..].starts_with(scheme_chars.as_slice()) {
                Some(scheme_chars.len())
            } else {
                None
            }
        });
        let Some(scheme_len) = scheme_len else {
            i += 1;
            continue;
        };
        let host_start = i + scheme_len;
        let mut end = host_start;
        while end < chars.len() && is_url_body_char(chars[end]) {
            end += 1;
        }
        let mut trimmed_end = end;
        while trimmed_end > host_start && URL_TRAILING_TRIM.contains(chars[trimmed_end - 1]) {
            trimmed_end -= 1;
        }
        if trimmed_end > host_start {
            let url: String = chars[i..trimmed_end].iter().collect();
            matches.push((i, trimmed_end, url));
            i = trimmed_end;
        } else {
            i += scheme_len;
        }
    }
    matches
}

fn url_in_text(text: &str, col: usize) -> Option<String> {
    find_url_matches(text)
        .into_iter()
        .find(|(start, end, _)| col >= *start && col < *end)
        .map(|(_, _, url)| url)
}

fn url_span_in_text(text: &str, col: usize) -> Option<(usize, usize)> {
    find_url_matches(text)
        .into_iter()
        .find(|(start, end, _)| col >= *start && col < *end)
        .map(|(start, end, _)| (start, end))
}

fn char_fold(c: char) -> char {
    c.to_lowercase().next().unwrap_or(c)
}

fn find_matches(text: &str, pattern: &str) -> Vec<(usize, usize)> {
    let needle: Vec<char> = pattern.chars().map(char_fold).collect();
    if needle.is_empty() {
        return Vec::new();
    }
    let haystack: Vec<char> = text.chars().collect();
    if haystack.len() < needle.len() {
        return Vec::new();
    }
    let mut matches = Vec::new();
    for start in 0..=(haystack.len() - needle.len()) {
        let window = &haystack[start..start + needle.len()];
        if window.iter().copied().map(char_fold).eq(needle.iter().copied()) {
            matches.push((start, start + needle.len()));
        }
    }
    matches
}

fn resolve_color(color: Color, default_fg: Rgb, default_bg: Rgb, palette: &[Rgb; PALETTE_LEN]) -> Rgb {
    match color {
        Color::Spec(rgb) => rgb,
        Color::Named(NamedColor::Foreground) | Color::Named(NamedColor::BrightForeground) => {
            default_fg
        }
        Color::Named(NamedColor::Background) => default_bg,
        Color::Named(named) => named_color(named, palette),
        Color::Indexed(index) => indexed_color(index, palette),
    }
}

/// The Ghostty default 16-color ANSI palette — read from `Name.default` in
/// Ghostty's own `src/terminal/color.zig` (`main` branch, confirmed
/// 2026-11-21), not the Tango/GNOME-Terminal palette Terminator ships with
/// and not the harsh saturated-primary palette (pure 255/0/0 red, 0/255/0
/// green, 0/0/255 blue) that early terminals used.
fn named_color(named: NamedColor, palette: &[Rgb; PALETTE_LEN]) -> Rgb {
    let rgb = |r: u8, g: u8, b: u8| Rgb { r, g, b };
    match named {
        NamedColor::Black
        | NamedColor::Red
        | NamedColor::Green
        | NamedColor::Yellow
        | NamedColor::Blue
        | NamedColor::Magenta
        | NamedColor::Cyan
        | NamedColor::White
        | NamedColor::BrightBlack
        | NamedColor::BrightRed
        | NamedColor::BrightGreen
        | NamedColor::BrightYellow
        | NamedColor::BrightBlue
        | NamedColor::BrightMagenta
        | NamedColor::BrightCyan
        | NamedColor::BrightWhite => palette[palette_slot(named).unwrap_or_default()],
        NamedColor::Foreground | NamedColor::BrightForeground => rgb(0xd3, 0xd7, 0xcf),
        NamedColor::Background => rgb(0x00, 0x00, 0x00),
        NamedColor::Cursor => rgb(0xd3, 0xd7, 0xcf),
        NamedColor::DimBlack => rgb(0x00, 0x00, 0x00),
        NamedColor::DimRed => rgb(0x66, 0x00, 0x00),
        NamedColor::DimGreen => rgb(0x27, 0x4d, 0x03),
        NamedColor::DimYellow => rgb(0x62, 0x50, 0x00),
        NamedColor::DimBlue => rgb(0x1a, 0x32, 0x52),
        NamedColor::DimMagenta => rgb(0x3a, 0x28, 0x3d),
        NamedColor::DimCyan => rgb(0x03, 0x4c, 0x4d),
        NamedColor::DimWhite => rgb(0x69, 0x6b, 0x67),
        NamedColor::DimForeground => rgb(0x69, 0x6b, 0x67),
    }
}

/// Standard xterm 256-color cube/grayscale resolution for indices 16..=255;
/// indices 0..16 fall back to the same table as the named ANSI colors.
fn indexed_color(index: u8, palette: &[Rgb; PALETTE_LEN]) -> Rgb {
    match index {
        0..=15 => palette[index as usize],
        16..=231 => {
            let i = index - 16;
            let r = i / 36;
            let g = (i / 6) % 6;
            let b = i % 6;
            let level = |c: u8| if c == 0 { 0 } else { c * 40 + 55 };
            Rgb {
                r: level(r),
                g: level(g),
                b: level(b),
            }
        }
        232..=255 => {
            let level = (index - 232) * 10 + 8;
            Rgb {
                r: level,
                g: level,
                b: level,
            }
        }
    }
}

fn palette_slot(named: NamedColor) -> Option<usize> {
    Some(match named {
        NamedColor::Black => 0,
        NamedColor::Red => 1,
        NamedColor::Green => 2,
        NamedColor::Yellow => 3,
        NamedColor::Blue => 4,
        NamedColor::Magenta => 5,
        NamedColor::Cyan => 6,
        NamedColor::White => 7,
        NamedColor::BrightBlack => 8,
        NamedColor::BrightRed => 9,
        NamedColor::BrightGreen => 10,
        NamedColor::BrightYellow => 11,
        NamedColor::BrightBlue => 12,
        NamedColor::BrightMagenta => 13,
        NamedColor::BrightCyan => 14,
        NamedColor::BrightWhite => 15,
        _ => return None,
    })
}

pub const MIN_COLS: u16 = 2;

fn usable_cols(cols: u16) -> u16 {
    if cols == 1 { MIN_COLS } else { cols }
}

#[cfg(test)]
mod url_detection_tests {
    use super::*;

    #[test]
    fn finds_a_url_at_the_start_of_the_line() {
        assert_eq!(
            url_in_text("https://example.com is the site", 0),
            Some("https://example.com".to_string())
        );
    }

    #[test]
    fn finds_a_url_in_the_middle_of_the_line() {
        let text = "check out https://example.com/path for details";
        let col = text.find("https").unwrap();
        assert_eq!(
            url_in_text(text, col),
            Some("https://example.com/path".to_string())
        );
    }

    #[test]
    fn finds_a_url_at_the_end_of_the_line() {
        let text = "the site is https://example.com";
        let col = text.find("https").unwrap();
        assert_eq!(url_in_text(text, col), Some("https://example.com".to_string()));
    }

    #[test]
    fn a_column_outside_any_url_match_returns_none() {
        assert_eq!(url_in_text("hello world", 2), None);
        assert_eq!(url_in_text("", 0), None);
    }

    #[test]
    fn trims_trailing_sentence_punctuation() {
        assert_eq!(
            url_in_text("visit https://example.com.", 6),
            Some("https://example.com".to_string())
        );
        assert_eq!(
            url_in_text("is this it? https://example.com!", 12),
            Some("https://example.com".to_string())
        );
    }

    #[test]
    fn keeps_query_strings_and_fragments() {
        let text = "https://example.com/search?q=a&b=2#section";
        assert_eq!(url_in_text(text, 0), Some(text.to_string()));
    }

    #[test]
    fn a_bare_scheme_with_no_host_is_not_a_match() {
        assert_eq!(url_in_text("https://", 0), None);
        assert_eq!(url_in_text("see https:// nothing here", 4), None);
    }

    #[test]
    fn only_http_and_https_schemes_are_ever_matched() {
        assert_eq!(url_in_text("file:///etc/passwd", 0), None);
        assert_eq!(url_in_text("javascript:alert(1)", 0), None);
        assert_eq!(url_in_text("mailto:a@b.com", 0), None);
        assert_eq!(url_in_text("ftp://example.com", 0), None);
    }

    #[test]
    fn a_url_wrapped_in_parentheses_does_not_swallow_the_closing_paren() {
        assert_eq!(
            url_in_text("(https://example.com)", 1),
            Some("https://example.com".to_string())
        );
    }

    #[test]
    fn picks_the_url_that_actually_contains_the_requested_column() {
        let text = "https://a.example and https://b.example";
        let second_start = text.rfind("https").unwrap();
        assert_eq!(
            url_in_text(text, second_start),
            Some("https://b.example".to_string())
        );
        assert_eq!(url_in_text(text, second_start - 1), None);
    }

    #[test]
    fn never_panics_on_malformed_or_unicode_input() {
        assert_eq!(url_in_text("😀😀😀 https://example.com 🎉", 100), None);
        let _ = url_in_text("https://exámple.com", 0);
        let _ = url_in_text(&"a".repeat(10_000), 9_999);
    }

    #[test]
    fn url_span_in_text_returns_the_exact_start_and_end_column() {
        let text = "check out https://example.com/path for details";
        let start = text.find("https").unwrap();
        let end = start + "https://example.com/path".len();
        assert_eq!(url_span_in_text(text, start), Some((start, end)));
        assert_eq!(url_span_in_text(text, start + 5), Some((start, end)));
    }

    #[test]
    fn url_span_in_text_returns_none_outside_any_match() {
        assert_eq!(url_span_in_text("hello world", 2), None);
    }

    #[test]
    fn vt_url_span_at_matches_the_url_the_pane_actually_displays() {
        let mut vt = Vt::new(24, 80, Rgb { r: 0, g: 0, b: 0 }, Rgb { r: 0, g: 0, b: 0 });
        vt.feed(b"see https://example.com please");
        let start = "see ".len();
        let end = start + "https://example.com".len();
        assert_eq!(vt.url_span_at(0, start as u16), Some((start as u16, end as u16)));
        assert_eq!(vt.url_span_at(0, 0), None);
    }

    #[test]
    fn vt_url_spans_in_row_finds_every_url_on_the_line() {
        let mut vt = Vt::new(24, 80, Rgb { r: 0, g: 0, b: 0 }, Rgb { r: 0, g: 0, b: 0 });
        vt.feed(b"https://a.example and https://b.example");
        let spans = vt.url_spans_in_row(0);
        assert_eq!(spans.len(), 2);
        assert_eq!(spans[0], (0, "https://a.example".len() as u16));
    }

    #[test]
    fn vt_url_spans_in_row_is_empty_for_a_plain_text_row() {
        let mut vt = Vt::new(24, 80, Rgb { r: 0, g: 0, b: 0 }, Rgb { r: 0, g: 0, b: 0 });
        vt.feed(b"no links here");
        assert!(vt.url_spans_in_row(0).is_empty());
    }
}

#[cfg(test)]
mod title_sanitization_tests {
    use super::*;

    #[test]
    fn strips_control_characters_from_a_title() {
        assert_eq!(sanitize_title("line one\nrm -rf /\r\ttab"), "line onerm -rf /tab");
    }

    #[test]
    fn caps_a_title_at_the_maximum_character_count() {
        let long = "a".repeat(TITLE_MAX_CHARS + 50);
        assert_eq!(sanitize_title(&long).chars().count(), TITLE_MAX_CHARS);
    }

    #[test]
    fn leaves_an_ordinary_title_untouched() {
        assert_eq!(sanitize_title("zsh: ~/monkeyshell"), "zsh: ~/monkeyshell");
    }

    #[test]
    fn an_osc_title_with_embedded_control_characters_is_sanitized_end_to_end() {
        let mut vt = Vt::new(24, 80, Rgb { r: 0, g: 0, b: 0 }, Rgb { r: 0, g: 0, b: 0 });
        vt.feed(b"\x1b]0;evil\ntitle\x07");
        assert_eq!(vt.title(), Some("eviltitle"));
    }
}

#[cfg(test)]
mod application_cursor_keys_tests {
    use super::*;

    #[test]
    fn starts_inactive_by_default() {
        let vt = Vt::new(24, 80, Rgb { r: 0, g: 0, b: 0 }, Rgb { r: 0, g: 0, b: 0 });
        assert!(!vt.application_cursor_keys_active());
    }

    #[test]
    fn decset_1_turns_it_on_and_decrst_1_turns_it_back_off() {
        let mut vt = Vt::new(24, 80, Rgb { r: 0, g: 0, b: 0 }, Rgb { r: 0, g: 0, b: 0 });
        vt.feed(b"\x1b[?1h");
        assert!(vt.application_cursor_keys_active());
        vt.feed(b"\x1b[?1l");
        assert!(!vt.application_cursor_keys_active());
    }
}

#[cfg(test)]
mod bracketed_paste_tests {
    use super::*;

    #[test]
    fn starts_inactive_by_default() {
        let vt = Vt::new(24, 80, Rgb { r: 0, g: 0, b: 0 }, Rgb { r: 0, g: 0, b: 0 });
        assert!(!vt.bracketed_paste_active());
    }

    #[test]
    fn decset_2004_turns_it_on_and_decrst_2004_turns_it_back_off() {
        let mut vt = Vt::new(24, 80, Rgb { r: 0, g: 0, b: 0 }, Rgb { r: 0, g: 0, b: 0 });
        vt.feed(b"\x1b[?2004h");
        assert!(vt.bracketed_paste_active());
        vt.feed(b"\x1b[?2004l");
        assert!(!vt.bracketed_paste_active());
    }
}

#[cfg(test)]
mod focus_reporting_tests {
    use super::*;

    #[test]
    fn starts_inactive_by_default() {
        let vt = Vt::new(24, 80, Rgb { r: 0, g: 0, b: 0 }, Rgb { r: 0, g: 0, b: 0 });
        assert!(!vt.focus_reporting_active());
    }

    #[test]
    fn decset_1004_turns_it_on_and_decrst_1004_turns_it_back_off() {
        let mut vt = Vt::new(24, 80, Rgb { r: 0, g: 0, b: 0 }, Rgb { r: 0, g: 0, b: 0 });
        vt.feed(b"\x1b[?1004h");
        assert!(vt.focus_reporting_active());
        vt.feed(b"\x1b[?1004l");
        assert!(!vt.focus_reporting_active());
    }
}

#[cfg(test)]
mod mouse_reporting_tests {
    use super::*;

    fn fresh_vt() -> Vt {
        Vt::new(24, 80, Rgb { r: 0, g: 0, b: 0 }, Rgb { r: 0, g: 0, b: 0 })
    }

    #[test]
    fn starts_inactive_by_default() {
        let vt = fresh_vt();
        assert!(!vt.mouse_reporting_active());
        assert!(!vt.mouse_drag_reporting_active());
        assert!(!vt.sgr_mouse_mode_active());
    }

    #[test]
    fn decset_1000_enables_click_reporting_only() {
        let mut vt = fresh_vt();
        vt.feed(b"\x1b[?1000h");
        assert!(vt.mouse_reporting_active());
        assert!(!vt.mouse_drag_reporting_active());
        vt.feed(b"\x1b[?1000l");
        assert!(!vt.mouse_reporting_active());
    }

    #[test]
    fn decset_1002_enables_drag_reporting() {
        let mut vt = fresh_vt();
        vt.feed(b"\x1b[?1002h");
        assert!(vt.mouse_reporting_active());
        assert!(vt.mouse_drag_reporting_active());
        vt.feed(b"\x1b[?1002l");
        assert!(!vt.mouse_drag_reporting_active());
    }

    #[test]
    fn decset_1003_enables_any_motion_reporting_and_1002_alone_does_not() {
        let mut vt = fresh_vt();
        vt.feed(b"\x1b[?1002h");
        assert!(!vt.mouse_any_motion_active());
        vt.feed(b"\x1b[?1003h");
        assert!(vt.mouse_any_motion_active());
        assert!(vt.mouse_drag_reporting_active());
        vt.feed(b"\x1b[?1003l");
        assert!(!vt.mouse_any_motion_active());
    }

    #[test]
    fn decset_1006_enables_sgr_coordinates() {
        let mut vt = fresh_vt();
        vt.feed(b"\x1b[?1006h");
        assert!(vt.sgr_mouse_mode_active());
        vt.feed(b"\x1b[?1006l");
        assert!(!vt.sgr_mouse_mode_active());
    }
}

#[cfg(test)]
mod osc52_clipboard_tests {
    use super::*;

    #[test]
    fn starts_with_no_pending_clipboard_copy() {
        let mut vt = Vt::new(24, 80, Rgb { r: 0, g: 0, b: 0 }, Rgb { r: 0, g: 0, b: 0 });
        assert_eq!(vt.take_osc52_clipboard_copy(), None);
    }

    #[test]
    fn osc_52_c_store_surfaces_the_decoded_text_once() {
        let mut vt = Vt::new(24, 80, Rgb { r: 0, g: 0, b: 0 }, Rgb { r: 0, g: 0, b: 0 });
        vt.feed(b"\x1b]52;c;aGVsbG8=\x07");
        assert_eq!(vt.take_osc52_clipboard_copy(), Some("hello".to_string()));
        assert_eq!(vt.take_osc52_clipboard_copy(), None);
    }

    #[test]
    fn osc_52_s_primary_selection_store_is_ignored() {
        let mut vt = Vt::new(24, 80, Rgb { r: 0, g: 0, b: 0 }, Rgb { r: 0, g: 0, b: 0 });
        vt.feed(b"\x1b]52;s;aGVsbG8=\x07");
        assert_eq!(vt.take_osc52_clipboard_copy(), None);
    }
}

#[cfg(test)]
mod engine_query_response_tests {
    use super::*;

    #[test]
    fn cursor_position_report_answers_with_the_current_row_and_column() {
        let mut vt = Vt::new(24, 80, Rgb { r: 0, g: 0, b: 0 }, Rgb { r: 0, g: 0, b: 0 });
        vt.feed(b"hello\x1b[6n");
        assert_eq!(vt.take_pending_writes(), b"\x1b[1;6R".to_vec());
    }

    #[test]
    fn device_status_report_answers_terminal_ok() {
        let mut vt = Vt::new(24, 80, Rgb { r: 0, g: 0, b: 0 }, Rgb { r: 0, g: 0, b: 0 });
        vt.feed(b"\x1b[5n");
        assert_eq!(vt.take_pending_writes(), b"\x1b[0n".to_vec());
    }
}

#[cfg(test)]
mod sync_update_tests {
    use super::*;

    fn fresh_vt() -> Vt {
        Vt::new(24, 80, Rgb { r: 0, g: 0, b: 0 }, Rgb { r: 0, g: 0, b: 0 })
    }

    #[test]
    fn starts_not_held() {
        let mut vt = fresh_vt();
        assert!(!vt.sync_update_held());
    }

    #[test]
    fn decset_2026_holds_and_decrst_2026_releases() {
        let mut vt = fresh_vt();
        vt.feed(b"\x1b[?2026h");
        assert!(vt.sync_update_held());
        vt.feed(b"\x1b[?2026l");
        assert!(!vt.sync_update_held());
    }

    #[test]
    fn an_unrelated_private_mode_does_not_trigger_the_hold() {
        let mut vt = fresh_vt();
        vt.feed(b"\x1b[?1049h");
        assert!(!vt.sync_update_held());
    }

    #[test]
    fn the_hold_auto_releases_past_the_safety_timeout_if_no_decrst_ever_arrives() {
        let mut vt = fresh_vt();
        vt.feed(b"\x1b[?2026h");
        assert!(vt.sync_update_held());
        std::thread::sleep(SYNC_UPDATE_MAX_HOLD + Duration::from_millis(50));
        assert!(!vt.sync_update_held());
    }
}

#[cfg(test)]
mod osc8_hyperlink_tests {
    use super::*;

    fn vt_with_hyperlinked_text(uri: &str, text: &str) -> Vt {
        let mut vt = Vt::new(24, 80, Rgb { r: 0, g: 0, b: 0 }, Rgb { r: 0, g: 0, b: 0 });
        vt.feed(format!("\x1b]8;;{uri}\x07{text}\x1b]8;;\x07").as_bytes());
        vt
    }

    #[test]
    fn hyperlink_at_reads_back_the_uri_from_any_cell_it_covers() {
        let vt = vt_with_hyperlinked_text("https://example.com", "click here");
        assert_eq!(vt.hyperlink_at(0, 0), Some("https://example.com".to_string()));
        assert_eq!(vt.hyperlink_at(0, 5), Some("https://example.com".to_string()));
        assert_eq!(vt.hyperlink_at(0, 10), None);
    }

    #[test]
    fn hyperlink_at_takes_priority_over_a_plain_text_url_match() {
        let vt = vt_with_hyperlinked_text("https://real-target.example", "https://decoy.example");
        assert_eq!(vt.url_at(0, 0), Some("https://real-target.example".to_string()));
    }

    #[test]
    fn url_span_at_covers_exactly_the_hyperlinked_run() {
        let vt = vt_with_hyperlinked_text("https://example.com", "click here");
        assert_eq!(vt.url_span_at(0, 3), Some((0, 10)));
        assert_eq!(vt.url_span_at(0, 10), None);
    }

    #[test]
    fn url_spans_in_row_finds_both_a_hyperlink_and_a_separate_plain_url() {
        let mut vt = Vt::new(24, 80, Rgb { r: 0, g: 0, b: 0 }, Rgb { r: 0, g: 0, b: 0 });
        vt.feed(b"see \x1b]8;;https://a.example\x07link\x1b]8;;\x07 and https://b.example too");
        let spans = vt.url_spans_in_row(0);
        assert_eq!(spans.len(), 2);
        assert!(spans.contains(&(4, 8)));
    }
}

#[cfg(test)]
mod find_matches_tests {
    use super::*;

    #[test]
    fn no_matches_in_text_without_the_pattern() {
        assert_eq!(find_matches("hello world", "needle"), Vec::new());
    }

    #[test]
    fn a_single_match_returns_its_char_range() {
        assert_eq!(find_matches("hello world", "world"), vec![(6, 11)]);
    }

    #[test]
    fn several_matches_on_the_same_line_are_all_found() {
        assert_eq!(
            find_matches("foo bar foo baz foo", "foo"),
            vec![(0, 3), (8, 11), (16, 19)]
        );
    }

    #[test]
    fn matching_is_case_insensitive_by_default() {
        assert_eq!(find_matches("Hello WORLD", "world"), vec![(6, 11)]);
        assert_eq!(find_matches("hello world", "WORLD"), vec![(6, 11)]);
    }

    #[test]
    fn an_empty_pattern_never_panics_and_matches_nothing() {
        assert_eq!(find_matches("hello world", ""), Vec::new());
        assert_eq!(find_matches("", ""), Vec::new());
    }

    #[test]
    fn an_empty_haystack_never_panics() {
        assert_eq!(find_matches("", "needle"), Vec::new());
    }

    #[test]
    fn a_pattern_longer_than_the_haystack_never_panics() {
        assert_eq!(find_matches("hi", "hello"), Vec::new());
    }

    #[test]
    fn overlapping_matches_are_all_reported() {
        assert_eq!(find_matches("aaaa", "aa"), vec![(0, 2), (1, 3), (2, 4)]);
    }

    #[test]
    fn never_panics_on_unicode_input() {
        let _ = find_matches("😀😀😀 hello 🎉", "😀");
        let _ = find_matches(&"a".repeat(10_000), "aaaa");
    }
}

#[cfg(test)]
mod appearance_tests {
    use super::*;

    const WHITE: Rgb = Rgb { r: 255, g: 255, b: 255 };
    const BLACK: Rgb = Rgb { r: 0, g: 0, b: 0 };

    fn vt() -> Vt {
        Vt::new(3, 20, WHITE, BLACK)
    }

    fn custom_palette() -> [Rgb; PALETTE_LEN] {
        let mut palette = [BLACK; PALETTE_LEN];
        for (i, slot) in palette.iter_mut().enumerate() {
            *slot = Rgb { r: i as u8 + 1, g: 100, b: 200 };
        }
        palette
    }

    #[test]
    fn default_palette_keeps_the_colors_the_renderer_always_used() {
        let mut vt = vt();
        vt.feed(b"\x1b[31mA\x1b[94mB\x1b[38;5;2mC");
        assert_eq!(vt.cell(0, 0).fg, Rgb { r: 0xcc, g: 0x66, b: 0x66 });
        assert_eq!(vt.cell(0, 1).fg, Rgb { r: 0x7a, g: 0xa6, b: 0xda });
        assert_eq!(vt.cell(0, 2).fg, Rgb { r: 0xb5, g: 0xbd, b: 0x68 });
        assert_eq!(vt.palette(), &DEFAULT_PALETTE);
    }

    #[test]
    fn set_palette_recolors_named_bright_and_indexed_colors() {
        let mut vt = vt();
        let palette = custom_palette();
        vt.set_palette(palette);
        vt.feed(b"\x1b[31mA\x1b[91mB\x1b[38;5;3mC\x1b[48;5;15mD\x1b[30mE");
        assert_eq!(vt.cell(0, 0).fg, palette[1]);
        assert_eq!(vt.cell(0, 1).fg, palette[9]);
        assert_eq!(vt.cell(0, 2).fg, palette[3]);
        assert_eq!(vt.cell(0, 3).bg, palette[15]);
        assert_eq!(vt.cell(0, 4).fg, palette[0]);
    }

    #[test]
    fn set_palette_leaves_the_cube_the_grays_and_true_color_alone() {
        let mut vt = vt();
        vt.set_palette(custom_palette());
        vt.feed(b"\x1b[38;5;16mA\x1b[38;5;196mB\x1b[38;5;232mC\x1b[38;2;1;2;3mD");
        assert_eq!(vt.cell(0, 0).fg, Rgb { r: 0, g: 0, b: 0 });
        assert_eq!(vt.cell(0, 1).fg, Rgb { r: 255, g: 0, b: 0 });
        assert_eq!(vt.cell(0, 2).fg, Rgb { r: 8, g: 8, b: 8 });
        assert_eq!(vt.cell(0, 3).fg, Rgb { r: 1, g: 2, b: 3 });
    }

    #[test]
    fn set_palette_does_not_touch_default_foreground_and_background() {
        let mut vt = vt();
        vt.set_palette(custom_palette());
        vt.feed(b"A");
        assert_eq!(vt.cell(0, 0).fg, WHITE);
        assert_eq!(vt.cell(0, 0).bg, BLACK);
    }

    #[test]
    fn changing_the_palette_forces_a_full_redraw_and_an_identical_one_does_not() {
        let mut vt = vt();
        vt.reset_damage();
        vt.set_palette(DEFAULT_PALETTE);
        assert_ne!(vt.damaged_lines(), Damage::Full);
        vt.reset_damage();
        vt.set_palette(custom_palette());
        assert_eq!(vt.damaged_lines(), Damage::Full);
    }

    #[test]
    fn bold_is_bright_promotes_only_the_eight_base_colors() {
        let mut vt = vt();
        vt.set_bold_style(true, true);
        vt.feed(b"\x1b[1;31mA\x1b[1;38;5;2mB\x1b[1;91mC\x1b[1;38;2;204;102;102mD\x1b[0;1mE\x1b[0;31mF");
        assert_eq!(vt.cell(0, 0).fg, DEFAULT_PALETTE[9]);
        assert_eq!(vt.cell(0, 1).fg, DEFAULT_PALETTE[10]);
        assert_eq!(vt.cell(0, 2).fg, DEFAULT_PALETTE[9]);
        assert_eq!(vt.cell(0, 3).fg, Rgb { r: 204, g: 102, b: 102 });
        assert_eq!(vt.cell(0, 4).fg, WHITE);
        assert_eq!(vt.cell(0, 5).fg, DEFAULT_PALETTE[1]);
    }

    #[test]
    fn bold_is_bright_off_keeps_the_plain_color() {
        let mut vt = vt();
        vt.feed(b"\x1b[1;31mA");
        assert_eq!(vt.cell(0, 0).fg, DEFAULT_PALETTE[1]);
        assert!(vt.cell(0, 0).bold);
    }

    #[test]
    fn bold_is_bright_follows_the_custom_palette() {
        let mut vt = vt();
        let palette = custom_palette();
        vt.set_palette(palette);
        vt.set_bold_style(true, true);
        vt.feed(b"\x1b[1;34mA");
        assert_eq!(vt.cell(0, 0).fg, palette[12]);
    }

    #[test]
    fn brighten_for_bold_is_a_pure_decision() {
        assert_eq!(brighten_for_bold(Color::Indexed(7), true, true), Color::Indexed(15));
        assert_eq!(brighten_for_bold(Color::Indexed(8), true, true), Color::Indexed(8));
        assert_eq!(brighten_for_bold(Color::Indexed(3), false, true), Color::Indexed(3));
        assert_eq!(brighten_for_bold(Color::Indexed(3), true, false), Color::Indexed(3));
        assert_eq!(
            brighten_for_bold(Color::Named(NamedColor::Cyan), true, true),
            Color::Named(NamedColor::BrightCyan)
        );
        assert_eq!(
            brighten_for_bold(Color::Named(NamedColor::Foreground), true, true),
            Color::Named(NamedColor::Foreground)
        );
    }

    #[test]
    fn allow_bold_false_reports_normal_weight() {
        let mut vt = vt();
        vt.set_bold_style(false, false);
        vt.feed(b"\x1b[1mA");
        assert!(!vt.cell(0, 0).bold);
        vt.set_bold_style(false, true);
        assert!(vt.cell(0, 0).bold);
        assert!(effective_bold(true, true));
        assert!(!effective_bold(true, false));
        assert!(!effective_bold(false, true));
    }

    #[test]
    fn decscusr_overrides_the_configured_cursor_and_reset_returns_to_it() {
        let mut vt = vt();
        assert_eq!(vt.cursor_shape(), CursorShape::Block);
        assert!(!vt.cursor_blinking());
        vt.set_cursor_defaults(CursorShape::Beam, true);
        assert_eq!(vt.cursor_shape(), CursorShape::Beam);
        assert!(vt.cursor_blinking());
        vt.feed(b"\x1b[2 q");
        assert_eq!(vt.cursor_shape(), CursorShape::Block);
        assert!(!vt.cursor_blinking());
        vt.feed(b"\x1b[0 q");
        assert_eq!(vt.cursor_shape(), CursorShape::Beam);
        assert!(vt.cursor_blinking());
        vt.feed(b"\x1b[4 q");
        assert_eq!(vt.cursor_shape(), CursorShape::Underline);
        assert!(!vt.cursor_blinking());
    }

    #[test]
    fn changing_configured_cursor_defaults_keeps_an_active_application_override() {
        let mut vt = vt();
        vt.feed(b"\x1b[6 q");
        vt.set_cursor_defaults(CursorShape::Underline, true);
        assert_eq!(vt.cursor_shape(), CursorShape::Beam);
        assert!(!vt.cursor_blinking());
    }
}
