use super::tokens::{Quote, Word};

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Edit {
    pub(crate) delete: usize,
    pub(crate) text: String,
}

fn is_plain(c: char) -> bool {
    c.is_alphanumeric() || matches!(c, '_' | '-' | '.' | '/' | ':' | '@' | '%' | '+' | ',' | '=')
}

fn is_plain_in_double(c: char) -> bool {
    !matches!(c, '"' | '$' | '`' | '\\' | '!')
}

pub(crate) fn single_quote(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    out.push('\'');
    for c in text.chars() {
        if c == '\'' {
            out.push_str("'\\''");
        } else {
            out.push(c);
        }
    }
    out.push('\'');
    out
}

fn escape_token(text: &str) -> String {
    if text.chars().all(is_plain) {
        return text.to_string();
    }
    if let Some(rest) = text.strip_prefix("~/") {
        return format!("~/{}", escape_token(rest));
    }
    single_quote(text)
}

fn escape_suffix(suffix: &str, quote: Quote, close: bool, raw_is_empty: bool) -> String {
    if suffix.is_empty() {
        return if close && quote != Quote::None { closer(quote).to_string() } else { String::new() };
    }
    match quote {
        Quote::None => {
            if raw_is_empty {
                escape_token(suffix)
            } else if suffix.chars().all(is_plain) {
                suffix.to_string()
            } else {
                single_quote(suffix)
            }
        }
        Quote::Single => {
            let mut out = suffix.replace('\'', "'\\''");
            if close {
                out.push('\'');
            }
            out
        }
        Quote::Double => {
            if suffix.chars().all(is_plain_in_double) {
                let mut out = suffix.to_string();
                if close {
                    out.push('"');
                }
                out
            } else {
                format!("\"{}", single_quote(suffix))
            }
        }
    }
}

fn closer(quote: Quote) -> char {
    if quote == Quote::Single { '\'' } else { '"' }
}

pub(crate) fn plan_edit(current: &Word, quote: Quote, value: &str) -> Option<Edit> {
    if value.is_empty() || value.chars().any(char::is_control) {
        return None;
    }
    let close = !value.ends_with('/');
    if let Some(suffix) = value.strip_prefix(current.value.as_str()) {
        return Some(Edit {
            delete: 0,
            text: escape_suffix(suffix, quote, close, current.raw.is_empty()),
        });
    }
    Some(Edit { delete: current.raw.chars().count(), text: escape_token(value) })
}

