use std::time::{Duration, Instant};

use crate::AgentStatus;

const SCAN_CODE_CAP: usize = 16;
const SCAN_PAYLOAD_CAP: usize = 1024;
const OUTPUT_WINDOW: Duration = Duration::from_secs(1);
const OUTPUT_BURST_BYTES: usize = 256;
const INPUT_ECHO_WINDOW: Duration = Duration::from_millis(300);
const SILENCE_TO_DONE: Duration = Duration::from_secs(3);
const RESIZE_QUIET: Duration = Duration::from_millis(500);

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HeuristicProfile {
    pub title_working: String,
    pub title_idle: String,
    pub title_blocked: String,
    pub output: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum AgentSignal {
    ProgressWorking,
    ProgressClear,
    ProgressError,
    NotifyDone,
    NotifyBlocked,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ScanState {
    Ground,
    Escape,
    Code,
    Payload,
    PayloadEscape,
    Skip,
    SkipEscape,
}

#[derive(Clone)]
pub(crate) struct AttentionScanner {
    state: ScanState,
    code_buf: Vec<u8>,
    payload_buf: Vec<u8>,
}

impl Default for AttentionScanner {
    fn default() -> Self {
        AttentionScanner { state: ScanState::Ground, code_buf: Vec::new(), payload_buf: Vec::new() }
    }
}

fn classify_text(text: &str) -> AgentSignal {
    let lower = text.to_ascii_lowercase();
    if ["approval", "permission", "approve"].iter().any(|word| lower.contains(word)) {
        AgentSignal::NotifyBlocked
    } else {
        AgentSignal::NotifyDone
    }
}

fn parse_osc9(payload: &str) -> Option<AgentSignal> {
    if let Some(rest) = payload.strip_prefix("4;") {
        let mut parts = rest.split(';');
        return match parts.next()? {
            "1" | "3" => Some(AgentSignal::ProgressWorking),
            "0" => Some(AgentSignal::ProgressClear),
            "2" => Some(AgentSignal::ProgressError),
            _ => None,
        };
    }
    if payload == "4" {
        return None;
    }
    let first = payload.split(';').next().unwrap_or("");
    if !first.is_empty() && first.bytes().all(|byte| byte.is_ascii_digit()) && payload.contains(';') {
        return None;
    }
    if payload.is_empty() {
        return None;
    }
    Some(classify_text(payload))
}

fn parse_osc777(payload: &str) -> Option<AgentSignal> {
    let rest = payload.strip_prefix("notify;")?;
    Some(classify_text(rest))
}

impl AttentionScanner {
    fn finish(&self) -> Option<AgentSignal> {
        let text = std::str::from_utf8(&self.payload_buf).ok()?;
        match self.code_buf.as_slice() {
            b"9" => parse_osc9(text),
            b"777" => parse_osc777(text),
            _ => None,
        }
    }

    pub(crate) fn feed_byte(&mut self, byte: u8) -> Option<AgentSignal> {
        match self.state {
            ScanState::Ground => {
                if byte == 0x1b {
                    self.state = ScanState::Escape;
                }
            }
            ScanState::Escape => {
                if byte == b']' {
                    self.code_buf.clear();
                    self.state = ScanState::Code;
                } else {
                    self.state = ScanState::Ground;
                }
            }
            ScanState::Code => match byte {
                b';' => {
                    self.payload_buf.clear();
                    self.state = if self.code_buf == b"9" || self.code_buf == b"777" {
                        ScanState::Payload
                    } else {
                        ScanState::Skip
                    };
                }
                0x07 | 0x18 | 0x1a => self.state = ScanState::Ground,
                0x1b => self.state = ScanState::Escape,
                _ => {
                    if self.code_buf.len() < SCAN_CODE_CAP {
                        self.code_buf.push(byte);
                    } else {
                        self.state = ScanState::Ground;
                    }
                }
            },
            ScanState::Payload => match byte {
                0x07 => {
                    self.state = ScanState::Ground;
                    return self.finish();
                }
                0x18 | 0x1a => self.state = ScanState::Ground,
                0x1b => self.state = ScanState::PayloadEscape,
                _ => {
                    if self.payload_buf.len() < SCAN_PAYLOAD_CAP {
                        self.payload_buf.push(byte);
                    } else {
                        self.state = ScanState::Ground;
                    }
                }
            },
            ScanState::PayloadEscape => {
                let event = if byte == b'\\' { self.finish() } else { None };
                if byte == b']' {
                    self.code_buf.clear();
                    self.state = ScanState::Code;
                    return None;
                }
                self.state = if byte == 0x1b { ScanState::Escape } else { ScanState::Ground };
                return event;
            }
            ScanState::Skip => match byte {
                0x07 | 0x18 | 0x1a => self.state = ScanState::Ground,
                0x1b => self.state = ScanState::SkipEscape,
                _ => {}
            },
            ScanState::SkipEscape => {
                self.state = match byte {
                    b'\\' => ScanState::Ground,
                    0x1b => ScanState::Escape,
                    b']' => {
                        self.code_buf.clear();
                        ScanState::Code
                    }
                    _ => ScanState::Ground,
                };
            }
        }
        None
    }
}

#[derive(Debug, Default)]
pub struct HeuristicTracker {
    profile: Option<HeuristicProfile>,
    status: AgentStatus,
    working_by_output: bool,
    bidirectional: bool,
    window_start: Option<Instant>,
    window_bytes: usize,
    last_input: Option<Instant>,
    last_output: Option<Instant>,
    quiet_until: Option<Instant>,
}

impl HeuristicTracker {
    pub fn profile(&self) -> Option<&HeuristicProfile> {
        self.profile.as_ref()
    }

    pub fn set_profile(&mut self, profile: Option<HeuristicProfile>) {
        if self.profile == profile {
            return;
        }
        *self = HeuristicTracker { profile, ..HeuristicTracker::default() };
    }

    fn set_status(&mut self, status: AgentStatus) {
        self.status = status;
        self.working_by_output = false;
    }

    pub fn on_title(&mut self, title: &str) {
        let Some(profile) = self.profile.as_ref() else {
            return;
        };
        let Some(first) = title.chars().next() else {
            return;
        };
        let in_set = |set: &str| !set.is_empty() && set.contains(first);
        if in_set(&profile.title_blocked) {
            self.bidirectional = true;
            self.set_status(AgentStatus::Blocked);
        } else if in_set(&profile.title_working) {
            self.bidirectional = true;
            self.set_status(AgentStatus::Working);
        } else if in_set(&profile.title_idle) {
            self.bidirectional = true;
            let next = match self.status {
                AgentStatus::Working => AgentStatus::Done,
                AgentStatus::Blocked => AgentStatus::Idle,
                other => other,
            };
            self.set_status(next);
        }
    }

    pub(crate) fn on_signal(&mut self, signal: AgentSignal) {
        if self.profile.is_none() {
            return;
        }
        match signal {
            AgentSignal::ProgressWorking => {
                self.bidirectional = true;
                self.set_status(AgentStatus::Working);
            }
            AgentSignal::ProgressClear => {
                self.bidirectional = true;
                let next = if self.status == AgentStatus::Working { AgentStatus::Done } else { AgentStatus::Idle };
                self.set_status(next);
            }
            AgentSignal::ProgressError => {
                self.bidirectional = true;
                self.set_status(AgentStatus::Error);
            }
            AgentSignal::NotifyDone => self.set_status(AgentStatus::Done),
            AgentSignal::NotifyBlocked => self.set_status(AgentStatus::Blocked),
        }
    }

    pub fn on_output(&mut self, bytes: usize, now: Instant) {
        let Some(profile) = self.profile.as_ref() else {
            return;
        };
        if !profile.output || self.bidirectional || bytes == 0 {
            return;
        }
        if self.quiet_until.is_some_and(|until| now < until) {
            return;
        }
        if self.last_input.is_some_and(|input| now.saturating_duration_since(input) < INPUT_ECHO_WINDOW) {
            return;
        }
        if self.silence_elapsed(now) {
            self.set_status(AgentStatus::Done);
        }
        match self.window_start {
            Some(start) if now.saturating_duration_since(start) <= OUTPUT_WINDOW => {}
            _ => {
                self.window_start = Some(now);
                self.window_bytes = 0;
            }
        }
        self.window_bytes = self.window_bytes.saturating_add(bytes);
        if self.status == AgentStatus::Working && self.working_by_output {
            self.last_output = Some(now);
            return;
        }
        if self.window_bytes >= OUTPUT_BURST_BYTES {
            self.status = AgentStatus::Working;
            self.working_by_output = true;
            self.last_output = Some(now);
        }
    }

    pub fn on_user_input(&mut self, now: Instant) {
        self.last_input = Some(now);
    }

    pub fn on_resize(&mut self, now: Instant) {
        self.quiet_until = Some(now + RESIZE_QUIET);
        self.window_start = None;
        self.window_bytes = 0;
    }

    pub fn drop_transient(&mut self, now: Instant) {
        if self.silence_elapsed(now) {
            self.set_status(AgentStatus::Done);
        }
        if matches!(self.status, AgentStatus::Working | AgentStatus::Blocked) {
            self.set_status(AgentStatus::Idle);
        }
    }

    fn silence_elapsed(&self, now: Instant) -> bool {
        self.status == AgentStatus::Working
            && self.working_by_output
            && self.last_output.is_some_and(|last| now.saturating_duration_since(last) >= SILENCE_TO_DONE)
    }

    pub fn status_at(&self, now: Instant) -> Option<AgentStatus> {
        self.profile.as_ref()?;
        if self.silence_elapsed(now) {
            return Some(AgentStatus::Done);
        }
        Some(self.status)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scan(bytes: &[u8]) -> Vec<AgentSignal> {
        let mut scanner = AttentionScanner::default();
        bytes.iter().filter_map(|byte| scanner.feed_byte(*byte)).collect()
    }

    fn profile() -> HeuristicProfile {
        HeuristicProfile {
            title_working: "WX".to_string(),
            title_idle: "I".to_string(),
            title_blocked: "B".to_string(),
            output: true,
        }
    }

    fn tracker(profile: Option<HeuristicProfile>) -> HeuristicTracker {
        let mut tracker = HeuristicTracker::default();
        tracker.set_profile(profile);
        tracker
    }

    fn ms(origin: Instant, millis: u64) -> Instant {
        origin + Duration::from_millis(millis)
    }

    #[test]
    fn osc_9_4_states_map_to_progress_signals() {
        assert_eq!(scan(b"\x1b]9;4;1;40\x07"), vec![AgentSignal::ProgressWorking]);
        assert_eq!(scan(b"\x1b]9;4;3\x1b\\"), vec![AgentSignal::ProgressWorking]);
        assert_eq!(scan(b"\x1b]9;4;0\x07"), vec![AgentSignal::ProgressClear]);
        assert_eq!(scan(b"\x1b]9;4;2;10\x07"), vec![AgentSignal::ProgressError]);
        assert!(scan(b"\x1b]9;4;4;10\x07").is_empty());
        assert!(scan(b"\x1b]9;4;x\x07").is_empty());
        assert!(scan(b"\x1b]9;4\x07").is_empty());
    }

    #[test]
    fn osc_9_and_777_notifications_are_classified_by_text() {
        assert_eq!(scan(b"\x1b]9;Agent turn complete\x07"), vec![AgentSignal::NotifyDone]);
        assert_eq!(scan(b"\x1b]9;Approval requested: rm\x07"), vec![AgentSignal::NotifyBlocked]);
        assert_eq!(scan(b"\x1b]777;notify;Codex;Needs PERMISSION\x07"), vec![AgentSignal::NotifyBlocked]);
        assert_eq!(scan(b"\x1b]777;notify;Codex;all done\x1b\\"), vec![AgentSignal::NotifyDone]);
        assert!(scan(b"\x1b]777;precmd\x07").is_empty());
        assert!(scan(b"\x1b]9;9;/home/user\x07").is_empty());
        assert!(scan(b"\x1b]9;\x07").is_empty());
    }

    #[test]
    fn other_osc_codes_and_garbage_produce_nothing() {
        assert!(scan(b"\x1b]0;title\x07\x1b]7501;state=working\x07").is_empty());
        assert!(scan(b"\x1b]9;\xff\xfe\x07").is_empty());
        assert!(scan(b"\x1b]9;4;1\x18\x1b]9;4;1").is_empty());
        let mut long = b"\x1b]9;".to_vec();
        long.extend(std::iter::repeat_n(b'a', 5000));
        long.push(0x07);
        assert!(scan(&long).is_empty());
        assert_eq!(scan(b"\x1b]777;notify;a;b\x07\x1b]9;4;1\x07").len(), 2);
    }

    #[test]
    fn a_split_sequence_is_still_recognised() {
        let mut scanner = AttentionScanner::default();
        let mut out = Vec::new();
        for chunk in [&b"\x1b]9;4"[..], b";1;5", b"\x07"] {
            out.extend(chunk.iter().filter_map(|byte| scanner.feed_byte(*byte)));
        }
        assert_eq!(out, vec![AgentSignal::ProgressWorking]);
    }

    #[test]
    fn nothing_acts_without_a_profile() {
        let origin = Instant::now();
        let mut tracker = tracker(None);
        tracker.on_title("W");
        tracker.on_signal(AgentSignal::ProgressWorking);
        tracker.on_output(10_000, origin);
        assert_eq!(tracker.status_at(ms(origin, 10)), None);
    }

    #[test]
    fn titles_drive_working_idle_and_blocked() {
        let origin = Instant::now();
        let mut tracker = tracker(Some(profile()));
        assert_eq!(tracker.status_at(origin), Some(AgentStatus::Idle));
        tracker.on_title("W building");
        assert_eq!(tracker.status_at(origin), Some(AgentStatus::Working));
        tracker.on_title("I ready");
        assert_eq!(tracker.status_at(origin), Some(AgentStatus::Done));
        tracker.on_title("Z unknown");
        assert_eq!(tracker.status_at(origin), Some(AgentStatus::Done));
        tracker.on_title("B approve?");
        assert_eq!(tracker.status_at(origin), Some(AgentStatus::Blocked));
        tracker.on_title("I ready");
        assert_eq!(tracker.status_at(origin), Some(AgentStatus::Idle));
        tracker.on_title("");
        assert_eq!(tracker.status_at(origin), Some(AgentStatus::Idle));
    }

    #[test]
    fn an_empty_title_table_never_matches() {
        let origin = Instant::now();
        let mut tracker = tracker(Some(HeuristicProfile { output: true, ..HeuristicProfile::default() }));
        tracker.on_title("W");
        assert_eq!(tracker.status_at(origin), Some(AgentStatus::Idle));
    }

    #[test]
    fn progress_signals_map_to_states() {
        let origin = Instant::now();
        let mut tracker = tracker(Some(profile()));
        tracker.on_signal(AgentSignal::ProgressWorking);
        assert_eq!(tracker.status_at(origin), Some(AgentStatus::Working));
        tracker.on_signal(AgentSignal::ProgressClear);
        assert_eq!(tracker.status_at(origin), Some(AgentStatus::Done));
        tracker.on_signal(AgentSignal::ProgressClear);
        assert_eq!(tracker.status_at(origin), Some(AgentStatus::Idle));
        tracker.on_signal(AgentSignal::ProgressError);
        assert_eq!(tracker.status_at(origin), Some(AgentStatus::Error));
    }

    #[test]
    fn notifications_map_to_done_or_blocked() {
        let origin = Instant::now();
        let mut tracker = tracker(Some(profile()));
        tracker.on_signal(AgentSignal::NotifyDone);
        assert_eq!(tracker.status_at(origin), Some(AgentStatus::Done));
        tracker.on_signal(AgentSignal::NotifyBlocked);
        assert_eq!(tracker.status_at(origin), Some(AgentStatus::Blocked));
    }

    #[test]
    fn an_output_burst_becomes_working_and_silence_becomes_done() {
        let origin = Instant::now();
        let mut tracker = tracker(Some(profile()));
        tracker.on_output(100, ms(origin, 0));
        assert_eq!(tracker.status_at(ms(origin, 10)), Some(AgentStatus::Idle));
        tracker.on_output(200, ms(origin, 400));
        assert_eq!(tracker.status_at(ms(origin, 410)), Some(AgentStatus::Working));
        tracker.on_output(50, ms(origin, 1500));
        assert_eq!(tracker.status_at(ms(origin, 4400)), Some(AgentStatus::Working));
        assert_eq!(tracker.status_at(ms(origin, 4500)), Some(AgentStatus::Done));
        assert_eq!(tracker.status_at(ms(origin, 9000)), Some(AgentStatus::Done));
    }

    #[test]
    fn output_after_a_silent_done_needs_a_fresh_burst() {
        let origin = Instant::now();
        let mut tracker = tracker(Some(profile()));
        tracker.on_output(400, ms(origin, 0));
        tracker.on_output(10, ms(origin, 5000));
        assert_eq!(tracker.status_at(ms(origin, 5010)), Some(AgentStatus::Done));
    }

    #[test]
    fn small_slow_output_never_counts() {
        let origin = Instant::now();
        let mut tracker = tracker(Some(profile()));
        for step in 0..20 {
            tracker.on_output(200, ms(origin, step * 1500));
        }
        assert_eq!(tracker.status_at(ms(origin, 30_000)), Some(AgentStatus::Idle));
    }

    #[test]
    fn typing_echo_does_not_count_as_work() {
        let origin = Instant::now();
        let mut tracker = tracker(Some(profile()));
        tracker.on_user_input(ms(origin, 0));
        tracker.on_output(1000, ms(origin, 200));
        assert_eq!(tracker.status_at(ms(origin, 210)), Some(AgentStatus::Idle));
        tracker.on_output(1000, ms(origin, 400));
        assert_eq!(tracker.status_at(ms(origin, 410)), Some(AgentStatus::Working));
    }

    #[test]
    fn a_resize_silences_output_for_half_a_second() {
        let origin = Instant::now();
        let mut tracker = tracker(Some(profile()));
        tracker.on_resize(ms(origin, 0));
        tracker.on_output(5000, ms(origin, 300));
        assert_eq!(tracker.status_at(ms(origin, 310)), Some(AgentStatus::Idle));
        tracker.on_output(5000, ms(origin, 600));
        assert_eq!(tracker.status_at(ms(origin, 610)), Some(AgentStatus::Working));
    }

    #[test]
    fn disabling_output_heuristics_keeps_titles_and_signals() {
        let origin = Instant::now();
        let mut tracker = tracker(Some(HeuristicProfile { output: false, ..profile() }));
        tracker.on_output(10_000, origin);
        assert_eq!(tracker.status_at(ms(origin, 10)), Some(AgentStatus::Idle));
        tracker.on_title("W");
        assert_eq!(tracker.status_at(ms(origin, 20)), Some(AgentStatus::Working));
    }

    #[test]
    fn title_or_progress_support_turns_output_guessing_off() {
        let origin = Instant::now();
        let mut tracker = tracker(Some(profile()));
        tracker.on_title("I");
        tracker.on_output(10_000, origin);
        assert_eq!(tracker.status_at(ms(origin, 10)), Some(AgentStatus::Idle));
    }

    #[test]
    fn a_notification_does_not_turn_output_guessing_off() {
        let origin = Instant::now();
        let mut tracker = tracker(Some(profile()));
        tracker.on_signal(AgentSignal::NotifyDone);
        tracker.on_output(10_000, origin);
        assert_eq!(tracker.status_at(ms(origin, 10)), Some(AgentStatus::Working));
    }

    #[test]
    fn a_title_working_state_is_not_demoted_by_silence() {
        let origin = Instant::now();
        let mut tracker = tracker(Some(profile()));
        tracker.on_title("W");
        assert_eq!(tracker.status_at(ms(origin, 60_000)), Some(AgentStatus::Working));
    }

    #[test]
    fn dropping_transient_state_keeps_done_and_error() {
        let origin = Instant::now();
        let mut tracker = tracker(Some(profile()));
        tracker.on_signal(AgentSignal::NotifyBlocked);
        tracker.drop_transient(origin);
        assert_eq!(tracker.status_at(origin), Some(AgentStatus::Idle));
        tracker.on_signal(AgentSignal::NotifyDone);
        tracker.drop_transient(origin);
        assert_eq!(tracker.status_at(origin), Some(AgentStatus::Done));
    }

    #[test]
    fn changing_the_profile_resets_the_state_but_an_equal_one_does_not() {
        let origin = Instant::now();
        let mut tracker = tracker(Some(profile()));
        tracker.on_signal(AgentSignal::NotifyDone);
        tracker.set_profile(Some(profile()));
        assert_eq!(tracker.status_at(origin), Some(AgentStatus::Done));
        tracker.set_profile(Some(HeuristicProfile { output: false, ..profile() }));
        assert_eq!(tracker.status_at(origin), Some(AgentStatus::Idle));
        tracker.set_profile(None);
        assert_eq!(tracker.status_at(origin), None);
    }
}
