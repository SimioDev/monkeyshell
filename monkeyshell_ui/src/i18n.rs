use std::collections::HashMap;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU8, Ordering};

use monkeyshell_config::UiLanguage;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Lang {
    En,
    Es,
}

impl Lang {
    pub const ALL: [Lang; 2] = [Lang::En, Lang::Es];

    pub fn code(self) -> &'static str {
        match self {
            Lang::En => "en",
            Lang::Es => "es",
        }
    }

    pub fn native_name(self) -> &'static str {
        match self {
            Lang::En => "English",
            Lang::Es => "Español",
        }
    }

    fn from_u8(value: u8) -> Lang {
        if value == 1 { Lang::Es } else { Lang::En }
    }

    fn as_u8(self) -> u8 {
        match self {
            Lang::En => 0,
            Lang::Es => 1,
        }
    }
}

pub const LOCALE_SOURCES: [(Lang, &str); 2] =
    [(Lang::En, include_str!("../locales/en.txt")), (Lang::Es, include_str!("../locales/es.txt"))];

type Catalog = HashMap<&'static str, &'static str>;

static CURRENT: AtomicU8 = AtomicU8::new(0);
static CATALOGS: OnceLock<[Catalog; 2]> = OnceLock::new();

pub fn parse_catalog(source: &'static str) -> Catalog {
    let mut map = Catalog::new();
    for line in source.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let Some((key, value)) = line.split_once(" = ") else { continue };
        let value: &'static str = if value.contains('\\') {
            Box::leak(value.replace("\\n", "\n").replace("\\\\", "\\").into_boxed_str())
        } else {
            value
        };
        map.insert(key.trim(), value);
    }
    map
}

fn catalogs() -> &'static [Catalog; 2] {
    CATALOGS.get_or_init(|| [parse_catalog(LOCALE_SOURCES[0].1), parse_catalog(LOCALE_SOURCES[1].1)])
}

pub fn catalog(lang: Lang) -> &'static HashMap<&'static str, &'static str> {
    &catalogs()[lang.as_u8() as usize]
}

pub fn language() -> Lang {
    Lang::from_u8(CURRENT.load(Ordering::Relaxed))
}

pub fn set_language(lang: Lang) {
    CURRENT.store(lang.as_u8(), Ordering::Relaxed);
}

pub fn resolve_language<F: Fn(&str) -> Option<String>>(setting: UiLanguage, env: F) -> Lang {
    match setting {
        UiLanguage::En => Lang::En,
        UiLanguage::Es => Lang::Es,
        UiLanguage::Auto => {
            for var in ["LC_ALL", "LC_MESSAGES", "LANGUAGE", "LANG"] {
                let Some(value) = env(var) else { continue };
                let value = value.trim();
                if value.is_empty() {
                    continue;
                }
                let first = value.split(':').next().unwrap_or("");
                return if first.as_bytes().get(..2).is_some_and(|head| head.eq_ignore_ascii_case(b"es")) && matches!(first.as_bytes().get(2), None | Some(b'_' | b'.' | b'@' | b'-')) {
                    Lang::Es
                } else {
                    Lang::En
                };
            }
            Lang::En
        }
    }
}

pub fn system_language(setting: UiLanguage) -> Lang {
    resolve_language(setting, |name| std::env::var(name).ok())
}

pub fn tr_in(lang: Lang, key: &str) -> &str {
    let cats = catalogs();
    if let Some(text) = cats[lang.as_u8() as usize].get(key) {
        return text;
    }
    if let Some(text) = cats[0].get(key) {
        return text;
    }
    key
}

pub fn tr(key: &'static str) -> &'static str {
    let cats = catalogs();
    cats[language().as_u8() as usize].get(key).or_else(|| cats[0].get(key)).copied().unwrap_or(key)
}

pub fn fill(template: &str, args: &[(&str, &str)]) -> String {
    let mut out = template.to_string();
    for (name, value) in args {
        out = out.replace(&format!("{{{name}}}"), value);
    }
    out
}

pub fn tr_args_in(lang: Lang, key: &str, args: &[(&str, &str)]) -> String {
    fill(tr_in(lang, key), args)
}

pub fn tr_args(key: &'static str, args: &[(&str, &str)]) -> String {
    fill(tr(key), args)
}

fn plural_suffix(lang: Lang, count: u64) -> &'static str {
    let _ = lang;
    if count == 1 { "one" } else { "other" }
}

pub fn tr_plural_in(lang: Lang, key: &str, count: u64) -> String {
    let full = format!("{key}.{}", plural_suffix(lang, count));
    fill(tr_in(lang, &full), &[("n", &count.to_string())])
}

pub fn tr_plural(key: &str, count: u64) -> String {
    tr_plural_in(language(), key, count)
}

