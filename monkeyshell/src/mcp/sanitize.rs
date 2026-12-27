const HIDDEN_FORMAT: &[char] = &[
    '\u{200b}', '\u{200c}', '\u{200d}', '\u{200e}', '\u{200f}', '\u{202a}', '\u{202b}', '\u{202c}', '\u{202d}',
    '\u{202e}', '\u{2060}', '\u{2066}', '\u{2067}', '\u{2068}', '\u{2069}', '\u{feff}',
];

pub fn sanitize(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\u{1b}' => skip_escape(&mut chars),
            '\u{9b}' => skip_csi(&mut chars),
            '\u{9d}' | '\u{90}' | '\u{9e}' | '\u{9f}' | '\u{98}' => skip_string(&mut chars),
            '\r' => {
                if chars.peek() != Some(&'\n') {
                    out.push('\n');
                }
            }
            '\n' | '\t' => out.push(c),
            c if c.is_control() => {}
            c if HIDDEN_FORMAT.contains(&c) => {}
            c => out.push(c),
        }
    }
    out
}

fn skip_escape(chars: &mut std::iter::Peekable<std::str::Chars>) {
    match chars.next() {
        Some('[') => skip_csi(chars),
        Some(']') | Some('P') | Some('_') | Some('^') | Some('X') => skip_string(chars),
        Some(c) if ('\u{20}'..='\u{2f}').contains(&c) => {
            while let Some(next) = chars.peek() {
                if ('\u{20}'..='\u{2f}').contains(next) {
                    chars.next();
                } else {
                    chars.next();
                    break;
                }
            }
        }
        _ => {}
    }
}

fn skip_csi(chars: &mut std::iter::Peekable<std::str::Chars>) {
    for c in chars.by_ref() {
        if ('\u{40}'..='\u{7e}').contains(&c) {
            break;
        }
    }
}

fn skip_string(chars: &mut std::iter::Peekable<std::str::Chars>) {
    while let Some(c) = chars.next() {
        match c {
            '\u{7}' | '\u{9c}' => break,
            '\u{1b}' => {
                if chars.peek() == Some(&'\\') {
                    chars.next();
                }
                break;
            }
            _ => {}
        }
    }
}

pub fn head_chars(text: &str, max: usize) -> (String, bool) {
    if text.chars().count() <= max {
        return (text.to_string(), false);
    }
    (text.chars().take(max).collect(), true)
}

pub fn tail_chars(text: &str, max: usize) -> (String, bool) {
    let total = text.chars().count();
    if total <= max {
        return (text.to_string(), false);
    }
    (text.chars().skip(total - max).collect(), true)
}

pub fn one_line(text: &str, max: usize) -> String {
    let cleaned: String = sanitize(text).chars().map(|c| if c == '\n' || c == '\t' { ' ' } else { c }).collect();
    head_chars(cleaned.trim(), max).0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_text_survives_untouched() {
        assert_eq!(sanitize("hello world\nline two\tindented"), "hello world\nline two\tindented");
        assert_eq!(sanitize("ñandú 日本語 😀"), "ñandú 日本語 😀");
    }

    #[test]
    fn color_and_cursor_sequences_are_removed() {
        assert_eq!(sanitize("\u{1b}[31mred\u{1b}[0m \u{1b}[2J\u{1b}[1;1Hdone"), "red done");
    }

    #[test]
    fn osc_sequences_with_bel_or_st_terminators_are_removed() {
        assert_eq!(sanitize("a\u{1b}]0;title\u{7}b"), "ab");
        assert_eq!(sanitize("a\u{1b}]8;;http://x\u{1b}\\link\u{1b}]8;;\u{1b}\\b"), "alinkb");
    }

    #[test]
    fn dcs_apc_and_pm_strings_are_removed() {
        assert_eq!(sanitize("a\u{1b}Ppayload\u{1b}\\b\u{1b}_apc\u{1b}\\c\u{1b}^pm\u{1b}\\d"), "abcd");
    }

    #[test]
    fn a_lone_or_truncated_escape_never_panics_or_swallows_following_text_wrongly() {
        assert_eq!(sanitize("x\u{1b}"), "x");
        assert_eq!(sanitize("x\u{1b}[31"), "x");
        assert_eq!(sanitize("x\u{1b}(By"), "xy");
    }

    #[test]
    fn c0_c1_controls_and_bidi_tricks_are_dropped() {
        assert_eq!(sanitize("a\u{0}b\u{7}c\u{8}d\u{7f}e\u{85}f"), "abcdef");
        assert_eq!(sanitize("ig\u{202e}nore\u{200b}\u{feff}"), "ignore");
    }

    #[test]
    fn carriage_returns_become_newlines_without_doubling_crlf() {
        assert_eq!(sanitize("a\r\nb\rc"), "a\nb\nc");
    }

    #[test]
    fn c1_csi_form_is_removed_too() {
        assert_eq!(sanitize("a\u{9b}31mb"), "ab");
    }

    #[test]
    fn tail_and_head_cut_on_char_boundaries() {
        assert_eq!(tail_chars("abcdef", 3), ("def".to_string(), true));
        assert_eq!(head_chars("abcdef", 3), ("abc".to_string(), true));
        assert_eq!(tail_chars("日本語です", 2), ("です".to_string(), true));
        assert_eq!(head_chars("abc", 3), ("abc".to_string(), false));
    }

    #[test]
    fn one_line_flattens_whitespace_and_caps_length() {
        assert_eq!(one_line("a\nb\t c\u{1b}[1m", 100), "a b  c");
        assert_eq!(one_line("abcdefgh", 4), "abcd");
    }
}
