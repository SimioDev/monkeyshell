use monkeyshell_vt::{prompt_jump_target, Block, PromptDirection, Rgb, Vt};

fn new_vt(rows: u16, cols: u16) -> Vt {
    Vt::new(
        rows,
        cols,
        Rgb { r: 0xd3, g: 0xd7, b: 0xcf },
        Rgb { r: 0, g: 0, b: 0 },
    )
}

fn cycle(command: &str, output: &str, exit_code: i32) -> String {
    format!(
        "\x1b]133;A\x07$ \x1b]133;B\x07{command}\r\n\x1b]133;C\x07{output}\x1b]133;D;{exit_code}\x07"
    )
}

fn block_at(start_line: i64) -> Block {
    let mut vt = new_vt(5, 20);
    vt.feed(b"\x1b]133;A\x07");
    let mut block = vt.blocks()[0];
    block.start_line = start_line;
    block
}

#[test]
fn jump_target_with_no_blocks_is_none() {
    assert_eq!(prompt_jump_target(&[], 10, PromptDirection::Previous), None);
    assert_eq!(prompt_jump_target(&[], 10, PromptDirection::Next), None);
}

#[test]
fn jump_target_with_one_block_depends_on_which_side_the_viewport_is() {
    let blocks = [block_at(5)];
    assert_eq!(prompt_jump_target(&blocks, 10, PromptDirection::Previous), Some(5));
    assert_eq!(prompt_jump_target(&blocks, 10, PromptDirection::Next), None);
    assert_eq!(prompt_jump_target(&blocks, 0, PromptDirection::Next), Some(5));
    assert_eq!(prompt_jump_target(&blocks, 0, PromptDirection::Previous), None);
}

#[test]
fn jump_target_is_strict_so_a_block_at_the_top_is_skipped() {
    let blocks = [block_at(2), block_at(5), block_at(9)];
    assert_eq!(prompt_jump_target(&blocks, 5, PromptDirection::Previous), Some(2));
    assert_eq!(prompt_jump_target(&blocks, 5, PromptDirection::Next), Some(9));
}

#[test]
fn jump_target_handles_negative_lines() {
    let blocks = [block_at(-8), block_at(-3)];
    assert_eq!(prompt_jump_target(&blocks, -5, PromptDirection::Previous), Some(-8));
    assert_eq!(prompt_jump_target(&blocks, -5, PromptDirection::Next), Some(-3));
    assert_eq!(prompt_jump_target(&blocks, i64::MIN, PromptDirection::Previous), None);
    assert_eq!(prompt_jump_target(&blocks, i64::MAX, PromptDirection::Next), None);
}

#[test]
fn jump_target_picks_nearest_even_when_blocks_are_off_screen() {
    let blocks = [block_at(1), block_at(100), block_at(200)];
    assert_eq!(prompt_jump_target(&blocks, 150, PromptDirection::Previous), Some(100));
    assert_eq!(prompt_jump_target(&blocks, 150, PromptDirection::Next), Some(200));
}

fn long_session() -> Vt {
    let mut vt = new_vt(5, 30);
    for i in 0..10 {
        vt.feed(cycle(&format!("cmd{i}"), &format!("out{i}\r\n"), 0).as_bytes());
    }
    vt.feed(b"\x1b]133;A\x07$ ");
    vt
}

#[test]
fn scroll_to_prompt_previous_puts_an_earlier_block_at_the_top() {
    let mut vt = long_session();
    assert!(vt.scroll_to_prompt(PromptDirection::Previous));
    assert!(vt.is_scrolled_back());
    let top = vt.viewport_top_line();
    assert!(vt.blocks().iter().any(|b| b.start_line == top));
}

#[test]
fn scroll_to_prompt_walks_back_to_the_first_block_then_stops() {
    let mut vt = long_session();
    let mut moves = 0;
    while vt.scroll_to_prompt(PromptDirection::Previous) {
        moves += 1;
        assert!(moves < 100);
    }
    assert!(moves >= 1);
    assert_eq!(vt.viewport_top_line(), vt.blocks()[0].start_line.max(0));
    assert!(!vt.scroll_to_prompt(PromptDirection::Previous));
}

#[test]
fn scroll_to_prompt_next_returns_forward_and_stops_at_the_end() {
    let mut vt = long_session();
    while vt.scroll_to_prompt(PromptDirection::Previous) {}
    let mut moves = 0;
    while vt.scroll_to_prompt(PromptDirection::Next) {
        moves += 1;
        assert!(moves < 100);
    }
    assert!(!vt.scroll_to_prompt(PromptDirection::Next));
}

#[test]
fn scroll_to_prompt_without_blocks_does_nothing() {
    let mut vt = new_vt(5, 20);
    vt.feed(b"a\r\nb\r\nc\r\nd\r\ne\r\nf\r\n");
    assert!(!vt.scroll_to_prompt(PromptDirection::Previous));
    assert!(!vt.scroll_to_prompt(PromptDirection::Next));
    assert!(!vt.is_scrolled_back());
}

#[test]
fn scroll_to_prompt_works_with_a_block_in_progress() {
    let mut vt = new_vt(5, 30);
    for i in 0..6 {
        vt.feed(cycle(&format!("c{i}"), "o\r\n", 0).as_bytes());
    }
    vt.feed(b"\x1b]133;A\x07$ \x1b]133;B\x07sleep\r\n\x1b]133;C\x07running\r\n");
    assert!(vt.blocks().last().unwrap().in_progress);
    assert!(vt.scroll_to_prompt(PromptDirection::Previous));
}

