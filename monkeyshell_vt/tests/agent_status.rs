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

fn new_vt() -> monkeyshell_vt::Vt {
    monkeyshell_vt::Vt::new(5, 10, tango_default_fg(), tango_default_bg())
}

#[test]
fn agent_status_is_idle_before_any_osc_7501_sequence() {
    let vt = new_vt();
    assert_eq!(vt.agent_status(), monkeyshell_vt::AgentStatus::Idle);
}

#[test]
fn osc_7501_working_sets_working_status() {
    let mut vt = new_vt();
    vt.feed(b"\x1b]7501;state=working:app=claude-code\x07");
    assert_eq!(vt.agent_status(), monkeyshell_vt::AgentStatus::Working);
}

#[test]
fn osc_7501_done_sets_done_status() {
    let mut vt = new_vt();
    vt.feed(b"\x1b]7501;state=done:app=claude-code\x07");
    assert_eq!(vt.agent_status(), monkeyshell_vt::AgentStatus::Done);
}

#[test]
fn osc_7501_blocked_sets_blocked_status() {
    let mut vt = new_vt();
    vt.feed(b"\x1b]7501;state=blocked:app=claude-code:kind=permission\x07");
    assert_eq!(vt.agent_status(), monkeyshell_vt::AgentStatus::Blocked);
}

#[test]
fn osc_7501_error_sets_error_status() {
    let mut vt = new_vt();
    vt.feed(b"\x1b]7501;state=error:app=claude-code\x07");
    assert_eq!(vt.agent_status(), monkeyshell_vt::AgentStatus::Error);
}

#[test]
fn osc_7501_idle_sets_idle_status_explicitly() {
    let mut vt = new_vt();
    vt.feed(b"\x1b]7501;state=working:app=claude-code\x07");
    vt.feed(b"\x1b]7501;state=idle:app=claude-code\x07");
    assert_eq!(vt.agent_status(), monkeyshell_vt::AgentStatus::Idle);
}

#[test]
fn osc_7501_state_clear_resets_to_idle() {
    let mut vt = new_vt();
    vt.feed(b"\x1b]7501;state=working:app=claude-code\x07");
    vt.feed(b"\x1b]7501;state=clear\x07");
    assert_eq!(vt.agent_status(), monkeyshell_vt::AgentStatus::Idle);
}

#[test]
fn osc_7501_terminated_with_st_also_works() {
    let mut vt = new_vt();
    vt.feed(b"\x1b]7501;state=working:app=claude-code\x1b\\");
    assert_eq!(vt.agent_status(), monkeyshell_vt::AgentStatus::Working);
}

#[test]
fn osc_7501_sequence_split_across_multiple_feed_calls_still_parses() {
    let mut vt = new_vt();
    vt.feed(b"\x1b]75");
    vt.feed(b"01;state=wor");
    vt.feed(b"king:app=claude-code\x07");
    assert_eq!(vt.agent_status(), monkeyshell_vt::AgentStatus::Working);
}

#[test]
fn osc_7501_mixed_into_other_shell_output_still_parses() {
    let mut vt = new_vt();
    vt.feed(b"some normal output\r\n\x1b]7501;state=done:app=claude-code\x07more output\r\n");
    assert_eq!(vt.agent_status(), monkeyshell_vt::AgentStatus::Done);
}

#[test]
fn osc_7501_with_unrecognized_state_value_leaves_status_unchanged() {
    let mut vt = new_vt();
    vt.feed(b"\x1b]7501;state=working:app=claude-code\x07");
    vt.feed(b"\x1b]7501;state=totally-unknown-future-state:app=claude-code\x07");
    assert_eq!(vt.agent_status(), monkeyshell_vt::AgentStatus::Working);
}

#[test]
fn osc_7501_subagent_entry_with_id_does_not_affect_the_pane_level_status() {
    let mut vt = new_vt();
    vt.feed(b"\x1b]7501;state=working:app=claude-code\x07");
    vt.feed(b"\x1b]7501;state=blocked:app=claude-code:id=sub-1:kind=permission\x07");
    assert_eq!(vt.agent_status(), monkeyshell_vt::AgentStatus::Working);
}

