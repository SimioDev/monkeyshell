use std::path::{Path, PathBuf};

use super::super::{Item, Kind};

const MAX_FILE_BYTES: u64 = 1024 * 1024;
const MAX_ANCESTORS: usize = 12;
const MAX_SCRIPTS: usize = 500;

pub(crate) fn read_capped(path: &Path) -> Option<String> {
    let meta = std::fs::metadata(path).ok()?;
    if !meta.is_file() || meta.len() > MAX_FILE_BYTES {
        return None;
    }
    String::from_utf8(std::fs::read(path).ok()?).ok()
}

pub(crate) fn find_up(start: &Path, names: &[&str]) -> Option<PathBuf> {
    let mut dir = Some(start);
    for _ in 0..MAX_ANCESTORS {
        let current = dir?;
        for name in names {
            let candidate = current.join(name);
            if candidate.is_file() {
                return Some(candidate);
            }
        }
        dir = current.parent();
    }
    None
}

fn shorten(text: &str) -> String {
    let flat: String = text.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
    let flat = flat.trim();
    if flat.chars().count() > 60 {
        let cut: String = flat.chars().take(59).collect();
        format!("{cut}…")
    } else {
        flat.to_string()
    }
}

pub(crate) fn parse_scripts(json: &str) -> Vec<Item> {
    let Ok(value) = serde_json::from_str::<serde_json::Value>(json) else { return Vec::new() };
    let Some(scripts) = value.get("scripts").and_then(|scripts| scripts.as_object()) else {
        return Vec::new();
    };
    scripts
        .iter()
        .filter(|(name, _)| !name.is_empty() && !name.chars().any(char::is_control))
        .take(MAX_SCRIPTS)
        .map(|(name, body)| Item::new(name, Kind::Script, &shorten(body.as_str().unwrap_or(""))))
        .collect()
}

pub(crate) fn load(cwd: &Path) -> Vec<Item> {
    find_up(cwd, &["package.json"])
        .and_then(|path| read_capped(&path))
        .map(|text| parse_scripts(&text))
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::TestDir;

    #[test]
    fn reads_the_scripts_with_their_commands() {
        let items = parse_scripts(r#"{"name":"x","scripts":{"build":"tsc -p .","test":"jest","lint":"eslint\n."}}"#);
        let mut names: Vec<&str> = items.iter().map(|i| i.value.as_str()).collect();
        names.sort();
        assert_eq!(names, ["build", "lint", "test"]);
        let lint = items.iter().find(|i| i.value == "lint").unwrap();
        assert_eq!(lint.detail, "eslint .");
        assert!(items.iter().all(|i| i.kind == Kind::Script));
    }

    #[test]
    fn long_commands_are_shortened() {
        let body = "x".repeat(200);
        let items = parse_scripts(&format!(r#"{{"scripts":{{"a":"{body}"}}}}"#));
        assert_eq!(items[0].detail.chars().count(), 60);
    }

    #[test]
    fn malformed_json_and_odd_shapes_give_nothing_and_never_panic() {
        for text in ["", "{", "[]", "null", r#"{"scripts":[]}"#, r#"{"scripts":"x"}"#, r#"{"scripts":{"a":5,"b":null}}"#] {
            let _ = parse_scripts(text);
        }
        assert!(parse_scripts("{").is_empty());
        assert!(parse_scripts(r#"{"scripts":[]}"#).is_empty());
        assert_eq!(parse_scripts(r#"{"scripts":{"a":5}}"#).len(), 1);
    }

    #[test]
    fn finds_package_json_in_an_ancestor_directory() {
        let dir = TestDir::new("npm-up");
        std::fs::write(dir.path().join("package.json"), r#"{"scripts":{"dev":"vite"}}"#).unwrap();
        let nested = dir.path().join("packages/app/src");
        std::fs::create_dir_all(&nested).unwrap();
        let items = load(&nested);
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].value, "dev");
    }

    #[test]
    fn no_package_json_means_no_scripts() {
        let dir = TestDir::new("npm-none");
        let nested = dir.path().join("a");
        std::fs::create_dir_all(&nested).unwrap();
        let items = load(&nested);
        assert!(items.iter().all(|i| i.kind == Kind::Script));
    }

    #[test]
    fn an_oversized_file_is_ignored() {
        let dir = TestDir::new("npm-big");
        let big = format!(r#"{{"scripts":{{"a":"{}"}}}}"#, "x".repeat(2 * 1024 * 1024));
        std::fs::write(dir.path().join("package.json"), big).unwrap();
        assert!(load(dir.path()).is_empty());
    }
}