pub fn marker_names(text: &str) -> Vec<String> {
    let mut names = Vec::new();
    let mut rest = text;
    while let Some(start) = rest.find('{') {
        let after = &rest[start + 1..];
        let Some(end) = after.find('}') else { break };
        names.push(after[..end].to_string());
        rest = &after[end + 1..];
    }
    names.sort();
    names.dedup();
    names
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;
    use std::path::{Path, PathBuf};

    fn env_of(pairs: &'static [(&'static str, &'static str)]) -> impl Fn(&str) -> Option<String> {
        move |name| pairs.iter().find(|(k, _)| *k == name).map(|(_, v)| v.to_string())
    }

    #[test]
    fn explicit_settings_ignore_the_environment() {
        let env = env_of(&[("LANG", "es_ES.UTF-8")]);
        assert_eq!(resolve_language(UiLanguage::En, &env), Lang::En);
        assert_eq!(resolve_language(UiLanguage::Es, env_of(&[("LANG", "en_US.UTF-8")])), Lang::Es);
    }

    #[test]
    fn auto_follows_the_locale_variables_in_priority_order() {
        for value in ["es_ES.UTF-8", "es_CO", "es", "es_MX.UTF-8", "ES_ar", "es@euro"] {
            let found = resolve_language(UiLanguage::Auto, |name| (name == "LANG").then(|| value.to_string()));
            assert_eq!(found, Lang::Es, "{value}");
        }
        for value in ["en_US.UTF-8", "C", "POSIX", "", "  ", "garbage", "fr_FR", "esperanto", "e"] {
            let found = resolve_language(UiLanguage::Auto, |name| (name == "LANG").then(|| value.to_string()));
            assert_eq!(found, Lang::En, "{value:?}");
        }
        assert_eq!(resolve_language(UiLanguage::Auto, env_of(&[("LC_ALL", "en_US"), ("LANG", "es_ES")])), Lang::En);
        assert_eq!(resolve_language(UiLanguage::Auto, env_of(&[("LC_MESSAGES", "es_ES"), ("LANG", "en_US")])), Lang::Es);
        assert_eq!(resolve_language(UiLanguage::Auto, env_of(&[("LC_ALL", ""), ("LANG", "es_CO.UTF-8")])), Lang::Es);
        assert_eq!(resolve_language(UiLanguage::Auto, env_of(&[("LANGUAGE", "es:en")])), Lang::Es);
        assert_eq!(resolve_language(UiLanguage::Auto, env_of(&[("LANGUAGE", "en:es")])), Lang::En);
        assert_eq!(resolve_language(UiLanguage::Auto, env_of(&[])), Lang::En);
    }

    #[test]
    fn missing_keys_fall_back_to_english_then_to_the_key() {
        assert_eq!(tr_in(Lang::Es, "no.such.key.anywhere"), "no.such.key.anywhere");
        assert_eq!(tr_in(Lang::En, "i18n.test.hello"), "Hello");
        assert_eq!(tr_in(Lang::Es, "i18n.test.hello"), "Hola");
    }

    #[test]
    fn arguments_and_plurals_are_filled() {
        assert_eq!(tr_args_in(Lang::En, "i18n.test.greet", &[("name", "Ada")]), "Hello, Ada");
        assert_eq!(tr_args_in(Lang::Es, "i18n.test.greet", &[("name", "Ada")]), "Hola, Ada");
        assert_eq!(tr_plural_in(Lang::En, "i18n.test.files", 1), "1 file");
        assert_eq!(tr_plural_in(Lang::En, "i18n.test.files", 3), "3 files");
        assert_eq!(tr_plural_in(Lang::Es, "i18n.test.files", 1), "1 archivo");
        assert_eq!(tr_plural_in(Lang::Es, "i18n.test.files", 0), "0 archivos");
    }

    #[test]
    fn the_language_can_be_switched_at_runtime() {
        let before = language();
        set_language(Lang::Es);
        assert_eq!(tr("i18n.test.hello"), "Hola");
        set_language(Lang::En);
        assert_eq!(tr("i18n.test.hello"), "Hello");
        set_language(before);
    }

    #[test]
    fn catalog_parsing_unescapes_newlines_and_skips_comments() {
        let map = parse_catalog("# note\n\na.b = one\\ntwo\nc = plain\nbroken line\n");
        assert_eq!(map["a.b"], "one\ntwo");
        assert_eq!(map["c"], "plain");
        assert_eq!(map.len(), 2);
    }

    #[test]
    fn both_languages_define_exactly_the_same_keys() {
        let en: BTreeSet<_> = catalog(Lang::En).keys().copied().collect();
        let es: BTreeSet<_> = catalog(Lang::Es).keys().copied().collect();
        let only_en: Vec<_> = en.difference(&es).collect();
        let only_es: Vec<_> = es.difference(&en).collect();
        assert!(only_en.is_empty(), "missing in es: {only_en:?}");
        assert!(only_es.is_empty(), "missing in en: {only_es:?}");
    }

    #[test]
    fn placeholders_match_and_no_text_is_empty() {
        for (key, en) in catalog(Lang::En) {
            let es = catalog(Lang::Es).get(key).copied().unwrap_or("");
            assert!(!en.trim().is_empty(), "empty en text for {key}");
            assert!(!es.trim().is_empty(), "empty es text for {key}");
            assert_eq!(marker_names(en), marker_names(es), "placeholders differ for {key}");
        }
    }

    #[test]
    fn every_catalog_line_is_well_formed_and_unique() {
        for (lang, source) in LOCALE_SOURCES {
            let mut seen = BTreeSet::new();
            for (index, line) in source.lines().enumerate() {
                let trimmed = line.trim();
                if trimmed.is_empty() || trimmed.starts_with('#') {
                    continue;
                }
                let (key, _) = line.split_once(" = ").unwrap_or_else(|| panic!("{}:{}: no ' = '", lang.code(), index + 1));
                assert!(!key.is_empty() && key.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'.' || b == b'_'), "{}:{}: bad key {key}", lang.code(), index + 1);
                assert!(seen.insert(key), "{}:{}: duplicate key {key}", lang.code(), index + 1);
            }
        }
    }

    fn rust_sources() -> Vec<(PathBuf, String)> {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let mut out = Vec::new();
        for krate in ["monkeyshell", "monkeyshell_ui", "monkeyshell_renderer", "monkeyshell_panel", "monkeyshell_plugin", "monkeyshell_config"] {
            let mut stack = vec![root.join(krate).join("src")];
            while let Some(dir) = stack.pop() {
                let Ok(entries) = std::fs::read_dir(&dir) else { continue };
                for entry in entries.flatten() {
                    let path = entry.path();
                    if path.is_dir() {
                        if path.file_name().is_some_and(|n| n == "vendored") {
                            continue;
                        }
                        stack.push(path);
                    } else if path.extension().is_some_and(|e| e == "rs") {
                        if let Ok(text) = std::fs::read_to_string(&path) {
                            out.push((path, text));
                        }
                    }
                }
            }
        }
        out
    }

    fn literal_keys(text: &str) -> Vec<String> {
        let mut keys = Vec::new();
        for call in ["tr(\"", "tr_args(\"", "tr_plural(\""] {
            let mut rest = text;
            while let Some(at) = rest.find(call) {
                let before = rest[..at].chars().next_back();
                let after = &rest[at + call.len()..];
                rest = after;
                if before.is_some_and(|c| c.is_alphanumeric() || c == '_') {
                    continue;
                }
                if let Some(end) = after.find('"') {
                    keys.push(after[..end].to_string());
                }
            }
        }
        keys
    }

    fn catalog_has(key: &str) -> bool {
        let en = catalog(Lang::En);
        en.contains_key(key) || en.contains_key(format!("{key}.one").as_str()) || en.contains_key(format!("{key}.other").as_str())
    }

    #[test]
    fn every_literal_key_used_in_the_sources_exists_in_the_catalog() {
        let mut missing = Vec::new();
        for (path, text) in rust_sources() {
            if path.ends_with("i18n.rs") {
                continue;
            }
            for key in literal_keys(&text) {
                if !catalog_has(&key) {
                    missing.push(format!("{}: {key}", path.display()));
                }
            }
        }
        assert!(missing.is_empty(), "keys used but not in the catalog:\n{}", missing.join("\n"));
    }

    const DYNAMIC_PREFIXES: [&str; 1] = ["action."];

    #[test]
    fn every_catalog_key_is_referenced_by_the_sources() {
        let sources: Vec<_> = rust_sources().into_iter().filter(|(p, _)| !p.ends_with("i18n.rs")).collect();
        let mut unused = Vec::new();
        for key in catalog(Lang::En).keys() {
            if key.starts_with("i18n.test.") || DYNAMIC_PREFIXES.iter().any(|p| key.starts_with(p)) {
                continue;
            }
            let base = key.strip_suffix(".one").or_else(|| key.strip_suffix(".other")).unwrap_or(key);
            let quoted = format!("\"{base}\"");
            if !sources.iter().any(|(_, text)| text.contains(&quoted)) {
                unused.push(*key);
            }
        }
        unused.sort();
        assert!(unused.is_empty(), "catalog keys not used anywhere:\n{}", unused.join("\n"));
    }
}