#[test]
fn other_osc_codes_do_not_affect_agent_status() {
    let mut vt = new_vt();
    vt.feed(b"\x1b]7501;state=blocked:app=claude-code\x07");
    vt.feed(b"\x1b]0;some window title\x07");
    assert_eq!(vt.agent_status(), monkeyshell_vt::AgentStatus::Blocked);
}

#[test]
fn malformed_osc_7501_without_a_terminator_does_not_panic_and_does_not_change_status() {
    let mut vt = new_vt();
    vt.feed(b"\x1b]7501;state=working:app=claude-code");
    assert_eq!(vt.agent_status(), monkeyshell_vt::AgentStatus::Idle);
}

#[test]
fn an_oversized_unterminated_osc_7501_payload_is_abandoned_without_panicking() {
    let mut vt = new_vt();
    let huge_garbage = vec![b'x'; 1 << 16];
    vt.feed(b"\x1b]7501;");
    vt.feed(&huge_garbage);

    vt.feed(b"\x1b]7501;state=working:app=claude-code\x07");
    assert_eq!(vt.agent_status(), monkeyshell_vt::AgentStatus::Working);
}

#[test]
fn osc_7501_aborted_by_can_byte_is_discarded_without_panicking() {
    let mut vt = new_vt();
    vt.feed(b"\x1b]7501;state=working:app=claude-code\x18");
    assert_eq!(vt.agent_status(), monkeyshell_vt::AgentStatus::Idle);

    vt.feed(b"\x1b]7501;state=done:app=claude-code\x07");
    assert_eq!(vt.agent_status(), monkeyshell_vt::AgentStatus::Done);
}

#[test]
fn invalid_utf8_inside_the_osc_7501_payload_does_not_panic() {
    let mut vt = new_vt();
    let mut bytes = b"\x1b]7501;state=".to_vec();
    bytes.extend_from_slice(&[0xff, 0xfe]);
    bytes.push(0x07);
    vt.feed(&bytes);
    assert_eq!(vt.agent_status(), monkeyshell_vt::AgentStatus::Idle);
}

const PROBE_REPLY: &[u8] =
    b"\x1b]7501;?:states=idle,working,done,blocked,error:kinds=permission,question,auth\x1b\\";

#[test]
fn the_probe_reply_matches_the_program_status_protocol_format() {
    let mut vt = new_vt();
    vt.feed(b"\x1b]7501;?\x1b\\");
    assert_eq!(vt.take_pending_writes(), PROBE_REPLY.to_vec());
}

#[test]
fn the_probe_terminated_with_bel_is_answered() {
    let mut vt = new_vt();
    vt.feed(b"\x1b]7501;?\x07");
    assert_eq!(vt.take_pending_writes(), PROBE_REPLY.to_vec());
}

#[test]
fn the_probe_reply_comes_before_the_device_attributes_reply_in_one_chunk() {
    let mut vt = new_vt();
    vt.feed(b"\x1b]7501;?\x1b\\\x1b[c");
    let writes = vt.take_pending_writes();
    assert!(writes.starts_with(PROBE_REPLY), "{writes:?}");
    assert!(writes.len() > PROBE_REPLY.len());
}

#[test]
fn a_device_attributes_query_before_the_probe_keeps_its_own_order() {
    let mut vt = new_vt();
    vt.feed(b"\x1b[c\x1b]7501;?\x1b\\");
    let writes = vt.take_pending_writes();
    assert!(writes.ends_with(PROBE_REPLY), "{writes:?}");
    assert!(!writes.starts_with(PROBE_REPLY));
}

#[test]
fn the_probe_split_across_feeds_is_answered_once() {
    let mut vt = new_vt();
    vt.feed(b"\x1b]75");
    vt.feed(b"01;");
    assert!(vt.take_pending_writes().is_empty());
    vt.feed(b"?\x1b");
    assert!(vt.take_pending_writes().is_empty());
    vt.feed(b"\\");
    assert_eq!(vt.take_pending_writes(), PROBE_REPLY.to_vec());
}

#[test]
fn a_probe_with_trailing_garbage_is_not_answered_and_does_not_panic() {
    let mut vt = new_vt();
    vt.feed(b"\x1b]7501;?garbage\x07");
    vt.feed(b"\x1b]7501;??\x07");
    vt.feed(b"\x1b]7501;\xff?\x07");
    assert!(vt.take_pending_writes().is_empty());
    assert_eq!(vt.agent_status(), monkeyshell_vt::AgentStatus::Idle);
}

