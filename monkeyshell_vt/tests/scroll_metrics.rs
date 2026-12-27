use monkeyshell_vt::{Rgb, Scroll, ScrollMetrics, Vt};

fn new_vt(rows: u16, cols: u16) -> Vt {
    Vt::new(rows, cols, Rgb { r: 0xd3, g: 0xd7, b: 0xcf }, Rgb { r: 0, g: 0, b: 0 })
}

fn feed_lines(vt: &mut Vt, count: u32) {
    for i in 0..count {
        vt.feed(format!("line{i}\r\n").as_bytes());
    }
}

#[test]
fn a_fresh_terminal_has_no_history() {
    let vt = new_vt(5, 20);
    assert_eq!(vt.scroll_metrics(), ScrollMetrics { history: 0, offset: 0, rows: 5 });
}

#[test]
fn metrics_follow_output_and_scrolling() {
    let mut vt = new_vt(5, 20);
    feed_lines(&mut vt, 30);
    let at_bottom = vt.scroll_metrics();
    assert_eq!(at_bottom.rows, 5);
    assert_eq!(at_bottom.offset, 0);
    assert!(at_bottom.history >= 25);
    vt.scroll(Scroll::Delta(7));
    assert_eq!(vt.scroll_metrics().offset, 7);
    vt.scroll(Scroll::Top);
    let top = vt.scroll_metrics();
    assert_eq!(top.offset, top.history);
}

#[test]
fn set_scroll_offset_is_absolute_and_clamped() {
    let mut vt = new_vt(5, 20);
    feed_lines(&mut vt, 30);
    let history = vt.scroll_metrics().history;
    vt.set_scroll_offset(10);
    assert_eq!(vt.scroll_metrics().offset, 10);
    vt.set_scroll_offset(3);
    assert_eq!(vt.scroll_metrics().offset, 3);
    vt.set_scroll_offset(usize::MAX);
    assert_eq!(vt.scroll_metrics().offset, history);
    vt.set_scroll_offset(0);
    assert_eq!(vt.scroll_metrics().offset, 0);
}

#[test]
fn prompt_lines_are_absolute_and_ordered() {
    let mut vt = new_vt(5, 20);
    for i in 0..4 {
        vt.feed(format!("\x1b]133;A\x07$ \x1b]133;B\x07cmd{i}\r\n\x1b]133;C\x07out\r\nout\r\n\x1b]133;D;0\x07").as_bytes());
    }
    let lines = vt.prompt_lines();
    assert_eq!(lines.len(), 4);
    assert!(lines.windows(2).all(|pair| pair[0] < pair[1]));
    assert!(lines.iter().all(|line| *line >= 0));
}

#[test]
fn no_prompt_marks_gives_an_empty_list() {
    let mut vt = new_vt(5, 20);
    feed_lines(&mut vt, 10);
    assert!(vt.prompt_lines().is_empty());
}
