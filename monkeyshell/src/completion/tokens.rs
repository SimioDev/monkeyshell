#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(crate) struct Word {
    pub(crate) value: String,
    pub(crate) raw: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum Quote {
    #[default]
    None,
    Single,
    Double,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(crate) struct Tokens {
    pub(crate) words: Vec<Word>,
    pub(crate) current: Word,
    pub(crate) quote: Quote,
    pub(crate) dangling_escape: bool,
    pub(crate) redirect: bool,
    pub(crate) substitution: bool,
}

const WRAPPERS: [&str; 8] = ["sudo", "doas", "env", "time", "command", "exec", "nice", "nohup"];
const WRAPPER_VALUE_OPTIONS: [&str; 9] = ["-u", "-g", "-C", "-D", "-h", "-p", "-R", "-T", "-U"];

fn is_assignment(word: &str) -> bool {
    let Some((name, _)) = word.split_once('=') else { return false };
    let mut chars = name.chars();
    chars.next().is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

impl Tokens {
    pub(crate) fn command_words(&self) -> &[Word] {
        let mut start = 0;
        loop {
            while self.words.get(start).is_some_and(|word| is_assignment(&word.value)) {
                start += 1;
            }
            let Some(word) = self.words.get(start) else { break };
            if !WRAPPERS.contains(&word.value.as_str()) {
                break;
            }
            start += 1;
            while let Some(option) = self.words.get(start) {
                if !option.value.starts_with('-') {
                    if word.value == "env" && is_assignment(&option.value) {
                        start += 1;
                        continue;
                    }
                    break;
                }
                start += if WRAPPER_VALUE_OPTIONS.contains(&option.value.as_str()) && word.value != "env" { 2 } else { 1 };
            }
        }
        self.words.get(start..).unwrap_or(&[])
    }

    #[cfg(test)]
    pub(crate) fn at_command_position(&self) -> bool {
        self.command_words().is_empty() && !self.redirect
    }
}

const REDIRECT_CHARS: [char; 2] = ['>', '<'];

pub(crate) fn tokenize(line: &str) -> Tokens {
    let mut tokens = Tokens::default();
    let mut current = Word::default();
    let mut in_word = false;
    let mut quote = Quote::None;
    let mut skip_next_word = false;
    let mut backtick_open = false;
    let mut substitution_depth = 0usize;
    let mut chars = line.chars().peekable();

    fn finish(
        tokens: &mut Tokens,
        current: &mut Word,
        in_word: &mut bool,
        skip_next_word: &mut bool,
    ) {
        if *in_word {
            let word = std::mem::take(current);
            if *skip_next_word {
                *skip_next_word = false;
            } else {
                tokens.words.push(word);
            }
            *in_word = false;
        }
    }

    while let Some(c) = chars.next() {
        match quote {
            Quote::Single => {
                current.raw.push(c);
                if c == '\'' {
                    quote = Quote::None;
                } else {
                    current.value.push(c);
                }
            }
            Quote::Double => {
                current.raw.push(c);
                match c {
                    '"' => quote = Quote::None,
                    '`' => {
                        backtick_open = !backtick_open;
                        current.value.push(c);
                    }
                    '$' if chars.peek() == Some(&'(') => {
                        chars.next();
                        substitution_depth += 1;
                        current.raw.push('(');
                        current.value.push_str("$(");
                    }
                    ')' if substitution_depth > 0 => {
                        substitution_depth -= 1;
                        current.value.push(c);
                    }
                    '\\' => match chars.peek().copied() {
                        Some(next) if matches!(next, '$' | '`' | '"' | '\\' | '\n') => {
                            chars.next();
                            current.raw.push(next);
                            if next != '\n' {
                                current.value.push(next);
                            }
                        }
                        Some(_) => current.value.push('\\'),
                        None => tokens.dangling_escape = true,
                    },
                    other => current.value.push(other),
                }
            }
            Quote::None => match c {
                ' ' | '\t' | '\n' => finish(&mut tokens, &mut current, &mut in_word, &mut skip_next_word),
                '\\' => {
                    in_word = true;
                    current.raw.push('\\');
                    match chars.next() {
                        Some(next) => {
                            current.raw.push(next);
                            if next != '\n' {
                                current.value.push(next);
                            }
                        }
                        None => tokens.dangling_escape = true,
                    }
                }
                '\'' => {
                    in_word = true;
                    quote = Quote::Single;
                    current.raw.push(c);
                }
                '"' => {
                    in_word = true;
                    quote = Quote::Double;
                    current.raw.push(c);
                }
                '`' => {
                    in_word = true;
                    backtick_open = !backtick_open;
                    current.raw.push(c);
                    current.value.push(c);
                }
                '$' if chars.peek() == Some(&'(') => {
                    chars.next();
                    in_word = true;
                    substitution_depth += 1;
                    current.raw.push_str("$(");
                    current.value.push_str("$(");
                }
                ')' if substitution_depth > 0 => {
                    substitution_depth -= 1;
                    current.raw.push(c);
                    current.value.push(c);
                }
                ';' | '|' | '&' | '(' | ')' => {
                    finish(&mut tokens, &mut current, &mut in_word, &mut skip_next_word);
                    skip_next_word = false;
                    tokens.words.clear();
                }
                c if REDIRECT_CHARS.contains(&c) => {
                    let fd_prefix = in_word && !current.value.is_empty() && current.value.chars().all(|d| d.is_ascii_digit());
                    if fd_prefix {
                        current = Word::default();
                        in_word = false;
                    } else {
                        finish(&mut tokens, &mut current, &mut in_word, &mut skip_next_word);
                    }
                    while chars.peek().is_some_and(|next| REDIRECT_CHARS.contains(next) || *next == '&') {
                        chars.next();
                    }
                    skip_next_word = true;
                }
                other => {
                    in_word = true;
                    current.raw.push(other);
                    current.value.push(other);
                }
            },
        }
    }
    tokens.quote = quote;
    tokens.redirect = skip_next_word;
    tokens.substitution = backtick_open || substitution_depth > 0;
    tokens.current = if in_word { current } else { Word::default() };
    tokens
}

#[cfg(test)]
mod tests {
    use super::*;

    fn values(tokens: &Tokens) -> Vec<&str> {
        tokens.words.iter().map(|word| word.value.as_str()).collect()
    }

    #[test]
    fn words_and_the_partial_under_the_cursor() {
        let tokens = tokenize("git checkout fe");
        assert_eq!(values(&tokens), ["git", "checkout"]);
        assert_eq!(tokens.current.value, "fe");
        assert_eq!(tokens.current.raw, "fe");
        assert_eq!(tokens.quote, Quote::None);
    }

    #[test]
    fn a_trailing_space_means_an_empty_current_word() {
        let tokens = tokenize("git checkout ");
        assert_eq!(values(&tokens), ["git", "checkout"]);
        assert!(tokens.current.raw.is_empty());
        let tokens = tokenize("");
        assert!(tokens.words.is_empty() && tokens.current.raw.is_empty());
        assert!(tokens.at_command_position());
    }

    #[test]
    fn quotes_and_escapes_are_removed_from_the_value_and_kept_in_the_raw_text() {
        let tokens = tokenize("cd 'my do");
        assert_eq!(tokens.current.value, "my do");
        assert_eq!(tokens.current.raw, "'my do");
        assert_eq!(tokens.quote, Quote::Single);
        let tokens = tokenize("cd \"my do");
        assert_eq!(tokens.current.value, "my do");
        assert_eq!(tokens.quote, Quote::Double);
        let tokens = tokenize("cd my\\ do");
        assert_eq!(tokens.current.value, "my do");
        assert_eq!(tokens.current.raw, "my\\ do");
        assert_eq!(tokens.quote, Quote::None);
        let tokens = tokenize("echo \"a\\\"b\" 'c d' e\\;f");
        assert_eq!(values(&tokens), ["echo", "a\"b", "c d"]);
        assert_eq!(tokens.current.value, "e;f");
    }

    #[test]
    fn a_closed_quote_followed_by_text_is_one_word() {
        let tokens = tokenize("ls 'a b'c");
        assert_eq!(tokens.current.value, "a bc");
        assert_eq!(tokens.quote, Quote::None);
    }

    #[test]
    fn separators_start_a_new_command() {
        let tokens = tokenize("cd /tmp && git checkout ma");
        assert_eq!(values(&tokens), ["git", "checkout"]);
        let tokens = tokenize("ls | grep x; npm run ");
        assert_eq!(values(&tokens), ["npm", "run"]);
        let tokens = tokenize("echo hi || make ");
        assert_eq!(values(&tokens), ["make"]);
        let tokens = tokenize("git status &");
        assert!(tokens.words.is_empty());
        assert!(tokens.at_command_position());
    }

    #[test]
    fn quoted_separators_do_not_split() {
        let tokens = tokenize("git checkout 'a;b' c");
        assert_eq!(values(&tokens), ["git", "checkout", "a;b"]);
    }

    #[test]
    fn a_redirect_target_is_not_an_argument_and_flags_the_current_word() {
        let tokens = tokenize("git log > ou");
        assert!(tokens.redirect);
        assert_eq!(values(&tokens), ["git", "log"]);
        assert_eq!(tokens.current.value, "ou");
        let tokens = tokenize("git log > out.txt ma");
        assert!(!tokens.redirect);
        assert_eq!(values(&tokens), ["git", "log"]);
        let tokens = tokenize("cmd 2>err.log ");
        assert_eq!(values(&tokens), ["cmd"]);
        let tokens = tokenize("cat <in");
        assert!(tokens.redirect);
    }

    #[test]
    fn leading_assignments_and_wrappers_are_skipped_for_the_command() {
        let tokens = tokenize("FOO=1 BAR=2 git checkout ");
        let words: Vec<&str> = tokens.command_words().iter().map(|w| w.value.as_str()).collect();
        assert_eq!(words, ["git", "checkout"]);
        let tokens = tokenize("sudo -u root make ");
        let words: Vec<&str> = tokens.command_words().iter().map(|w| w.value.as_str()).collect();
        assert_eq!(words, ["make"]);
        let tokens = tokenize("env A=b time npm run ");
        let words: Vec<&str> = tokens.command_words().iter().map(|w| w.value.as_str()).collect();
        assert_eq!(words, ["npm", "run"]);
        let tokens = tokenize("sudo ");
        assert!(tokens.at_command_position());
    }

    #[test]
    fn command_substitutions_and_dangling_escapes_are_flagged() {
        assert!(tokenize("echo $(git checkout fe").substitution);
        assert!(tokenize("echo `git che").substitution);
        assert!(tokenize("ls foo\\").dangling_escape);
        assert!(!tokenize("ls foo").dangling_escape);
    }

    #[test]
    fn variables_stay_literal_and_hostile_input_never_panics() {
        assert_eq!(tokenize("cd $HOME/pro").current.value, "$HOME/pro");
        for line in ["'", "\"", "\\", "\"\\", "''\"\"\\ ", ">>>>", "2>&1 >", "((", "\u{0}\u{1f}", "日本語 'ß", "a\\\nb"] {
            let _ = tokenize(line);
        }
    }
}
