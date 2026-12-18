use std::time::{Duration, Instant};

use monkeyshell_vt::{AgentStatus, HeuristicProfile, Rgb, Vt};

fn new_vt() -> Vt {
    Vt::new(5, 40, Rgb { r: 0xd3, g: 0xd7, b: 0xcf }, Rgb { r: 0, g: 0, b: 0 })
}

fn profile() -> HeuristicProfile {
    HeuristicProfile {
        title_working: "W".to_string(),
        title_idle: "I".to_string(),
        title_blocked: "B".to_string(),
        output: true,
    }
}

fn at(origin: Instant, millis: u64) -> Instant {
    origin + Duration::from_millis(millis)
}

#[test]
fn nothing_acts_without_a_profile() {
    let origin = Instant::now();
    let mut vt = new_vt();
    vt.feed_at(b"\x1b]9;4;1;10\x07\x1b]0;W\x07", origin);
    vt.feed_at(&[b'x'; 2000], at(origin, 10));
    assert_eq!(vt.heuristic_status_at(at(origin, 20)), None);
}

#[test]
fn osc_9_4_progress_drives_the_state() {
    let origin = Instant::now();
    let mut vt = new_vt();
    vt.set_heuristic_profile(Some(profile()));
    vt.feed_at(b"\x1b]9;4;1;10\x07", origin);
    assert_eq!(vt.heuristic_status_at(origin), Some(AgentStatus::Working));
    vt.feed_at(b"\x1b]9;4;0\x07", at(origin, 10));
    assert_eq!(vt.heuristic_status_at(at(origin, 10)), Some(AgentStatus::Done));
}

#[test]
fn a_notification_split_across_feeds_is_recognised() {
    let origin = Instant::now();
    let mut vt = new_vt();
    vt.set_heuristic_profile(Some(profile()));
    vt.feed_at(b"\x1b]777;notify;Codex;needs appr", origin);
    vt.feed_at(b"oval\x07", at(origin, 5));
    assert_eq!(vt.heuristic_status_at(at(origin, 5)), Some(AgentStatus::Blocked));
}

#[test]
fn window_titles_use_the_profile_glyphs() {
    let origin = Instant::now();
    let mut vt = new_vt();
    vt.set_heuristic_profile(Some(profile()));
    vt.feed_at(b"\x1b]0;W task\x07", origin);
    assert_eq!(vt.heuristic_status_at(origin), Some(AgentStatus::Working));
    vt.feed_at(b"\x1b]2;I task\x07", at(origin, 5));
    assert_eq!(vt.heuristic_status_at(at(origin, 5)), Some(AgentStatus::Done));
}

#[test]
fn a_title_set_before_the_profile_is_evaluated_when_it_arrives() {
    let origin = Instant::now();
    let mut vt = new_vt();
    vt.feed_at(b"\x1b]0;W task\x07", origin);
    vt.set_heuristic_profile(Some(profile()));
    assert_eq!(vt.heuristic_status_at(origin), Some(AgentStatus::Working));
}

#[test]
fn output_bursts_and_silence_drive_working_and_done() {
    let origin = Instant::now();
    let mut vt = new_vt();
    vt.set_heuristic_profile(Some(profile()));
    vt.feed_at(&[b'x'; 400], origin);
    assert_eq!(vt.heuristic_status_at(at(origin, 10)), Some(AgentStatus::Working));
    assert_eq!(vt.heuristic_status_at(at(origin, 3100)), Some(AgentStatus::Done));
}

#[test]
fn user_input_echo_is_not_counted() {
    let origin = Instant::now();
    let mut vt = new_vt();
    vt.set_heuristic_profile(Some(profile()));
    vt.note_user_input_at(origin);
    vt.feed_at(&[b'x'; 400], at(origin, 100));
    assert_eq!(vt.heuristic_status_at(at(origin, 110)), Some(AgentStatus::Idle));
}

#[test]
fn disabling_output_heuristics_leaves_titles_working() {
    let origin = Instant::now();
    let mut vt = new_vt();
    vt.set_heuristic_profile(Some(HeuristicProfile { output: false, ..profile() }));
    vt.feed_at(&[b'x'; 400], origin);
    assert_eq!(vt.heuristic_status_at(at(origin, 10)), Some(AgentStatus::Idle));
    vt.feed_at(b"\x1b]0;B\x07", at(origin, 20));
    assert_eq!(vt.heuristic_status_at(at(origin, 20)), Some(AgentStatus::Blocked));
}

#[test]
fn a_new_prompt_drops_transient_heuristic_state() {
    let origin = Instant::now();
    let mut vt = new_vt();
    vt.set_heuristic_profile(Some(profile()));
    vt.feed_at(b"\x1b]9;4;1\x07", origin);
    vt.feed_at(b"\x1b]133;A\x07", at(origin, 5));
    assert_eq!(vt.heuristic_status_at(at(origin, 5)), Some(AgentStatus::Idle));
}

#[test]
fn osc_7501_reports_stay_independent_of_the_heuristics() {
    let origin = Instant::now();
    let mut vt = new_vt();
    vt.set_heuristic_profile(Some(profile()));
    vt.feed_at(b"\x1b]7501;state=blocked\x07\x1b]9;4;1\x07", origin);
    assert_eq!(vt.agent_status(), AgentStatus::Blocked);
    assert!(vt.agent_report_received());
    assert_eq!(vt.heuristic_status_at(origin), Some(AgentStatus::Working));
}
