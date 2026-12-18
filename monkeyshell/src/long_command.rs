use std::time::Duration;

const MAX_COMMAND_CHARS: usize = 80;

pub(crate) fn should_notify_long_command(
    enabled: bool,
    threshold_seconds: u32,
    duration: Option<Duration>,
    window_focused: bool,
    pane_is_focused_and_visible: bool,
) -> bool {
    if !enabled || (window_focused && pane_is_focused_and_visible) {
        return false;
    }
    duration.is_some_and(|d| d >= Duration::from_secs(u64::from(threshold_seconds)))
}

pub(crate) fn format_duration(duration: Duration) -> String {
    let total = duration.as_secs();
    let (hours, minutes, seconds) = (total / 3600, (total % 3600) / 60, total % 60);
    if hours > 0 {
        format!("{hours}h {minutes}m {seconds}s")
    } else if minutes > 0 {
        format!("{minutes}m {seconds}s")
    } else {
        format!("{seconds}s")
    }
}

pub(crate) fn sanitize_command_for_notification(command: &str) -> String {
    let first_line = command.lines().find(|line| !line.trim().is_empty()).unwrap_or("");
    let cleaned: String = first_line
        .chars()
        .filter(|c| !c.is_control())
        .map(|c| match c {
            '<' => '\u{2039}',
            '>' => '\u{203a}',
            '&' => '+',
            other => other,
        })
        .collect();
    let cleaned = cleaned.trim();
    if cleaned.chars().count() > MAX_COMMAND_CHARS {
        let mut cut: String = cleaned.chars().take(MAX_COMMAND_CHARS - 1).collect();
        cut.push('\u{2026}');
        cut
    } else {
        cleaned.to_string()
    }
}

pub(crate) struct LongCommandNotice {
    pub failed: bool,
    pub title: String,
    pub body: String,
}

pub(crate) fn build_notice(command: Option<&str>, exit_code: Option<i32>, duration: Duration) -> LongCommandNotice {
    let failed = matches!(exit_code, Some(code) if code != 0);
    let outcome = match exit_code {
        Some(code) if code != 0 => monkeyshell_ui::tr_args("command.failed", &[("code", &code.to_string())]),
        _ => monkeyshell_ui::tr("command.finished").to_string(),
    };
    let command = command.map(sanitize_command_for_notification).filter(|c| !c.is_empty());
    let took = monkeyshell_ui::tr_args("command.took", &[("duration", &format_duration(duration))]);
    let body = match command {
        Some(command) => format!("{command}\n{took}"),
        None => took,
    };
    LongCommandNotice { failed, title: outcome, body }
}

pub(crate) fn send_notice(notice: &LongCommandNotice) {
    let _ = std::process::Command::new("notify-send")
        .arg("-a")
        .arg("MonkeyShell")
        .arg("--")
        .arg(&notice.title)
        .arg(&notice.body)
        .spawn();
}

#[cfg(test)]
mod tests {
    use super::*;

    const SECS_15: Option<Duration> = Some(Duration::from_secs(15));

    #[test]
    fn fires_exactly_at_the_threshold() {
        assert!(should_notify_long_command(true, 15, SECS_15, false, false));
        assert!(!should_notify_long_command(true, 15, Some(Duration::from_millis(14_999)), false, false));
    }

    #[test]
    fn needs_a_duration() {
        assert!(!should_notify_long_command(true, 15, None, false, false));
    }

    #[test]
    fn disabled_never_fires() {
        assert!(!should_notify_long_command(false, 15, Some(Duration::from_secs(999)), false, false));
    }

    #[test]
    fn focused_window_and_pane_suppress_it() {
        assert!(!should_notify_long_command(true, 15, SECS_15, true, true));
    }

    #[test]
    fn unfocused_window_fires_even_if_the_pane_was_focused() {
        assert!(should_notify_long_command(true, 15, SECS_15, false, true));
    }

    #[test]
    fn a_hidden_pane_in_a_focused_window_fires() {
        assert!(should_notify_long_command(true, 15, SECS_15, true, false));
    }

    #[test]
    fn formats_durations() {
        assert_eq!(format_duration(Duration::from_secs(5)), "5s");
        assert_eq!(format_duration(Duration::from_secs(83)), "1m 23s");
        assert_eq!(format_duration(Duration::from_secs(3725)), "1h 2m 5s");
    }

    #[test]
    fn sanitizing_keeps_only_a_short_first_line_without_markup_or_controls() {
        assert_eq!(sanitize_command_for_notification("\n  make all  \nsecond"), "make all");
        assert_eq!(sanitize_command_for_notification("a\x1b[31m<b>x</b> & y\x07"), "a[31m\u{2039}b\u{203a}x\u{2039}/b\u{203a} + y");
        let long = "x".repeat(500);
        let cut = sanitize_command_for_notification(&long);
        assert_eq!(cut.chars().count(), 80);
        assert!(cut.ends_with('\u{2026}'));
        assert_eq!(sanitize_command_for_notification(""), "");
    }

    #[test]
    fn a_command_starting_with_dashes_stays_data() {
        let notice = build_notice(Some("--urgency=critical"), Some(0), Duration::from_secs(20));
        assert_eq!(notice.title, "Command finished");
        assert!(notice.body.starts_with("--urgency=critical"));
    }

    #[test]
    fn failure_and_success_are_distinguished() {
        assert_eq!(build_notice(Some("x"), Some(0), Duration::from_secs(20)).title, "Command finished");
        assert_eq!(build_notice(Some("x"), Some(2), Duration::from_secs(20)).title, "Command failed (exit 2)");
        assert_eq!(build_notice(Some("x"), None, Duration::from_secs(20)).title, "Command finished");
    }

    #[test]
    fn missing_command_still_reports_the_duration() {
        let notice = build_notice(None, Some(0), Duration::from_secs(61));
        assert_eq!(notice.body, "took 1m 1s");
    }
}
