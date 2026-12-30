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