pub(crate) fn bytes_to_send(edit: &Edit) -> Vec<u8> {
    let mut bytes = vec![0x7f; edit.delete];
    bytes.extend_from_slice(edit.text.as_bytes());
    bytes
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::completion::tokens::tokenize;

    fn edit_for(line: &str, value: &str) -> Option<Edit> {
        let tokens = tokenize(line);
        plan_edit(&tokens.current, tokens.quote, value)
    }

    fn text(line: &str, value: &str) -> String {
        let edit = edit_for(line, value).expect("an edit");
        assert_eq!(edit.delete, 0);
        edit.text
    }

    #[test]
    fn a_plain_prefix_match_sends_only_the_missing_suffix() {
        assert_eq!(text("git checkout fe", "feature/login"), "ature/login");
        assert_eq!(text("git checkout ", "main"), "main");
        assert_eq!(text("cd ~/pro", "~/projects/"), "jects/");
        assert_eq!(text("cd src/", "src/main.rs"), "main.rs");
    }

    #[test]
    fn an_exact_match_has_nothing_left_to_send() {
        assert_eq!(text("git checkout main", "main"), "");
    }

    #[test]
    fn special_characters_in_the_suffix_are_wrapped_in_single_quotes() {
        assert_eq!(text("git checkout fe", "fe;rm -rf x"), "';rm -rf x'");
        assert_eq!(text("git checkout fe", "fe$(touch x)"), "'$(touch x)'");
        assert_eq!(text("git checkout fe", "fe`id`"), "'`id`'");
        assert_eq!(text("cd my", "my dir/"), "' dir/'");
        assert_eq!(text("cd my", "my'dir"), "''\\''dir'");
        assert_eq!(text("echo f", "f&&b|c>d<e*?[x]#y~z!w"), "'&&b|c>d<e*?[x]#y~z!w'");
    }

    #[test]
    fn an_empty_current_word_quotes_the_whole_value_unless_it_is_a_tilde_path() {
        assert_eq!(text("cd ", "a b/"), "'a b/'");
        assert_eq!(text("cd ", "~/my docs/"), "~/'my docs/'");
        assert_eq!(text("cd ", "~/docs/"), "~/docs/");
        assert_eq!(text("cat ", "$HOME"), "'$HOME'");
    }

    #[test]
    fn inside_single_quotes_the_text_stays_inside_and_the_quote_is_closed() {
        assert_eq!(text("cd 'my", "my dir"), " dir'");
        assert_eq!(text("cd 'my", "my dir/"), " dir/");
        assert_eq!(text("cd 'my", "my'x"), "'\\''x'");
    }

    #[test]
    fn inside_double_quotes_unsafe_text_leaves_the_quote_and_uses_single_quotes() {
        assert_eq!(text("cd \"my", "my dir"), " dir\"");
        assert_eq!(text("cd \"my", "my $x"), "\"' $x'");
        assert_eq!(text("cd \"my", "my\"x"), "\"'\"x'");
        assert_eq!(text("cd \"my", "my!x"), "\"'!x'");
    }

    #[test]
    fn a_match_that_is_not_a_prefix_replaces_the_typed_token() {
        let edit = edit_for("git checkout fe", "origin/feature").unwrap();
        assert_eq!(edit.delete, 2);
        assert_eq!(edit.text, "origin/feature");
        let edit = edit_for("cd my\\ d", "other dir").unwrap();
        assert_eq!(edit.delete, 5);
        assert_eq!(edit.text, "'other dir'");
        assert_eq!(bytes_to_send(&edit), [vec![0x7f; 5], b"'other dir'".to_vec()].concat());
    }

    #[test]
    fn a_case_difference_is_a_replacement_not_a_suffix() {
        let edit = edit_for("git checkout FE", "feature").unwrap();
        assert_eq!(edit.delete, 2);
        assert_eq!(edit.text, "feature");
    }

    #[test]
    fn values_with_control_characters_are_refused() {
        assert_eq!(edit_for("cd ", "a\nb"), None);
        assert_eq!(edit_for("cd ", "a\rb"), None);
        assert_eq!(edit_for("cd a", "a\u{1b}[31m"), None);
        assert_eq!(edit_for("cd a", "a\tb"), None);
        assert_eq!(edit_for("cd ", ""), None);
        assert_eq!(edit_for("cd a", "a\u{7f}"), None);
    }

    #[test]
    fn the_sent_bytes_never_contain_a_line_ending_or_control_byte_besides_the_deletes() {
        for value in ["a\nb", "x;y", "$(z)", "it's", "q\"r", "back\\slash", "日本 語"] {
            if let Some(edit) = edit_for("cmd a", value) {
                assert!(edit.text.chars().all(|c| !c.is_control()), "{value:?}");
            }
        }
    }

    #[test]
    fn single_quote_round_trips_through_posix_rules() {
        assert_eq!(single_quote("a b"), "'a b'");
        assert_eq!(single_quote("it's"), "'it'\\''s'");
        assert_eq!(single_quote(""), "''");
    }

    #[test]
    fn unicode_names_are_plain_and_wide_text_deletes_by_chars() {
        assert_eq!(text("cd pro", "proyecto-ñandú/"), "yecto-ñandú/");
        let edit = edit_for("cd 日", "本日").unwrap();
        assert_eq!(edit.delete, 1);
    }
}
