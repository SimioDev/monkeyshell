use base64::Engine;

fn new_vt(rows: u16, cols: u16) -> monkeyshell_vt::Vt {
    let fg = monkeyshell_vt::Rgb { r: 0xd3, g: 0xd7, b: 0xcf };
    let bg = monkeyshell_vt::Rgb { r: 0, g: 0, b: 0 };
    let mut vt = monkeyshell_vt::Vt::new(rows, cols, fg, bg);
    vt.set_cell_size(10, 20);
    vt
}

fn image_sequence(extra: &str, width: u32, height: u32) -> String {
    let pixels = vec![120u8; (width * height * 4) as usize];
    let data = base64::engine::general_purpose::STANDARD.encode(pixels);
    format!("\x1b_Ga=T,f=32,s={width},v={height}{extra};{data}\x1b\\")
}

#[test]
fn image_is_placed_at_the_cursor_and_moves_it_below() {
    let mut vt = new_vt(10, 40);
    vt.feed(b"ab\r\n");
    vt.feed(image_sequence(",i=1", 30, 40).as_bytes());
    let placements = vt.image_placements();
    assert_eq!(placements.len(), 1);
    assert_eq!((placements[0].viewport_row, placements[0].col), (1, 0));
    assert_eq!((placements[0].cols, placements[0].rows), (3, 2));
    assert_eq!(vt.cursor_position(), Some((2, 3)));
}

#[test]
fn acknowledgement_is_written_back_to_the_pty() {
    let mut vt = new_vt(10, 40);
    vt.feed(image_sequence(",i=9", 2, 2).as_bytes());
    assert_eq!(vt.take_pending_writes(), b"\x1b_Gi=9;OK\x1b\\".to_vec());
}

#[test]
fn keep_cursor_policy_leaves_the_cursor_alone() {
    let mut vt = new_vt(10, 40);
    vt.feed(image_sequence(",i=1,C=1", 30, 40).as_bytes());
    assert_eq!(vt.cursor_position(), Some((0, 0)));
}

#[test]
fn placement_scrolls_with_the_text() {
    let mut vt = new_vt(5, 40);
    vt.feed(image_sequence(",i=1", 10, 20).as_bytes());
    vt.feed(b"\r\n\r\n\r\n\r\n\r\n\r\n\r\n");
    assert!(vt.image_placements().is_empty());
    vt.set_scroll_offset(vt.scroll_metrics().history);
    assert_eq!(vt.image_placements().len(), 1);
}

#[test]
fn clear_screen_removes_visible_images() {
    let mut vt = new_vt(10, 40);
    vt.feed(image_sequence(",i=1", 10, 20).as_bytes());
    vt.feed(b"\x1b[H\x1b[2J");
    assert!(vt.image_placements().is_empty());
}

#[test]
fn delete_command_removes_placements() {
    let mut vt = new_vt(10, 40);
    vt.feed(image_sequence(",i=1", 10, 20).as_bytes());
    vt.feed(b"\x1b_Ga=d,d=a\x1b\\");
    assert!(vt.image_placements().is_empty());
}

#[test]
fn alt_screen_images_do_not_leak_into_the_main_screen() {
    let mut vt = new_vt(10, 40);
    vt.feed(b"\x1b[?1049h");
    vt.feed(image_sequence(",i=1", 10, 20).as_bytes());
    assert_eq!(vt.image_placements().len(), 1);
    vt.feed(b"\x1b[?1049l");
    assert!(vt.image_placements().is_empty());
}

#[test]
fn image_data_split_across_feeds_still_places() {
    let mut vt = new_vt(10, 40);
    let sequence = image_sequence(",i=3", 20, 20);
    let bytes = sequence.as_bytes();
    for chunk in bytes.chunks(7) {
        vt.feed(chunk);
    }
    assert_eq!(vt.image_placements().len(), 1);
}

#[test]
fn garbage_graphics_commands_never_panic_and_keep_text_flowing() {
    let mut vt = new_vt(10, 40);
    vt.feed(b"\x1b_G\xff\xfe;;;===\x1b\\\x1b_Ga=p,i=77\x1b\\\x1b_Gm=1;AAAA\x1b\\ok");
    assert!(vt.image_placements().is_empty());
    assert!(vt.recent_text(None).contains("ok"));
}

#[test]
fn placement_keeps_following_its_text_after_the_scrollback_is_full() {
    let mut vt = new_vt(10, 40);
    let filler = "x\r\n".repeat(vt.scrollback_limit() + 50);
    vt.feed(filler.as_bytes());
    assert_eq!(vt.scrollback_len(), vt.scrollback_limit());
    vt.feed(image_sequence(",i=1", 10, 20).as_bytes());
    let before = vt.image_placements()[0].viewport_row;
    vt.feed(b"\r\n\r\n\r\n");
    assert_eq!(vt.image_placements()[0].viewport_row, before - 3);
}

#[test]
fn one_huge_feed_does_not_desync_images_placed_after_it() {
    let mut vt = new_vt(10, 40);
    vt.set_scrollback_lines(100);
    vt.feed("x\r\n".repeat(5000).as_bytes());
    vt.feed(image_sequence(",i=2", 10, 20).as_bytes());
    let before = vt.image_placements()[0].viewport_row;
    vt.feed("z\r\n".repeat(2).as_bytes());
    assert_eq!(vt.image_placements()[0].viewport_row, before - 2);
}

#[test]
fn an_image_inside_a_huge_feed_lands_on_its_own_row() {
    let mut vt = new_vt(10, 40);
    vt.set_scrollback_lines(100);
    let mut data = "x\r\n".repeat(3000).into_bytes();
    data.extend_from_slice(image_sequence(",i=3", 10, 20).as_bytes());
    data.extend_from_slice(b"\r\n\r\n");
    vt.feed(&data);
    let placements = vt.image_placements();
    assert_eq!(placements.len(), 1);
    assert!(placements[0].viewport_row >= 0 && placements[0].viewport_row < 10);
}

#[test]
fn scrollback_len_never_exceeds_the_configured_limit() {
    let mut vt = new_vt(10, 40);
    vt.set_scrollback_lines(200);
    vt.feed("x\r\n".repeat(5000).as_bytes());
    assert!(vt.scrollback_len() <= 200);
    assert_eq!(vt.scroll_metrics().history, vt.scrollback_len());
}

#[test]
fn block_marks_keep_following_their_text_after_the_scrollback_is_full() {
    let mut vt = new_vt(10, 40);
    vt.set_scrollback_lines(100);
    vt.feed("x\r\n".repeat(400).as_bytes());
    vt.feed(b"\x1b]133;A\x07$ \x1b]133;B\x07ls\r\n\x1b]133;C\x07out\r\n\x1b]133;D;0\x07");
    let start = |vt: &monkeyshell_vt::Vt| vt.block_viewport_line(vt.blocks().last().unwrap().start_line);
    let before = start(&vt).expect("the block starts inside the viewport");
    vt.feed(b"\r\n\r\n");
    assert_eq!(start(&vt), Some(before - 2));
}