#[test]
fn the_probe_does_not_change_the_agent_status() {
    let mut vt = new_vt();
    vt.feed(b"\x1b]7501;state=working\x07\x1b]7501;?\x07");
    assert_eq!(vt.agent_status(), monkeyshell_vt::AgentStatus::Working);
}

fn report(vt: &monkeyshell_vt::Vt) -> monkeyshell_vt::AgentReport {
    vt.agent_report()
}

#[test]
fn the_report_carries_kind_and_app() {
    let mut vt = new_vt();
    vt.feed(b"\x1b]7501;state=blocked:kind=question:app=claude-code\x07");
    assert_eq!(
        report(&vt),
        monkeyshell_vt::AgentReport {
            status: monkeyshell_vt::AgentStatus::Blocked,
            kind: Some(monkeyshell_vt::AgentKind::Question),
            app: Some("claude-code".to_string()),
        }
    );
}

#[test]
fn kind_is_only_kept_for_the_blocked_state() {
    let mut vt = new_vt();
    vt.feed(b"\x1b]7501;state=working:kind=permission\x07");
    assert_eq!(report(&vt).status, monkeyshell_vt::AgentStatus::Working);
    assert_eq!(report(&vt).kind, None);
}

#[test]
fn an_invalid_kind_discards_the_whole_report() {
    let mut vt = new_vt();
    vt.feed(b"\x1b]7501;state=working\x07");
    vt.feed(b"\x1b]7501;state=blocked:kind=bogus\x07");
    assert_eq!(vt.agent_status(), monkeyshell_vt::AgentStatus::Working);
}

#[test]
fn child_records_drive_the_status_when_there_is_no_root_record() {
    let mut vt = new_vt();
    vt.feed(b"\x1b]7501;state=working:id=a\x07");
    vt.feed(b"\x1b]7501;state=blocked:kind=permission:id=b\x07");
    assert_eq!(vt.agent_status(), monkeyshell_vt::AgentStatus::Blocked);
    assert_eq!(report(&vt).kind, Some(monkeyshell_vt::AgentKind::Permission));
}

#[test]
fn the_root_record_wins_over_children() {
    let mut vt = new_vt();
    vt.feed(b"\x1b]7501;state=blocked:id=a\x07");
    vt.feed(b"\x1b]7501;state=done\x07");
    assert_eq!(vt.agent_status(), monkeyshell_vt::AgentStatus::Done);
}

#[test]
fn clear_with_id_removes_only_that_record() {
    let mut vt = new_vt();
    vt.feed(b"\x1b]7501;state=blocked:id=a\x07");
    vt.feed(b"\x1b]7501;state=working:id=b\x07");
    vt.feed(b"\x1b]7501;state=clear:id=a\x07");
    assert_eq!(vt.agent_status(), monkeyshell_vt::AgentStatus::Working);
}

#[test]
fn clear_without_id_removes_every_record() {
    let mut vt = new_vt();
    vt.feed(b"\x1b]7501;state=working\x07");
    vt.feed(b"\x1b]7501;state=blocked:id=a\x07");
    vt.feed(b"\x1b]7501;state=clear\x07");
    assert_eq!(vt.agent_status(), monkeyshell_vt::AgentStatus::Idle);
    assert!(!vt.agent_report_received());
}

#[test]
fn the_last_report_for_the_same_id_replaces_the_record() {
    let mut vt = new_vt();
    vt.feed(b"\x1b]7501;state=blocked:id=a\x07");
    vt.feed(b"\x1b]7501;state=done:id=a\x07");
    assert_eq!(vt.agent_status(), monkeyshell_vt::AgentStatus::Done);
}

#[test]
fn the_last_duplicate_key_wins() {
    let mut vt = new_vt();
    vt.feed(b"\x1b]7501;state=working:state=done\x07");
    assert_eq!(vt.agent_status(), monkeyshell_vt::AgentStatus::Done);
}

