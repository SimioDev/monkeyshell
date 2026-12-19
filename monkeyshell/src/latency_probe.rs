use std::time::{Duration, Instant};

use serde_json::{Value, json};

pub(crate) struct LatencyProbe {
    base: Instant,
    key_at: Option<Instant>,
    echo_at: Option<Instant>,
    present_at: Option<Instant>,
    frames: u64,
    last_render: Duration,
}

impl LatencyProbe {
    pub(crate) fn new(base: Instant) -> Self {
        Self { base, key_at: None, echo_at: None, present_at: None, frames: 0, last_render: Duration::ZERO }
    }

    pub(crate) fn key_sent(&mut self, now: Instant) {
        self.key_at = Some(now);
        self.echo_at = None;
        self.present_at = None;
    }

    pub(crate) fn output_applied(&mut self, now: Instant) {
        if self.key_at.is_some() && self.echo_at.is_none() {
            self.echo_at = Some(now);
        }
    }

    pub(crate) fn frame_presented(&mut self, now: Instant, render: Duration) {
        self.frames += 1;
        self.last_render = render;
        if self.echo_at.is_some() && self.present_at.is_none() {
            self.present_at = Some(now);
        }
    }

    fn ns(&self, at: Option<Instant>) -> Value {
        match at {
            Some(at) => json!(at.saturating_duration_since(self.base).as_nanos() as u64),
            None => Value::Null,
        }
    }

    pub(crate) fn snapshot(&self, now: Instant) -> Value {
        json!({
            "frames": self.frames,
            "render_us": self.last_render.as_micros() as u64,
            "now_ns": now.saturating_duration_since(self.base).as_nanos() as u64,
            "key_ns": self.ns(self.key_at),
            "echo_ns": self.ns(self.echo_at),
            "present_ns": self.ns(self.present_at),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(base: Instant, ms: u64) -> Instant {
        base + Duration::from_millis(ms)
    }

    #[test]
    fn a_key_then_output_then_a_frame_fills_the_three_timestamps_in_order() {
        let base = Instant::now();
        let mut probe = LatencyProbe::new(base);
        probe.key_sent(at(base, 10));
        probe.output_applied(at(base, 14));
        probe.frame_presented(at(base, 20), Duration::from_micros(900));
        let snap = probe.snapshot(at(base, 30));
        assert_eq!(snap["key_ns"], 10_000_000u64);
        assert_eq!(snap["echo_ns"], 14_000_000u64);
        assert_eq!(snap["present_ns"], 20_000_000u64);
        assert_eq!(snap["frames"], 1u64);
        assert_eq!(snap["render_us"], 900u64);
        assert_eq!(snap["now_ns"], 30_000_000u64);
    }

    #[test]
    fn output_before_any_key_does_not_start_a_measurement() {
        let base = Instant::now();
        let mut probe = LatencyProbe::new(base);
        probe.output_applied(at(base, 1));
        probe.frame_presented(at(base, 2), Duration::ZERO);
        let snap = probe.snapshot(at(base, 3));
        assert!(snap["echo_ns"].is_null());
        assert!(snap["present_ns"].is_null());
    }

    #[test]
    fn a_frame_without_new_output_does_not_count_as_the_echo_frame() {
        let base = Instant::now();
        let mut probe = LatencyProbe::new(base);
        probe.key_sent(at(base, 1));
        probe.frame_presented(at(base, 2), Duration::ZERO);
        assert!(probe.snapshot(at(base, 3))["present_ns"].is_null());
    }

    #[test]
    fn only_the_first_output_and_first_frame_after_a_key_are_kept() {
        let base = Instant::now();
        let mut probe = LatencyProbe::new(base);
        probe.key_sent(at(base, 1));
        probe.output_applied(at(base, 3));
        probe.output_applied(at(base, 4));
        probe.frame_presented(at(base, 5), Duration::ZERO);
        probe.frame_presented(at(base, 6), Duration::ZERO);
        let snap = probe.snapshot(at(base, 7));
        assert_eq!(snap["echo_ns"], 3_000_000u64);
        assert_eq!(snap["present_ns"], 5_000_000u64);
        assert_eq!(snap["frames"], 2u64);
    }

    #[test]
    fn a_new_key_clears_the_previous_measurement() {
        let base = Instant::now();
        let mut probe = LatencyProbe::new(base);
        probe.key_sent(at(base, 1));
        probe.output_applied(at(base, 2));
        probe.frame_presented(at(base, 3), Duration::ZERO);
        probe.key_sent(at(base, 10));
        let snap = probe.snapshot(at(base, 11));
        assert_eq!(snap["key_ns"], 10_000_000u64);
        assert!(snap["echo_ns"].is_null());
        assert!(snap["present_ns"].is_null());
    }
}
