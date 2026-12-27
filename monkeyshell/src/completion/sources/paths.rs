use std::collections::HashMap;
use std::path::{Path, PathBuf};

use super::super::{Item, Kind};

const MAX_ENTRIES_READ: usize = 5000;

pub(crate) struct PathQuery {
    pub(crate) dir_prefix: String,
    pub(crate) base: String,
}

pub(crate) fn split_typed(typed: &str) -> PathQuery {
    split_typed_for(typed, cfg!(windows))
}

fn is_separator(c: char, windows_style: bool) -> bool {
    c == '/' || (windows_style && c == '\\')
}

pub(crate) fn has_drive_prefix(text: &str) -> bool {
    let mut chars = text.chars();
    chars.next().is_some_and(|c| c.is_ascii_alphabetic()) && chars.next() == Some(':')
        && chars.next().is_none_or(|c| c == '/' || c == '\\')
}

pub(crate) fn split_typed_for(typed: &str, windows_style: bool) -> PathQuery {
    match typed.rfind(|c| is_separator(c, windows_style)) {
        Some(index) => PathQuery { dir_prefix: typed[..=index].to_string(), base: typed[index + 1..].to_string() },
        None if windows_style && typed.chars().nth(1) == Some(':') && typed.chars().next().is_some_and(|c| c.is_ascii_alphabetic()) => {
            PathQuery { dir_prefix: typed[..2].to_string(), base: typed[2..].to_string() }
        }
        None => PathQuery { dir_prefix: String::new(), base: typed.to_string() },
    }
}

pub(crate) fn expand_variables(text: &str, env: &HashMap<String, String>) -> Option<String> {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '$' {
            out.push(c);
            continue;
        }
        let name: String = if chars.peek() == Some(&'{') {
            chars.next();
            let mut name = String::new();
            loop {
                match chars.next() {
                    Some('}') => break,
                    Some(ch) if ch.is_ascii_alphanumeric() || ch == '_' => name.push(ch),
                    _ => return None,
                }
            }
            name
        } else {
            let mut name = String::new();
            while let Some(&ch) = chars.peek() {
                if ch.is_ascii_alphanumeric() || ch == '_' {
                    name.push(ch);
                    chars.next();
                } else {
                    break;
                }
            }
            name
        };
        if name.is_empty() {
            return None;
        }
        out.push_str(env.get(&name)?);
    }
    Some(out)
}

pub(crate) fn resolve_dir(dir_prefix: &str, cwd: &Path, home: Option<&Path>, env: &HashMap<String, String>) -> Option<PathBuf> {
    resolve_dir_for(dir_prefix, cwd, home, env, cfg!(windows))
}

pub(crate) fn resolve_dir_for(
    dir_prefix: &str,
    cwd: &Path,
    home: Option<&Path>,
    env: &HashMap<String, String>,
    windows_style: bool,
) -> Option<PathBuf> {
    let tilde_rest = dir_prefix
        .strip_prefix('~')
        .and_then(|rest| rest.strip_prefix(|c| is_separator(c, windows_style)));
    let expanded = if let Some(rest) = tilde_rest {
        let expanded_rest = expand_variables(rest, env)?;
        return Some(home?.join(expanded_rest));
    } else if dir_prefix.starts_with('~') {
        return None;
    } else {
        expand_variables(dir_prefix, env)?
    };
    if expanded.is_empty() {
        Some(cwd.to_path_buf())
    } else if expanded.starts_with('/') || (windows_style && (expanded.starts_with('\\') || has_drive_prefix(&expanded))) {
        Some(PathBuf::from(expanded))
    } else {
        Some(cwd.join(expanded))
    }
}

