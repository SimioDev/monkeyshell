fn new_vt(rows: u16, cols: u16) -> monkeyshell_vt::Vt {
    let fg = monkeyshell_vt::Rgb { r: 0xd3, g: 0xd7, b: 0xcf };
    let bg = monkeyshell_vt::Rgb { r: 0, g: 0, b: 0 };
    monkeyshell_vt::Vt::new(rows, cols, fg, bg)
}

fn assert_same_screen(a: &monkeyshell_vt::Vt, b: &monkeyshell_vt::Vt, rows: u16, cols: u16) {
    for row in 0..rows {
        for col in 0..cols {
            let (x, y) = (a.cell(row, col), b.cell(row, col));
            if x.c == ' ' {
                assert_eq!(
                    (x.c, x.bg, x.underline, x.inverse, x.strikeout),
                    (y.c, y.bg, y.underline, y.inverse, y.strikeout),
                    "blank cell {row},{col} differs"
                );
                continue;
            }
            assert_eq!(
                (x.c, x.fg, x.bg, x.bold, x.dim, x.italic, x.underline, x.inverse, x.strikeout),
                (y.c, y.fg, y.bg, y.bold, y.dim, y.italic, y.underline, y.inverse, y.strikeout),
                "cell {row},{col} differs"
            );
        }
    }
    assert_eq!(a.cursor_position(), b.cursor_position());
    assert_eq!(a.cursor_visible(), b.cursor_visible());
}

fn restore(source: &mut monkeyshell_vt::Vt, rows: u16, cols: u16) -> monkeyshell_vt::Vt {
    let mut copy = new_vt(rows, cols);
    copy.feed(&source.snapshot());
    copy
}

#[test]
fn colored_text_and_cursor_survive_a_snapshot() {
    let mut vt = new_vt(10, 40);
    vt.feed(b"plain \x1b[1;31mred bold\x1b[0m \x1b[48;2;10;20;30;38;5;82mbg\x1b[0m\r\n\x1b[4munder\x1b[7minv\x1b[0m\r\nlast");
    let copy = restore(&mut vt, 10, 40);
    assert_same_screen(&vt, &copy, 10, 40);
}

#[test]
fn wide_characters_and_blank_gaps_survive() {
    let mut vt = new_vt(6, 30);
    vt.feed("日本語 text\r\n\x1b[5Cgap\r\n\u{1f600} done".as_bytes());
    let copy = restore(&mut vt, 6, 30);
    assert_same_screen(&vt, &copy, 6, 30);
}

#[test]
fn scrollback_is_restored_in_order() {
    let mut vt = new_vt(5, 30);
    for n in 0..40 {
        vt.feed(format!("line {n}\r\n").as_bytes());
    }
    let copy = restore(&mut vt, 5, 30);
    assert_same_screen(&vt, &copy, 5, 30);
    assert_eq!(copy.scrollback_len(), vt.scrollback_len());
    assert_eq!(copy.recent_text(Some(30)), vt.recent_text(Some(30)));
}

#[test]
fn alternate_screen_and_input_modes_survive() {
    let mut vt = new_vt(8, 30);
    vt.feed(b"\x1b[?1049h\x1b[?1h\x1b[?2004h\x1b[?1000h\x1b[?1006h\x1b[?25l\x1b[3;5Hfull screen app");
    let copy = restore(&mut vt, 8, 30);
    assert_same_screen(&vt, &copy, 8, 30);
    assert!(copy.alt_screen_active());
    assert!(copy.application_cursor_keys_active());
    assert!(copy.bracketed_paste_active());
    assert!(copy.mouse_reporting_active());
    assert!(copy.sgr_mouse_mode_active());
    assert!(!copy.cursor_visible());
}

#[test]
fn primary_screen_and_scrollback_survive_behind_a_full_screen_program() {
    let mut vt = new_vt(5, 30);
    for n in 0..40 {
        vt.feed(format!("line {n}\r\n").as_bytes());
    }
    vt.feed(b"prompt$ vim\x1b[?1049h\x1b[H\x1b[2Jeditor screen");
    let mut copy = restore(&mut vt, 5, 30);
    assert_eq!(vt.cell(0, 0).c, 'e');
    assert_eq!(copy.cell(0, 0).c, 'e');
    assert!(copy.alt_screen_active());
    assert_same_screen(&vt, &copy, 5, 30);
    vt.feed(b"\x1b[?1049l");
    copy.feed(b"\x1b[?1049l");
    assert!(!copy.alt_screen_active());
    assert_same_screen(&vt, &copy, 5, 30);
    assert_eq!(copy.scrollback_len(), vt.scrollback_len());
    assert_eq!(copy.recent_text(Some(30)), vt.recent_text(Some(30)));
}

#[test]
fn snapshot_leaves_the_source_terminal_untouched() {
    let mut vt = new_vt(5, 30);
    vt.feed(b"keep\r\n\x1b[?1049h\x1b[?1h\x1b[3;3Hfull");
    let before = (vt.cursor_position(), vt.alt_screen_active(), vt.application_cursor_keys_active());
    let _ = vt.snapshot();
    assert_eq!(before, (vt.cursor_position(), vt.alt_screen_active(), vt.application_cursor_keys_active()));
    assert_eq!(vt.cell(2, 2).c, 'f');
}

#[test]
fn an_empty_terminal_snapshot_is_harmless() {
    let mut vt = new_vt(4, 20);
    let copy = restore(&mut vt, 4, 20);
    assert_same_screen(&vt, &copy, 4, 20);
}

#[test]
fn snapshot_of_a_full_width_line_does_not_wrap_twice() {
    let mut vt = new_vt(4, 10);
    vt.feed(b"0123456789\r\nnext");
    let copy = restore(&mut vt, 4, 10);
    assert_same_screen(&vt, &copy, 4, 10);
}
