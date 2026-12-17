use monkeyshell_config::TerminalSettings;
use monkeyshell_vt::{Scroll, Vt};

pub fn scroll_for_keystroke(vt: &mut Vt, settings: &TerminalSettings) -> bool {
    if settings.scroll_on_keystroke && vt.is_scrolled_back() {
        vt.scroll(Scroll::Bottom);
        return true;
    }
    false
}

pub fn scroll_for_output(vt: &mut Vt, settings: &TerminalSettings) -> bool {
    if settings.scroll_on_output && vt.is_scrolled_back() {
        vt.scroll(Scroll::Bottom);
        return true;
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use monkeyshell_vt::Rgb;

    fn scrolled_back_vt() -> Vt {
        let mut vt = Vt::new(3, 20, Rgb { r: 255, g: 255, b: 255 }, Rgb { r: 0, g: 0, b: 0 });
        for i in 0..50 {
            vt.feed(format!("line{i}\r\n").as_bytes());
        }
        vt.scroll(Scroll::Top);
        assert!(vt.is_scrolled_back());
        vt
    }

    #[test]
    fn keystroke_returns_to_the_bottom_only_when_enabled() {
        let mut settings = TerminalSettings::default();
        let mut vt = scrolled_back_vt();
        settings.scroll_on_keystroke = false;
        assert!(!scroll_for_keystroke(&mut vt, &settings));
        assert!(vt.is_scrolled_back());
        settings.scroll_on_keystroke = true;
        assert!(scroll_for_keystroke(&mut vt, &settings));
        assert!(!vt.is_scrolled_back());
        assert!(!scroll_for_keystroke(&mut vt, &settings));
    }

    #[test]
    fn the_defaults_scroll_on_keystroke_but_not_on_output() {
        let settings = TerminalSettings::default();
        let mut vt = scrolled_back_vt();
        assert!(!scroll_for_output(&mut vt, &settings));
        assert!(vt.is_scrolled_back());
        assert!(scroll_for_keystroke(&mut vt, &settings));
    }

    #[test]
    fn output_returns_to_the_bottom_when_enabled_and_new_lines_arrive() {
        let settings = TerminalSettings { scroll_on_output: true, ..TerminalSettings::default() };
        let mut vt = scrolled_back_vt();
        vt.feed(b"fresh output\r\n");
        assert!(vt.is_scrolled_back());
        assert!(scroll_for_output(&mut vt, &settings));
        assert!(!vt.is_scrolled_back());
    }

    #[test]
    fn a_pane_that_is_already_at_the_bottom_is_left_alone() {
        let settings = TerminalSettings { scroll_on_output: true, ..TerminalSettings::default() };
        let mut vt = Vt::new(3, 20, Rgb { r: 255, g: 255, b: 255 }, Rgb { r: 0, g: 0, b: 0 });
        assert!(!scroll_for_output(&mut vt, &settings));
        assert!(!scroll_for_keystroke(&mut vt, &settings));
    }
}
