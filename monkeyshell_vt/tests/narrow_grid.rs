use monkeyshell_vt::{Rgb, Vt};

const FG: Rgb = Rgb { r: 255, g: 255, b: 255 };
const BG: Rgb = Rgb { r: 0, g: 0, b: 0 };

#[test]
fn a_wide_character_in_a_one_column_terminal_does_not_panic() {
    let mut vt = Vt::new(4, 1, FG, BG);
    vt.feed("中a\u{4e2d}\r\n\u{1f600}x".as_bytes());
    let _ = vt.damaged_lines();
}

#[test]
fn shrinking_to_one_column_then_printing_wide_characters_does_not_panic() {
    let mut vt = Vt::new(4, 20, FG, BG);
    vt.feed("hello".as_bytes());
    vt.resize(4, 1);
    vt.feed("中中中\u{e9}".as_bytes());
    let _ = vt.damaged_lines();
}
