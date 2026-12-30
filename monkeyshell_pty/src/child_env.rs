use std::collections::BTreeMap;
use std::ffi::OsString;

const SCRUB_ENV_PREFIXES: [&str; 4] = ["TERMINATOR_", "KITTY_", "WEZTERM_", "ALACRITTY_"];
const SCRUB_ENV_EXACT: [&str; 5] = [
    "VTE_VERSION",
    "TERM_PROGRAM",
    "WINDOWID",
    "COLORFGBG",
    "MONKEYSHELL_UI_CONTROL",
];

fn should_scrub_env_key(key: &OsString) -> bool {
    let key = key.to_string_lossy();
    SCRUB_ENV_PREFIXES.iter().any(|prefix| key.starts_with(prefix))
        || SCRUB_ENV_EXACT.contains(&key.as_ref())
}

pub(crate) fn env_keys_to_scrub_from(vars: impl IntoIterator<Item = (OsString, OsString)>) -> Vec<OsString> {
    vars.into_iter()
        .map(|(key, _)| key)
        .filter(should_scrub_env_key)
        .collect()
}

fn insert_env(map: &mut BTreeMap<OsString, OsString>, key: OsString, value: OsString, case_insensitive: bool) {
    if case_insensitive {
        let wanted = key.to_string_lossy().to_ascii_uppercase();
        map.retain(|existing, _| existing.to_string_lossy().to_ascii_uppercase() != wanted);
    }
    map.insert(key, value);
}

fn ensure_utf8_locale(env: &mut BTreeMap<OsString, OsString>) {
    let is_set = |name: &str| env.get(&OsString::from(name)).is_some_and(|value| !value.is_empty());
    if !["LC_ALL", "LC_CTYPE", "LANG"].into_iter().any(is_set) {
        env.insert(OsString::from("LANG"), OsString::from("en_US.UTF-8"));
    }
}

pub(crate) fn child_env_map(
    base: impl IntoIterator<Item = (OsString, OsString)>,
    extra: &[(OsString, OsString)],
    case_insensitive: bool,
) -> BTreeMap<OsString, OsString> {
    let base: Vec<(OsString, OsString)> = base.into_iter().collect();
    let scrub_keys = env_keys_to_scrub_from(base.iter().cloned());
    let mut env = BTreeMap::new();
    for (key, value) in base {
        if !scrub_keys.contains(&key) {
            insert_env(&mut env, key, value, case_insensitive);
        }
    }
    for (key, value) in extra {
        if !key.is_empty() && !key.to_string_lossy().contains('=') {
            insert_env(&mut env, key.clone(), value.clone(), case_insensitive);
        }
    }
    if cfg!(target_os = "macos") {
        ensure_utf8_locale(&mut env);
    }
    insert_env(&mut env, OsString::from("TERM"), OsString::from("xterm-256color"), case_insensitive);
    insert_env(&mut env, OsString::from("COLORTERM"), OsString::from("truecolor"), case_insensitive);
    insert_env(&mut env, OsString::from("MONKEYSHELL"), OsString::from("1"), case_insensitive);
    env
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pair(key: &str, value: &str) -> (OsString, OsString) {
        (OsString::from(key), OsString::from(value))
    }

    #[test]
    fn terminal_identity_variables_of_other_terminals_are_scrubbed() {
        let env = child_env_map(
            vec![pair("KITTY_WINDOW_ID", "1"), pair("VTE_VERSION", "7"), pair("PATH", "x"), pair("MONKEYSHELL_UI_CONTROL", "1")],
            &[],
            false,
        );
        assert!(!env.contains_key(&OsString::from("KITTY_WINDOW_ID")));
        assert!(!env.contains_key(&OsString::from("VTE_VERSION")));
        assert!(!env.contains_key(&OsString::from("MONKEYSHELL_UI_CONTROL")));
        assert_eq!(env[&OsString::from("PATH")], OsString::from("x"));
    }

    #[test]
    fn the_terminal_variables_always_win_over_inherited_and_extra_values() {
        let env = child_env_map(vec![pair("TERM", "dumb")], &[pair("COLORTERM", "no"), pair("MONKEYSHELL", "0")], false);
        assert_eq!(env[&OsString::from("TERM")], OsString::from("xterm-256color"));
        assert_eq!(env[&OsString::from("COLORTERM")], OsString::from("truecolor"));
        assert_eq!(env[&OsString::from("MONKEYSHELL")], OsString::from("1"));
    }

    #[test]
    fn a_missing_locale_becomes_utf8_and_an_existing_one_is_kept() {
        let mut env = BTreeMap::new();
        ensure_utf8_locale(&mut env);
        assert_eq!(env[&OsString::from("LANG")], OsString::from("en_US.UTF-8"));
        let mut chosen = BTreeMap::from([pair("LC_ALL", "es_ES.UTF-8")]);
        ensure_utf8_locale(&mut chosen);
        assert!(!chosen.contains_key(&OsString::from("LANG")));
    }

    #[test]
    fn extra_pairs_with_an_empty_key_or_an_equals_sign_are_dropped() {
        let env = child_env_map(Vec::new(), &[pair("", "x"), pair("A=B", "x"), pair("OK", "1")], false);
        assert!(env.contains_key(&OsString::from("OK")));
        assert!(!env.contains_key(&OsString::from("")));
        assert!(!env.contains_key(&OsString::from("A=B")));
    }

    #[test]
    fn case_insensitive_environments_keep_a_single_spelling_of_each_key() {
        let env = child_env_map(vec![pair("Term", "dumb"), pair("Path", "a")], &[pair("PATH", "b")], true);
        assert_eq!(env.keys().filter(|key| key.to_string_lossy().eq_ignore_ascii_case("term")).count(), 1);
        assert_eq!(env.keys().filter(|key| key.to_string_lossy().eq_ignore_ascii_case("path")).count(), 1);
        assert_eq!(env[&OsString::from("PATH")], OsString::from("b"));
    }

    #[test]
    fn case_sensitive_environments_keep_both_spellings() {
        let env = child_env_map(vec![pair("Path", "a")], &[pair("PATH", "b")], false);
        assert!(env.contains_key(&OsString::from("Path")) && env.contains_key(&OsString::from("PATH")));
    }
}
