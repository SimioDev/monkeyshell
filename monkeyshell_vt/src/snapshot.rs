use super::*;

fn is_blank(cell: &Cell, default_bg: Rgb) -> bool {
    cell.c == ' ' && cell.bg == default_bg && !cell.inverse && !cell.underline && !cell.strikeout
}

fn push_style(out: &mut Vec<u8>, cell: &Cell, default_fg: Rgb, default_bg: Rgb) {
    out.extend_from_slice(b"\x1b[0");
    if cell.bold {
        out.extend_from_slice(b";1");
    }
    if cell.dim {
        out.extend_from_slice(b";2");
    }
    if cell.italic {
        out.extend_from_slice(b";3");
    }
    if cell.underline {
        out.extend_from_slice(b";4");
    }
    if cell.inverse {
        out.extend_from_slice(b";7");
    }
    if cell.hidden {
        out.extend_from_slice(b";8");
    }
    if cell.strikeout {
        out.extend_from_slice(b";9");
    }
    if cell.fg != default_fg {
        out.extend_from_slice(format!(";38;2;{};{};{}", cell.fg.r, cell.fg.g, cell.fg.b).as_bytes());
    }
    if cell.bg != default_bg {
        out.extend_from_slice(format!(";48;2;{};{};{}", cell.bg.r, cell.bg.g, cell.bg.b).as_bytes());
    }
    out.push(b'm');
}

fn same_style(a: &Cell, b: &Cell) -> bool {
    a.fg == b.fg
        && a.bg == b.bg
        && a.bold == b.bold
        && a.dim == b.dim
        && a.italic == b.italic
        && a.underline == b.underline
        && a.inverse == b.inverse
        && a.hidden == b.hidden
        && a.strikeout == b.strikeout
}

impl Vt {
    pub fn snapshot(&mut self) -> Vec<u8> {
        let mut out: Vec<u8> = Vec::new();
        if self.alt_screen_active() {
            let alt_grid = self.term.grid().clone();
            self.term.swap_alt();
            self.snapshot_grid(&mut out);
            self.term.swap_alt();
            *self.term.grid_mut() = alt_grid;
            out.extend_from_slice(b"\x1b[?1049h");
        }
        self.snapshot_grid(&mut out);
        self.snapshot_modes(&mut out);
        out
    }

    fn snapshot_grid(&self, out: &mut Vec<u8>) {
        let grid = self.term.grid();
        let rows = grid.screen_lines();
        let history = grid.history_size();
        for index in (1..=history).rev() {
            self.snapshot_line(out, Line(-(index as i32)), false);
            out.extend_from_slice(b"\r\n");
        }
        if history > 0 {
            out.extend_from_slice("\r\n".repeat(rows.saturating_sub(1)).as_bytes());
        }
        out.extend_from_slice(b"\x1b[0m\x1b[H\x1b[2J");
        for row in 0..rows {
            out.extend_from_slice(format!("\x1b[{};1H", row + 1).as_bytes());
            self.snapshot_line(out, Line(row as i32), true);
        }
        let cursor = grid.cursor.point;
        out.extend_from_slice(format!("\x1b[{};{}H", cursor.line.0.max(0) + 1, cursor.column.0 + 1).as_bytes());
    }

    fn snapshot_line(&self, out: &mut Vec<u8>, line: Line, positioned: bool) {
        let grid = self.term.grid();
        let columns = grid.columns();
        let mut cells: Vec<Cell> = Vec::with_capacity(columns);
        for col in 0..columns {
            cells.push(self.cell_at(Point::new(line, Column(col))));
        }
        let end = cells.iter().rposition(|cell| !is_blank(cell, self.default_bg)).map_or(0, |idx| idx + 1);
        let mut current: Option<&Cell> = None;
        let mut skipped = 0usize;
        for cell in &cells[..end] {
            if cell.wide_spacer {
                continue;
            }
            if positioned && is_blank(cell, self.default_bg) {
                skipped += 1;
                continue;
            }
            if skipped > 0 {
                out.extend_from_slice(format!("\x1b[{skipped}C").as_bytes());
                skipped = 0;
            }
            if current.is_none_or(|previous| !same_style(previous, cell)) {
                push_style(out, cell, self.default_fg, self.default_bg);
                current = Some(cell);
            }
            let mut buffer = [0u8; 4];
            let c = if cell.c == '\0' { ' ' } else { cell.c };
            out.extend_from_slice(c.encode_utf8(&mut buffer).as_bytes());
        }
        out.extend_from_slice(b"\x1b[0m");
    }

    fn snapshot_modes(&self, out: &mut Vec<u8>) {
        let mode = self.term.mode();
        let mut flag = |on: bool, code: &str| {
            out.extend_from_slice(format!("\x1b[?{code}{}", if on { 'h' } else { 'l' }).as_bytes());
        };
        flag(mode.contains(TermMode::APP_CURSOR), "1");
        flag(mode.contains(TermMode::BRACKETED_PASTE), "2004");
        flag(mode.contains(TermMode::FOCUS_IN_OUT), "1004");
        flag(mode.contains(TermMode::MOUSE_REPORT_CLICK), "1000");
        flag(mode.contains(TermMode::MOUSE_DRAG), "1002");
        flag(mode.contains(TermMode::MOUSE_MOTION), "1003");
        flag(mode.contains(TermMode::SGR_MOUSE), "1006");
        flag(mode.contains(TermMode::SHOW_CURSOR), "25");
        let kitty = self.kitty_flags();
        if kitty != 0 {
            out.extend_from_slice(format!("\x1b[>{kitty}u").as_bytes());
        }
        let style = self.term.cursor_style();
        let code = match (style.shape, style.blinking) {
            (VteCursorShape::Underline, true) => 3,
            (VteCursorShape::Underline, false) => 4,
            (VteCursorShape::Beam, true) => 5,
            (VteCursorShape::Beam, false) => 6,
            (_, true) => 1,
            (_, false) => 2,
        };
        out.extend_from_slice(format!("\x1b[{code} q").as_bytes());
    }
}