pub(crate) fn list(
    typed: &str,
    cwd: &Path,
    home: Option<&Path>,
    env: &HashMap<String, String>,
    dirs_only: bool,
) -> (PathQuery, Vec<Item>) {
    if typed == "~" && home.is_some() {
        let query = PathQuery { dir_prefix: String::new(), base: "~".to_string() };
        return (query, vec![Item::new("~/", Kind::Directory, "")]);
    }
    let query = split_typed(typed);
    let Some(dir) = resolve_dir(&query.dir_prefix, cwd, home, env) else {
        return (query, Vec::new());
    };
    let Ok(entries) = std::fs::read_dir(&dir) else { return (query, Vec::new()) };
    let show_hidden = query.base.starts_with('.');
    let separator = if cfg!(windows) && query.dir_prefix.contains('\\') && !query.dir_prefix.contains('/') { '\\' } else { '/' };
    let mut items = Vec::new();
    for entry in entries.flatten().take(MAX_ENTRIES_READ) {
        let Some(name) = entry.file_name().to_str().map(str::to_string) else { continue };
        if name.starts_with('.') && !show_hidden {
            continue;
        }
        let is_dir = entry.path().is_dir();
        if dirs_only && !is_dir {
            continue;
        }
        let value = if is_dir { format!("{name}{separator}") } else { name };
        items.push(Item::new(&value, if is_dir { Kind::Directory } else { Kind::File }, ""));
    }
    items.sort_by(|a, b| {
        (a.kind != Kind::Directory)
            .cmp(&(b.kind != Kind::Directory))
            .then_with(|| a.value.to_lowercase().cmp(&b.value.to_lowercase()))
    });
    (query, items)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::TestDir;

    fn env(pairs: &[(&str, &str)]) -> HashMap<String, String> {
        pairs.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect()
    }

    fn values(items: &[Item]) -> Vec<String> {
        let mut values: Vec<String> = items.iter().map(|i| i.value.clone()).collect();
        values.sort();
        values
    }

    fn tree(tag: &str) -> TestDir {
        let dir = TestDir::new(tag);
        std::fs::create_dir_all(dir.path().join("src")).unwrap();
        std::fs::create_dir_all(dir.path().join("docs")).unwrap();
        std::fs::create_dir_all(dir.path().join(".hidden")).unwrap();
        std::fs::write(dir.path().join("README.md"), "").unwrap();
        std::fs::write(dir.path().join("src/main.rs"), "").unwrap();
        std::fs::write(dir.path().join(".env"), "").unwrap();
        dir
    }

    #[test]
    fn windows_style_parsing_accepts_backslashes_and_drive_letters() {
        let query = split_typed_for("src\\ma", true);
        assert_eq!((query.dir_prefix.as_str(), query.base.as_str()), ("src\\", "ma"));
        let query = split_typed_for("C:\\Users\\ne", true);
        assert_eq!((query.dir_prefix.as_str(), query.base.as_str()), ("C:\\Users\\", "ne"));
        let query = split_typed_for("C:/Users/ne", true);
        assert_eq!((query.dir_prefix.as_str(), query.base.as_str()), ("C:/Users/", "ne"));
        let query = split_typed_for("C:do", true);
        assert_eq!((query.dir_prefix.as_str(), query.base.as_str()), ("C:", "do"));
        let query = split_typed_for("a\\b", false);
        assert_eq!(query.dir_prefix, "");
        assert!(has_drive_prefix("C:\\x") && has_drive_prefix("d:") && !has_drive_prefix("ab:") && !has_drive_prefix("1:"));
    }

    #[test]
    fn windows_style_directories_resolve_with_path_joins() {
        let vars = env(&[]);
        let home = Path::new("/h");
        assert_eq!(resolve_dir_for("C:\\", Path::new("/w"), None, &vars, true), Some(PathBuf::from("C:\\")));
        assert_eq!(resolve_dir_for("~\\proj\\", Path::new("/w"), Some(home), &vars, true), Some(home.join("proj\\")));
        assert_eq!(resolve_dir_for("sub\\", Path::new("/w"), None, &vars, true), Some(Path::new("/w").join("sub\\")));
        assert_eq!(resolve_dir_for("~/proj/", Path::new("/w"), Some(home), &vars, false), Some(home.join("proj/")));
        assert_eq!(resolve_dir_for("~user/", Path::new("/w"), Some(home), &vars, false), None);
    }

    #[test]
    fn splits_at_the_last_slash() {
        let query = split_typed("a/b/c");
        assert_eq!((query.dir_prefix.as_str(), query.base.as_str()), ("a/b/", "c"));
        let query = split_typed("c");
        assert_eq!((query.dir_prefix.as_str(), query.base.as_str()), ("", "c"));
        let query = split_typed("a/");
        assert_eq!((query.dir_prefix.as_str(), query.base.as_str()), ("a/", ""));
    }

    #[test]
    fn lists_the_cwd_hiding_dotfiles_and_marking_directories() {
        let dir = tree("paths-cwd");
        let (_, items) = list("", dir.path(), None, &env(&[]), false);
        assert_eq!(values(&items), ["README.md", "docs/", "src/"]);
        let docs = items.iter().find(|i| i.value == "docs/").unwrap();
        assert_eq!(docs.kind, Kind::Directory);
        assert_eq!(items.iter().find(|i| i.value == "README.md").unwrap().kind, Kind::File);
    }

    #[test]
    fn dotfiles_appear_only_when_the_typed_name_starts_with_a_dot() {
        let dir = tree("paths-dot");
        let (_, items) = list(".", dir.path(), None, &env(&[]), false);
        assert_eq!(values(&items), [".env", ".hidden/", "README.md", "docs/", "src/"]);
    }

    #[test]
    fn only_directories_after_cd() {
        let dir = tree("paths-dirs");
        let (_, items) = list("", dir.path(), None, &env(&[]), true);
        assert_eq!(values(&items), ["docs/", "src/"]);
    }

    #[test]
    fn nested_relative_and_absolute_directories() {
        let dir = tree("paths-nested");
        let (query, items) = list("src/", dir.path(), None, &env(&[]), false);
        assert_eq!(values(&items), ["main.rs"]);
        assert_eq!(query.base, "");
        let absolute = format!("{}/src/", dir.path().display());
        let (query, items) = list(&absolute, Path::new("/"), None, &env(&[]), false);
        assert_eq!(values(&items), ["main.rs"]);
        assert_eq!(query.dir_prefix, absolute);
    }

    #[test]
    fn tilde_and_simple_variables_expand_but_the_typed_form_is_kept() {
        let home = tree("paths-home");
        let (query, items) = list("~/s", Path::new("/"), Some(home.path()), &env(&[]), false);
        assert_eq!(query.dir_prefix, "~/");
        assert_eq!(values(&items), ["README.md", "docs/", "src/"]);
        let home_text = home.path().to_string_lossy().to_string();
        let (query, items) = list("$HOME/src/", Path::new("/"), None, &env(&[("HOME", &home_text)]), false);
        assert_eq!(query.dir_prefix, "$HOME/src/");
        assert_eq!(values(&items), ["main.rs"]);
        let (_, items) = list("${H}/src/", Path::new("/"), None, &env(&[("H", &home_text)]), false);
        assert_eq!(values(&items), ["main.rs"]);
    }

    #[test]
    fn a_lone_tilde_offers_the_home_directory_and_unknown_things_give_nothing() {
        let home = tree("paths-lone");
        let (_, items) = list("~", Path::new("/"), Some(home.path()), &env(&[]), false);
        assert_eq!(values(&items), ["~/"]);
        let (_, items) = list("$NOPE/", Path::new("/"), None, &env(&[]), false);
        assert!(items.is_empty());
        let (_, items) = list("~root/", Path::new("/"), Some(home.path()), &env(&[]), false);
        assert!(items.is_empty());
        let (_, items) = list("${bad/", Path::new("/"), None, &env(&[]), false);
        assert!(items.is_empty());
        let (_, items) = list("nonexistent-dir-xyz/", Path::new("/"), None, &env(&[]), false);
        assert!(items.is_empty());
    }

    #[cfg(unix)]
    #[test]
    fn symlinks_to_directories_count_as_directories() {
        let dir = tree("paths-link");
        std::os::unix::fs::symlink(dir.path().join("src"), dir.path().join("link")).unwrap();
        let (_, items) = list("li", dir.path(), None, &env(&[]), true);
        assert_eq!(values(&items), ["docs/", "link/", "src/"]);
    }

    #[cfg(unix)]
    #[test]
    fn names_with_control_characters_are_returned_and_left_for_the_edit_step_to_refuse() {
        let dir = TestDir::new("paths-ctl");
        std::fs::write(dir.path().join("a\nb"), "").unwrap();
        let (_, items) = list("", dir.path(), None, &env(&[]), false);
        assert_eq!(items.len(), 1);
    }

    #[test]
    fn variable_expansion_rejects_malformed_input() {
        let vars = env(&[("A", "x")]);
        assert_eq!(expand_variables("$A/y", &vars).as_deref(), Some("x/y"));
        assert_eq!(expand_variables("${A}y", &vars).as_deref(), Some("xy"));
        assert_eq!(expand_variables("$", &vars), None);
        assert_eq!(expand_variables("${A", &vars), None);
        assert_eq!(expand_variables("$B", &vars), None);
        assert_eq!(expand_variables("plain", &vars).as_deref(), Some("plain"));
    }
}
