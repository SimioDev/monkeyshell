use crate::i18n::{Lang, language, tr_args_in};

pub fn format_since_in(lang: Lang, seconds: u64) -> String {
    let (key, n) = match seconds {
        0..=4 => return tr_args_in(lang, "time.ago.now", &[]),
        5..=59 => ("time.ago.seconds", seconds),
        60..=3599 => ("time.ago.minutes", seconds / 60),
        3600..=86_399 => ("time.ago.hours", seconds / 3600),
        _ => ("time.ago.days", seconds / 86_400),
    };
    tr_args_in(lang, key, &[("n", &n.to_string())])
}

pub fn format_since(seconds: u64) -> String {
    format_since_in(language(), seconds)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn english_uses_short_units() {
        assert_eq!(format_since_in(Lang::En, 0), "just now");
        assert_eq!(format_since_in(Lang::En, 4), "just now");
        assert_eq!(format_since_in(Lang::En, 5), "5s ago");
        assert_eq!(format_since_in(Lang::En, 59), "59s ago");
        assert_eq!(format_since_in(Lang::En, 60), "1 min ago");
        assert_eq!(format_since_in(Lang::En, 3599), "59 min ago");
        assert_eq!(format_since_in(Lang::En, 3600), "1 h ago");
        assert_eq!(format_since_in(Lang::En, 86_399), "23 h ago");
        assert_eq!(format_since_in(Lang::En, 86_400), "1 d ago");
        assert_eq!(format_since_in(Lang::En, u64::MAX), format!("{} d ago", u64::MAX / 86_400));
    }

    #[test]
    fn spanish_uses_hace() {
        assert_eq!(format_since_in(Lang::Es, 1), "ahora");
        assert_eq!(format_since_in(Lang::Es, 30), "hace 30 s");
        assert_eq!(format_since_in(Lang::Es, 125), "hace 2 min");
        assert_eq!(format_since_in(Lang::Es, 7200), "hace 2 h");
        assert_eq!(format_since_in(Lang::Es, 200_000), "hace 2 d");
    }
}
