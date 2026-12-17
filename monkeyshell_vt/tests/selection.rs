use monkeyshell_vt::{CellEdge, SelectionKind, Vt};

fn tango_default_fg() -> monkeyshell_vt::Rgb {
    monkeyshell_vt::Rgb {
        r: 0xd3,
        g: 0xd7,
        b: 0xcf,
    }
}

fn tango_default_bg() -> monkeyshell_vt::Rgb {
    monkeyshell_vt::Rgb {
        r: 0x00,
        g: 0x00,
        b: 0x00,
    }
}

#[test]
fn simple_selection_extracts_the_exact_substring() {
    let mut vt = Vt::new(1, 20, tango_default_fg(), tango_default_bg());
    vt.feed(b"hello world");

    vt.start_selection(SelectionKind::Simple, 0, 0, CellEdge::Left);
    vt.update_selection(0, 4, CellEdge::Right);

    assert_eq!(vt.selected_text(), Some("hello".to_string()));
}

#[test]
fn semantic_selection_expands_to_word_boundaries() {
    let mut vt = Vt::new(1, 20, tango_default_fg(), tango_default_bg());
    vt.feed(b"hello world");

    vt.start_selection(SelectionKind::Semantic, 0, 8, CellEdge::Left);

    assert_eq!(vt.selected_text(), Some("world".to_string()));
}

#[test]
fn lines_selection_grabs_the_whole_line_and_no_other() {
    let mut vt = Vt::new(3, 20, tango_default_fg(), tango_default_bg());
    vt.feed(b"firstrow\r\nsecondrow");

    vt.start_selection(SelectionKind::Lines, 0, 3, CellEdge::Left);

    let text = vt.selected_text().expect("lines selection should extract text");
    assert!(text.contains("firstrow"));
    assert!(!text.contains("secondrow"));
}

#[test]
fn is_cell_selected_matches_the_simple_selection_extents() {
    let mut vt = Vt::new(1, 20, tango_default_fg(), tango_default_bg());
    vt.feed(b"hello world");

    vt.start_selection(SelectionKind::Simple, 0, 0, CellEdge::Left);
    vt.update_selection(0, 4, CellEdge::Right);

    assert!(vt.is_cell_selected(0, 0));
    assert!(vt.is_cell_selected(0, 4));
    assert!(!vt.is_cell_selected(0, 5));
}

#[test]
fn clearing_selection_removes_the_highlight_and_the_text() {
    let mut vt = Vt::new(1, 20, tango_default_fg(), tango_default_bg());
    vt.feed(b"hello world");

    vt.start_selection(SelectionKind::Simple, 0, 0, CellEdge::Left);
    vt.update_selection(0, 4, CellEdge::Right);
    assert!(vt.has_selection());

    vt.clear_selection();

    assert!(!vt.has_selection());
    assert!(!vt.is_cell_selected(0, 0));
    assert_eq!(vt.selected_text(), None);
}

#[test]
fn a_click_with_no_drag_has_no_selected_text() {
    let mut vt = Vt::new(1, 20, tango_default_fg(), tango_default_bg());
    vt.feed(b"hello world");

    vt.start_selection(SelectionKind::Simple, 0, 3, CellEdge::Left);

    assert_eq!(vt.selected_text(), None);
}

#[test]
fn selection_api_never_panics_on_an_empty_grid() {
    let mut vt = Vt::new(0, 0, tango_default_fg(), tango_default_bg());

    vt.start_selection(SelectionKind::Simple, 5, 5, CellEdge::Left);
    vt.update_selection(50, 50, CellEdge::Right);
    assert!(!vt.is_cell_selected(0, 0));
    assert_eq!(vt.selected_text(), None);
    vt.clear_selection();
}

#[test]
fn selection_api_never_panics_on_out_of_range_coordinates() {
    let mut vt = Vt::new(3, 10, tango_default_fg(), tango_default_bg());

    vt.start_selection(SelectionKind::Lines, 1000, 1000, CellEdge::Left);
    vt.update_selection(2000, 2000, CellEdge::Right);

    let _ = vt.selected_text();
    let _ = vt.is_cell_selected(5000, 5000);
}

#[test]
fn block_selection_round_trips_through_the_kind_mapping() {
    let mut vt = Vt::new(3, 20, tango_default_fg(), tango_default_bg());
    vt.feed(b"abcdefgh\r\nijklmnop\r\nqrstuvwx");

    vt.start_selection(SelectionKind::Block, 0, 2, CellEdge::Left);
    vt.update_selection(2, 4, CellEdge::Right);

    let text = vt.selected_text().expect("block selection should extract text");
    assert!(text.contains("cde"));
    assert!(text.contains("klm"));
    assert!(text.contains("stu"));
}

fn word_at(text: &str, col: u16, word_chars: Option<&str>) -> Option<String> {
    let mut vt = Vt::new(1, 80, tango_default_fg(), tango_default_bg());
    if let Some(chars) = word_chars {
        vt.set_word_chars(chars);
    }
    vt.feed(text.as_bytes());
    vt.start_selection(SelectionKind::Semantic, 0, col, CellEdge::Left);
    vt.selected_text()
}

#[test]
fn the_default_word_chars_keep_paths_urls_and_dashes_in_one_word() {
    let default = monkeyshell_config_default_word_chars();
    assert_eq!(word_at("cd /usr/local/bin/foo-bar now", 8, Some(&default)).as_deref(), Some("/usr/local/bin/foo-bar"));
    assert_eq!(
        word_at("see https://example.com/a?b=1&c=2#x ok", 12, Some(&default)).as_deref(),
        Some("https://example.com/a?b=1&c=2#x")
    );
    assert_eq!(word_at("a my-long-name b", 5, Some(&default)).as_deref(), Some("my-long-name"));
}

#[test]
fn an_empty_word_chars_splits_on_every_punctuation_mark() {
    assert_eq!(word_at("cd /usr/local/bin now", 9, Some("")).as_deref(), Some("local"));
    assert_eq!(word_at("a my-long-name b", 2, Some("")).as_deref(), Some("my"));
}

#[test]
fn word_chars_can_be_changed_after_creation_and_only_affects_listed_characters() {
    assert_eq!(word_at("x foo.bar y", 3, Some(".")).as_deref(), Some("foo.bar"));
    assert_eq!(word_at("x foo.bar y", 3, Some("-")).as_deref(), Some("foo"));
    assert_eq!(word_at("x foo bar y", 3, Some(" ")).as_deref(), Some("x foo bar y"));
}

#[test]
fn the_engine_default_still_applies_when_word_chars_were_never_set() {
    assert_eq!(word_at("hello world", 8, None).as_deref(), Some("world"));
}

fn monkeyshell_config_default_word_chars() -> String {
    "-,./?%&#:_=+@~".to_string()
}