#[test]
fn ids_beyond_the_depth_or_size_limits_are_discarded() {
    let mut vt = new_vt();
    vt.feed(b"\x1b]7501;state=working:id=a/b/c/d/e/f/g/h/i\x07");
    assert!(!vt.agent_report_received());
    let long = "x".repeat(129);
    vt.feed(format!("\x1b]7501;state=working:id={long}\x07").as_bytes());
    assert!(!vt.agent_report_received());
    vt.feed(b"\x1b]7501;state=working:id=a//b\x07");
    assert!(!vt.agent_report_received());
    vt.feed(b"\x1b]7501;state=working:id=a/b/c/d/e/f/g/h\x07");
    assert!(vt.agent_report_received());
}

#[test]
fn progress_out_of_range_discards_the_report() {
    let mut vt = new_vt();
    vt.feed(b"\x1b]7501;state=working:progress=101\x07");
    assert!(!vt.agent_report_received());
    vt.feed(b"\x1b]7501;state=working:progress=abc\x07");
    assert!(!vt.agent_report_received());
    vt.feed(b"\x1b]7501;state=working:progress=100\x07");
    assert!(vt.agent_report_received());
}

#[test]
fn child_records_are_capped_at_sixty_four() {
    let mut vt = new_vt();
    for index in 0..70 {
        vt.feed(format!("\x1b]7501;state=working:id=c{index}\x07").as_bytes());
    }
    vt.feed(b"\x1b]7501;state=blocked:id=c69\x07");
    assert_eq!(vt.agent_status(), monkeyshell_vt::AgentStatus::Working);
    vt.feed(b"\x1b]7501;state=blocked:id=c0\x07");
    assert_eq!(vt.agent_status(), monkeyshell_vt::AgentStatus::Blocked);
}

#[test]
fn invalid_base64_in_msg_or_title_does_not_discard_the_report() {
    let mut vt = new_vt();
    vt.feed(b"\x1b]7501;state=working:msg=@@@:title=!!\x07");
    assert_eq!(vt.agent_status(), monkeyshell_vt::AgentStatus::Working);
}

#[test]
fn a_payload_over_the_4096_byte_limit_is_discarded_entirely() {
    let mut vt = new_vt();
    let pad = "a".repeat(4100);
    vt.feed(format!("\x1b]7501;state=working:app={pad}\x07").as_bytes());
    assert!(!vt.agent_report_received());
}

#[test]
fn a_new_prompt_mark_drops_working_to_idle() {
    let mut vt = new_vt();
    vt.feed(b"\x1b]7501;state=working\x07");
    vt.feed(b"\x1b]133;A\x07");
    assert_eq!(vt.agent_status(), monkeyshell_vt::AgentStatus::Idle);
}

#[test]
fn a_new_prompt_mark_drops_blocked_and_its_kind() {
    let mut vt = new_vt();
    vt.feed(b"\x1b]7501;state=blocked:kind=permission:id=a\x07");
    vt.feed(b"\x1b]133;A\x1b\\");
    assert_eq!(report(&vt).status, monkeyshell_vt::AgentStatus::Idle);
    assert_eq!(report(&vt).kind, None);
}

#[test]
fn done_and_error_survive_a_new_prompt_mark() {
    let mut vt = new_vt();
    vt.feed(b"\x1b]7501;state=done\x07\x1b]133;A\x07");
    assert_eq!(vt.agent_status(), monkeyshell_vt::AgentStatus::Done);
    vt.feed(b"\x1b]7501;state=error\x07\x1b]133;A\x07");
    assert_eq!(vt.agent_status(), monkeyshell_vt::AgentStatus::Error);
}

#[test]
fn dropping_transient_status_directly_keeps_done() {
    let mut vt = new_vt();
    vt.feed(b"\x1b]7501;state=working:id=a\x07\x1b]7501;state=done\x07");
    vt.drop_transient_agent_status();
    assert_eq!(vt.agent_status(), monkeyshell_vt::AgentStatus::Done);
}

#[test]
fn only_the_prompt_start_mark_resets_not_the_command_marks() {
    let mut vt = new_vt();
    vt.feed(b"\x1b]7501;state=working\x07\x1b]133;B\x07\x1b]133;C\x07");
    assert_eq!(vt.agent_status(), monkeyshell_vt::AgentStatus::Working);
}