#[test]
fn block_output_excludes_the_prompt_and_command_lines() {
    let mut vt = new_vt(10, 30);
    vt.feed(cycle("echo hi", "hi\r\nthere\r\n", 0).as_bytes());
    vt.feed(b"\x1b]133;A\x07$ ");
    let start = vt.last_output_block_start().unwrap();
    assert_eq!(vt.block_output(start).as_deref(), Some("hi\nthere"));
}

#[test]
fn block_output_trims_trailing_blank_lines_and_handles_missing_trailing_newline() {
    let mut vt = new_vt(10, 30);
    vt.feed(cycle("x", "a\r\n\r\n\r\n", 0).as_bytes());
    vt.feed(cycle("printf b", "b", 0).as_bytes());
    vt.feed(b"\r\n\x1b]133;A\x07$ ");
    let start = vt.last_output_block_start().unwrap();
    assert_eq!(vt.block_output(start).as_deref(), Some("b"));
    let first = vt.blocks()[0].start_line;
    assert_eq!(vt.block_output(first).as_deref(), Some("a"));
}

#[test]
fn last_output_block_ignores_in_progress_and_empty_enter_blocks() {
    let mut vt = new_vt(10, 30);
    vt.feed(cycle("echo one", "one\r\n", 0).as_bytes());
    vt.feed(b"\x1b]133;A\x07$ \x1b]133;B\x07\r\n\x1b]133;D;0\x07");
    vt.feed(b"\x1b]133;A\x07$ \x1b]133;B\x07slow\r\n\x1b]133;C\x07partial\r\n");
    let start = vt.last_output_block_start().unwrap();
    assert_eq!(vt.block_output(start).as_deref(), Some("one"));
}

#[test]
fn block_output_is_none_for_unknown_block_and_empty_for_silent_command() {
    let mut vt = new_vt(10, 30);
    vt.feed(cycle("true", "", 0).as_bytes());
    vt.feed(b"\x1b]133;A\x07$ ");
    assert_eq!(vt.block_output(12345), None);
    let start = vt.last_output_block_start().unwrap();
    assert_eq!(vt.block_output(start), None);
}

#[test]
fn block_output_survives_scrollback() {
    let mut vt = new_vt(4, 30);
    vt.feed(cycle("first", "alpha\r\nbeta\r\n", 0).as_bytes());
    for i in 0..8 {
        vt.feed(cycle(&format!("c{i}"), "o\r\n", 0).as_bytes());
    }
    vt.feed(b"\x1b]133;A\x07$ ");
    let first = vt.blocks()[0].start_line;
    assert_eq!(vt.block_output(first).as_deref(), Some("alpha\nbeta"));
}

#[test]
fn select_block_output_selects_exactly_the_output_text() {
    let mut vt = new_vt(10, 30);
    vt.feed(cycle("echo hi", "hi\r\nthere\r\n", 0).as_bytes());
    vt.feed(b"\x1b]133;A\x07$ ");
    let start = vt.last_output_block_start().unwrap();
    assert!(vt.select_block_output(start));
    assert!(vt.has_selection());
    assert_eq!(vt.selected_text().as_deref().map(str::trim_end), Some("hi\nthere"));
}

#[test]
fn select_block_output_is_false_for_unknown_block() {
    let mut vt = new_vt(10, 30);
    assert!(!vt.select_block_output(7));
    assert!(!vt.has_selection());
}

#[test]
fn block_command_returns_the_typed_command_without_the_prompt() {
    let mut vt = new_vt(10, 40);
    vt.feed(cycle("cargo build --release", "ok\r\n", 0).as_bytes());
    let start = vt.blocks()[0].start_line;
    assert_eq!(vt.block_command(start).as_deref(), Some("cargo build --release"));
}

#[test]
fn block_command_skips_a_multiline_prompt() {
    let mut vt = new_vt(10, 40);
    vt.feed(b"\x1b]133;A\x07~/proj main\r\n> \x1b]133;B\x07ls -la\r\n\x1b]133;C\x07x\r\n\x1b]133;D;0\x07");
    let start = vt.blocks()[0].start_line;
    assert_eq!(vt.block_command(start).as_deref(), Some("ls -la"));
}

#[test]
fn finished_blocks_are_reported_once_with_a_duration() {
    let mut vt = new_vt(10, 30);
    vt.feed(cycle("a", "o\r\n", 0).as_bytes());
    vt.feed(cycle("b", "o\r\n", 2).as_bytes());
    let finished = vt.take_finished_blocks();
    assert_eq!(finished.len(), 2);
    assert_eq!(finished[1].exit_code, Some(2));
    assert!(finished[0].duration().is_some());
    assert!(vt.take_finished_blocks().is_empty());
}

#[test]
fn blocks_without_a_command_executed_mark_are_not_reported_as_finished() {
    let mut vt = new_vt(10, 30);
    vt.feed(b"\x1b]133;A\x07$ \x1b]133;D;0\x07");
    assert!(vt.take_finished_blocks().is_empty());
    assert!(vt.blocks()[0].duration().is_none());
}

#[test]
fn pending_finished_blocks_are_capped() {
    let mut vt = new_vt(10, 30);
    for i in 0..200 {
        vt.feed(cycle(&format!("c{i}"), "", 0).as_bytes());
    }
    assert!(vt.take_finished_blocks().len() <= 64);
}
