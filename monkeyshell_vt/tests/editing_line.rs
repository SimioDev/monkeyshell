use monkeyshell_vt::{Rgb, Vt};

fn new_vt(rows: u16, cols: u16) -> Vt {
    Vt::new(rows, cols, Rgb { r: 0xd3, g: 0xd7, b: 0xcf }, Rgb { r: 0, g: 0, b: 0 })
}

const PROMPT: &str = "\x1b]133;A\x07$ \x1b]133;B\x07";

#[test]
fn no_marks_means_no_editing_line_and_no_prompt_marks_seen() {
    let mut vt = new_vt(24, 80);
    vt.feed(b"$ git che");
    assert!(!vt.has_prompt_marks());
    assert_eq!(vt.editing_line(), None);
}

#[test]
fn the_text_after_the_prompt_up_to_the_cursor_is_the_editing_line() {
    let mut vt = new_vt(24, 80);
    vt.feed(format!("{PROMPT}git checkout fe").as_bytes());
    assert!(vt.has_prompt_marks());
    assert_eq!(vt.editing_line().as_deref(), Some("git checkout fe"));
}

#[test]
fn an_empty_command_gives_an_empty_line_and_trailing_spaces_are_kept() {
    let mut vt = new_vt(24, 80);
    vt.feed(PROMPT.as_bytes());
    assert_eq!(vt.editing_line().as_deref(), Some(""));
    vt.feed(b"git checkout ");
    assert_eq!(vt.editing_line().as_deref(), Some("git checkout "));
}

#[test]
fn text_right_of_the_cursor_is_not_part_of_the_line() {
    let mut vt = new_vt(24, 80);
    vt.feed(format!("{PROMPT}git checkout main").as_bytes());
    vt.feed(b"\x1b[4D");
    assert_eq!(vt.editing_line().as_deref(), Some("git checkout "));
}

#[test]
fn a_running_command_has_no_editing_line() {
    let mut vt = new_vt(24, 80);
    vt.feed(format!("{PROMPT}sleep 5\r\n\x1b]133;C\x07").as_bytes());
    assert_eq!(vt.editing_line(), None);
    vt.feed(b"\x1b]133;D;0\x07");
    assert_eq!(vt.editing_line(), None);
}

#[test]
fn a_new_prompt_after_a_finished_command_edits_again() {
    let mut vt = new_vt(24, 80);
    vt.feed(format!("{PROMPT}ls\r\n\x1b]133;C\x07out\r\n\x1b]133;D;0\x07").as_bytes());
    vt.feed(format!("{PROMPT}npm run b").as_bytes());
    assert_eq!(vt.editing_line().as_deref(), Some("npm run b"));
}

#[test]
fn a_line_wrapped_by_the_terminal_is_joined_without_losing_spaces() {
    let mut vt = new_vt(10, 20);
    let command = "git checkout a  b-feature/long-branch-name";
    vt.feed(format!("{PROMPT}{command}").as_bytes());
    assert_eq!(vt.editing_line().as_deref(), Some(command));
}

#[test]
fn a_wrapped_line_that_scrolled_into_history_is_still_read() {
    let mut vt = new_vt(3, 20);
    vt.feed(b"a\r\nb\r\nc\r\n");
    let command = "git checkout feature/very-long-branch-name-here";
    vt.feed(format!("{PROMPT}{command}").as_bytes());
    assert_eq!(vt.editing_line().as_deref(), Some(command));
}

#[test]
fn a_multi_line_prompt_only_counts_the_last_line_after_the_b_mark() {
    let mut vt = new_vt(24, 80);
    vt.feed(b"\x1b]133;A\x07~/proj  main\r\n\xe2\x9d\xaf \x1b]133;B\x07cargo bu");
    assert_eq!(vt.editing_line().as_deref(), Some("cargo bu"));
}

#[test]
fn a_multi_row_command_is_joined_with_newlines() {
    let mut vt = new_vt(24, 80);
    vt.feed(format!("{PROMPT}echo \"a\r\nb").as_bytes());
    assert_eq!(vt.editing_line().as_deref(), Some("echo \"a\nb"));
}

#[test]
fn wide_characters_are_read_once() {
    let mut vt = new_vt(24, 80);
    vt.feed(format!("{PROMPT}cd 日本").as_bytes());
    assert_eq!(vt.editing_line().as_deref(), Some("cd 日本"));
}

#[test]
fn the_alternate_screen_has_no_editing_line() {
    let mut vt = new_vt(24, 80);
    vt.feed(format!("{PROMPT}vim").as_bytes());
    vt.feed(b"\x1b[?1049h");
    assert_eq!(vt.editing_line(), None);
}

#[test]
fn an_absurdly_long_line_is_bounded() {
    let mut vt = new_vt(24, 80);
    vt.feed(PROMPT.as_bytes());
    vt.feed("x".repeat(20_000).as_bytes());
    let line = vt.editing_line();
    assert!(line.is_none_or(|text| text.chars().count() <= 8192));
}
