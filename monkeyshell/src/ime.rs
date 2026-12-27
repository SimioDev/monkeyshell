use std::time::{Duration, Instant};

use unicode_width::UnicodeWidthChar;
use winit::event::Ime;

use monkeyshell_vt::Cell;

const DUPLICATE_WINDOW: Duration = Duration::from_millis(25);
const MAX_COMMIT_CHARS: usize = 4096;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Preedit {
    pub(crate) text: String,
    pub(crate) cursor: Option<(usize, usize)>,
}

#[derive(Debug, Default)]
pub(crate) struct ImeState {
    preedit: Option<Preedit>,
    last_key_text: Option<(String, Instant)>,
}

impl ImeState {
    pub(crate) fn preedit(&self) -> Option<&Preedit> {
        self.preedit.as_ref()
    }

    pub(crate) fn preedit_active(&self) -> bool {
        self.preedit.is_some()
    }

    pub(crate) fn reset(&mut self) {
        self.preedit = None;
        self.last_key_text = None;
    }

    pub(crate) fn suppress_key(&self, key_text: Option<&str>) -> bool {
        self.preedit_active() && key_text.is_some_and(|text| text.chars().any(|c| !c.is_control()))
    }

    pub(crate) fn note_key_text(&mut self, text: &str, now: Instant) {
        if text.chars().any(|c| !c.is_control()) {
            self.last_key_text = Some((text.to_string(), now));
        }
    }

    pub(crate) fn on_event(&mut self, event: &Ime, now: Instant) -> Option<String> {
        match event {
            Ime::Enabled | Ime::Disabled => {
                self.preedit = None;
                None
            }
            Ime::Preedit(text, cursor) => {
                self.preedit = if text.is_empty() { None } else { Some(Preedit { text: text.clone(), cursor: *cursor }) };
                None
            }
            Ime::Commit(text) => {
                self.preedit = None;
                let cleaned: String = text.chars().filter(|c| !c.is_control()).take(MAX_COMMIT_CHARS).collect();
                if cleaned.is_empty() {
                    return None;
                }
                let duplicate = self
                    .last_key_text
                    .take()
                    .is_some_and(|(sent, at)| sent == cleaned && now.saturating_duration_since(at) < DUPLICATE_WINDOW);
                (!duplicate).then_some(cleaned)
            }
        }
    }
}

pub(crate) fn overlay_preedit(cells: &mut [Cell], rows: u16, cols: u16, cursor: (u16, u16), text: &str) {
    let (row, start) = cursor;
    if row >= rows || start >= cols || cells.len() < rows as usize * cols as usize {
        return;
    }
    let template = cells[row as usize * cols as usize + start as usize];
    let mut col = start;
    for c in text.chars().filter(|c| !c.is_control()) {
        let width = c.width().unwrap_or(0) as u16;
        if width == 0 {
            continue;
        }
        if col + width > cols {
            break;
        }
        let index = row as usize * cols as usize + col as usize;
        cells[index] = Cell {
            c,
            inverse: false,
            wide_spacer: false,
            selected: false,
            underline: true,
            hidden: false,
            search_match: false,
            search_active_match: false,
            ..template
        };
        if width == 2 {
            cells[index + 1] = Cell { c: ' ', wide_spacer: true, ..cells[index] };
        }
        col += width;
    }
}

pub(crate) fn cursor_area(origin: (f32, f32), cell_size: (f32, f32), cursor: (u16, u16)) -> ((i32, i32), (u32, u32)) {
    let x = origin.0 + cursor.1 as f32 * cell_size.0;
    let y = origin.1 + cursor.0 as f32 * cell_size.1;
    ((x.round() as i32, y.round() as i32), (cell_size.0.ceil().max(1.0) as u32, cell_size.1.ceil().max(1.0) as u32))
}

#[cfg(test)]
mod tests {
    use super::*;
    use monkeyshell_vt::Rgb;

    fn blank() -> Cell {
        Cell {
            c: ' ',
            fg: Rgb { r: 200, g: 200, b: 200 },
            bg: Rgb { r: 0, g: 0, b: 0 },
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

    fn grid(rows: u16, cols: u16) -> Vec<Cell> {
        vec![blank(); rows as usize * cols as usize]
    }

    fn text_of(cells: &[Cell], cols: u16, row: u16) -> String {
        (0..cols).map(|col| cells[row as usize * cols as usize + col as usize].c).collect()
    }

    #[test]
    fn a_preedit_is_remembered_and_an_empty_one_clears_it() {
        let mut ime = ImeState::default();
        let now = Instant::now();
        assert_eq!(ime.on_event(&Ime::Preedit("´".into(), Some((0, 0))), now), None);
        assert!(ime.preedit_active());
        assert_eq!(ime.preedit().map(|p| p.text.as_str()), Some("´"));
        ime.on_event(&Ime::Preedit(String::new(), None), now);
        assert!(!ime.preedit_active());
    }

    #[test]
    fn a_commit_returns_the_text_and_ends_the_preedit() {
        let mut ime = ImeState::default();
        let now = Instant::now();
        ime.on_event(&Ime::Preedit("a".into(), None), now);
        assert_eq!(ime.on_event(&Ime::Commit("á".into()), now), Some("á".to_string()));
        assert!(!ime.preedit_active());
    }

    #[test]
    fn enabled_and_disabled_clear_the_preedit() {
        let mut ime = ImeState::default();
        let now = Instant::now();
        ime.on_event(&Ime::Preedit("a".into(), None), now);
        ime.on_event(&Ime::Disabled, now);
        assert!(!ime.preedit_active());
        ime.on_event(&Ime::Preedit("a".into(), None), now);
        ime.on_event(&Ime::Enabled, now);
        assert!(!ime.preedit_active());
    }

    #[test]
    fn control_characters_in_a_commit_are_dropped() {
        let mut ime = ImeState::default();
        let now = Instant::now();
        assert_eq!(ime.on_event(&Ime::Commit("a\u{1b}[2Jb\r\n".into()), now), Some("a[2Jb".to_string()));
        assert_eq!(ime.on_event(&Ime::Commit("\u{1b}\n".into()), now), None);
        assert_eq!(ime.on_event(&Ime::Commit(String::new()), now), None);
    }

    #[test]
    fn an_enormous_commit_is_truncated() {
        let mut ime = ImeState::default();
        let sent = ime.on_event(&Ime::Commit("x".repeat(100_000)), Instant::now()).unwrap();
        assert_eq!(sent.chars().count(), MAX_COMMIT_CHARS);
    }

    #[test]
    fn a_commit_equal_to_text_the_keyboard_just_sent_is_not_sent_twice() {
        let mut ime = ImeState::default();
        let at = Instant::now();
        ime.note_key_text("ñ", at);
        assert_eq!(ime.on_event(&Ime::Commit("ñ".into()), at + Duration::from_millis(3)), None);
        assert_eq!(ime.on_event(&Ime::Commit("ñ".into()), at + Duration::from_millis(4)), Some("ñ".to_string()));
    }

    #[test]
    fn a_commit_after_the_window_or_with_other_text_is_sent() {
        let mut ime = ImeState::default();
        let at = Instant::now();
        ime.note_key_text("ñ", at);
        assert_eq!(ime.on_event(&Ime::Commit("ñ".into()), at + Duration::from_millis(500)), Some("ñ".to_string()));
        ime.note_key_text("n", at);
        assert_eq!(ime.on_event(&Ime::Commit("ñ".into()), at + Duration::from_millis(1)), Some("ñ".to_string()));
    }

    #[test]
    fn keys_with_text_are_suppressed_only_while_composing() {
        let mut ime = ImeState::default();
        assert!(!ime.suppress_key(Some("a")));
        ime.on_event(&Ime::Preedit("a".into(), None), Instant::now());
        assert!(ime.suppress_key(Some("a")));
        assert!(!ime.suppress_key(Some("\r")));
        assert!(!ime.suppress_key(None));
    }

    #[test]
    fn without_ime_events_nothing_changes_for_the_keyboard_path() {
        let ime = ImeState::default();
        for text in ["a", "ñ", "á", "€", "Ç"] {
            assert!(!ime.suppress_key(Some(text)));
        }
    }

    #[test]
    fn the_preedit_is_drawn_underlined_at_the_cursor_without_touching_other_cells() {
        let mut cells = grid(2, 10);
        cells[2].c = 'x';
        let original = cells.clone();
        overlay_preedit(&mut cells, 2, 10, (0, 2), "ab");
        assert_eq!(text_of(&cells, 10, 0), "  ab      ");
        assert!(cells[2].underline && cells[3].underline);
        assert_eq!(&cells[4..], &original[4..]);
        assert_eq!(&cells[..2], &original[..2]);
    }

    #[test]
    fn wide_characters_take_two_cells_and_the_text_is_cut_at_the_row_end() {
        let mut cells = grid(1, 6);
        overlay_preedit(&mut cells, 1, 6, (0, 3), "啊不好");
        assert_eq!(cells[3].c, '啊');
        assert!(cells[4].wide_spacer);
        assert_eq!(cells[5].c, ' ');
        let mut cells = grid(1, 4);
        overlay_preedit(&mut cells, 1, 4, (0, 3), "ab");
        assert_eq!(cells[3].c, 'a');
    }

    #[test]
    fn a_cursor_outside_the_grid_or_a_short_buffer_never_panics() {
        let mut cells = grid(2, 4);
        overlay_preedit(&mut cells, 2, 4, (5, 0), "a");
        overlay_preedit(&mut cells, 2, 4, (0, 9), "a");
        let mut short = vec![blank(); 3];
        overlay_preedit(&mut short, 2, 4, (0, 0), "a");
        assert!(short.iter().all(|cell| cell.c == ' '));
    }

    #[test]
    fn control_characters_and_zero_width_marks_are_not_drawn() {
        let mut cells = grid(1, 6);
        overlay_preedit(&mut cells, 1, 6, (0, 0), "a\u{1b}\u{301}b");
        assert_eq!(text_of(&cells, 6, 0), "ab    ");
    }

    #[test]
    fn the_candidate_box_is_anchored_to_the_cursor_cell() {
        assert_eq!(cursor_area((10.0, 40.0), (9.0, 18.0), (2, 5)), ((55, 76), (9, 18)));
        assert_eq!(cursor_area((0.0, 0.0), (8.4, 17.3), (0, 0)), ((0, 0), (9, 18)));
    }

    mod app_level {
        use super::super::*;
        use crate::key_input::synthetic_key_input;
        use crate::test_support::{read_until_contains, test_app, test_app_with, test_config};
        use winit::event::ElementState;
        use winit::keyboard::ModifiersState;

        fn press(app: &mut crate::app::App, key: &str) {
            let event = synthetic_key_input(key, None, ModifiersState::empty(), ElementState::Pressed).unwrap();
            app.handle_key_input(event);
        }

        fn type_text(app: &mut crate::app::App, text: &str) {
            for c in text.chars() {
                press(app, &c.to_string());
            }
        }

        fn screen(app: &mut crate::app::App) -> String {
            let pane = app.tabs[0].focused;
            let pane = app.panes.get_mut(&pane).unwrap();
            pane.drain_output();
            pane.vt.recent_text(None).replace('\n', " | ")
        }

        #[cfg(unix)]
        #[test]
        fn spanish_accents_and_enye_typed_on_the_keyboard_arrive_once_with_ime_on() {
            let mut app = test_app("ime-keyboard");
            assert!(app.config.terminal.ime);
            type_text(&mut app, "echo ñá€Ç-$((2+3))");
            press(&mut app, "enter");
            let pane = app.tabs[0].focused;
            assert!(read_until_contains(&mut app, pane, "ñá€Ç-5"));
            let text = screen(&mut app);
            assert_eq!(text.matches("echo ñá€Ç-").count(), 1, "{text}");
            assert!(!text.contains("ññ") && !text.contains("áá"), "{text}");
        }

        #[cfg(unix)]
        #[test]
        fn a_commit_is_typed_and_key_text_during_the_preedit_is_ignored() {
            let mut app = test_app("ime-commit");
            type_text(&mut app, "echo ");
            app.handle_ime_event(&Ime::Preedit("´".into(), Some((0, 0))));
            assert!(app.ime.preedit_active());
            type_text(&mut app, "e");
            app.handle_ime_event(&Ime::Preedit(String::new(), None));
            app.handle_ime_event(&Ime::Commit("é".into()));
            assert!(!app.ime.preedit_active());
            press(&mut app, "enter");
            let pane = app.tabs[0].focused;
            assert!(read_until_contains(&mut app, pane, "echo é"));
            let text = screen(&mut app);
            assert!(!text.contains("echo e") && !text.contains("echo é e") && !text.contains("éé"), "{text}");
        }

        #[cfg(unix)]
        #[test]
        fn a_commit_right_after_the_same_key_is_not_typed_twice() {
            let mut app = test_app("ime-dup");
            type_text(&mut app, "echo ñ");
            app.handle_ime_event(&Ime::Commit("ñ".into()));
            press(&mut app, "enter");
            let pane = app.tabs[0].focused;
            assert!(read_until_contains(&mut app, pane, "echo ñ"));
            let text = screen(&mut app);
            assert!(!text.contains("ññ"), "{text}");
        }

        #[cfg(unix)]
        #[test]
        fn with_ime_off_the_events_are_ignored_and_the_keyboard_still_types() {
            let mut config = test_config();
            config.terminal.ime = false;
            let mut app = test_app_with("ime-off", config);
            app.handle_ime_event(&Ime::Preedit("´".into(), None));
            assert!(!app.ime.preedit_active());
            app.handle_ime_event(&Ime::Commit("zzz".into()));
            type_text(&mut app, "echo ñ");
            press(&mut app, "enter");
            let pane = app.tabs[0].focused;
            assert!(read_until_contains(&mut app, pane, "echo ñ"));
            assert!(!screen(&mut app).contains("zzz"));
        }

        #[cfg(unix)]
        #[test]
        fn a_commit_never_reaches_a_held_pane_and_never_panics_without_a_window() {
            let mut app = test_app("ime-held");
            app.sync_ime();
            app.commit_ime_text("x");
            let id = app.tabs[0].focused;
            app.panes.get_mut(&id).unwrap().exit_code = Some(0);
            app.handle_ime_event(&Ime::Commit("é".into()));
        }
    }
}
