use std::path::{Path, PathBuf};

use super::super::{Item, Kind};
use super::npm::{find_up, read_capped};

const MAX_TARGETS: usize = 1000;

const DIRECTIVES: [&str; 14] = [
    "ifeq", "ifneq", "ifdef", "ifndef", "else", "endif", "include", "-include", "sinclude", "define", "endef", "export",
    "unexport", "override",
];

fn plain_target(name: &str) -> bool {
    !name.is_empty()
        && !name.starts_with('-')
        && name.chars().all(|c| c.is_alphanumeric() || matches!(c, '_' | '-' | '.' | '/' | '+'))
}

fn strip_comment(line: &str) -> &str {
    let mut previous = ' ';
    for (index, c) in line.char_indices() {
        if c == '#' && previous != '\\' {
            return &line[..index];
        }
        previous = c;
    }
    line
}

pub(crate) fn parse_make_targets(text: &str) -> Vec<Item> {
    let mut items: Vec<Item> = Vec::new();
    let push = |name: &str, items: &mut Vec<Item>| {
        if plain_target(name) && !items.iter().any(|item| item.value == name) && items.len() < MAX_TARGETS {
            items.push(Item::new(name, Kind::Target, ""));
        }
    };
    for raw in text.lines() {
        if raw.starts_with('\t') || raw.starts_with(' ') || raw.starts_with('#') {
            continue;
        }
        let line = strip_comment(raw).trim_end();
        let first = line.split_whitespace().next().unwrap_or("");
        if DIRECTIVES.contains(&first) {
            continue;
        }
        let Some(colon) = line.find(':') else { continue };
        let (head, rest) = (&line[..colon], &line[colon + 1..]);
        if head.contains('=') || rest.starts_with('=') || rest.starts_with(":=") {
            continue;
        }
        let rest = rest.strip_prefix(':').unwrap_or(rest);
        let mut targets = head.split_whitespace();
        let Some(first_target) = targets.next() else { continue };
        if first_target == ".PHONY" {
            for name in rest.split_whitespace() {
                push(name, &mut items);
            }
            continue;
        }
        for name in std::iter::once(first_target).chain(targets) {
            if !name.starts_with('.') || name.starts_with("./") {
                push(name, &mut items);
            }
        }
    }
    items
}

pub(crate) fn parse_just_recipes(text: &str) -> Vec<Item> {
    let mut items: Vec<Item> = Vec::new();
    let mut doc = String::new();
    for raw in text.lines() {
        if let Some(comment) = raw.strip_prefix('#') {
            doc = comment.trim().to_string();
            continue;
        }
        let current_doc = std::mem::take(&mut doc);
        if raw.is_empty() || raw.starts_with(char::is_whitespace) || raw.starts_with('[') {
            if raw.starts_with('[') {
                doc = current_doc;
            }
            continue;
        }
        let Some(colon) = raw.find(':') else { continue };
        if raw[colon + 1..].starts_with('=') {
            continue;
        }
        let head = raw[..colon].trim_start_matches('@');
        let name = head.split_whitespace().next().unwrap_or("");
        let valid = name.chars().next().is_some_and(|c| c.is_ascii_alphabetic())
            && name.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-'));
        if valid && !items.iter().any(|item| item.value == name) && items.len() < MAX_TARGETS {
            items.push(Item::new(name, Kind::Target, &current_doc));
        }
    }
    items
}

pub(crate) fn load_make(cwd: &Path) -> Vec<Item> {
    ["GNUmakefile", "makefile", "Makefile"]
        .iter()
        .map(|name| cwd.join(name))
        .find(|path| path.is_file())
        .and_then(|path| read_capped(&path))
        .map(|text| parse_make_targets(&text))
        .unwrap_or_default()
}

pub(crate) fn just_file(cwd: &Path) -> Option<PathBuf> {
    find_up(cwd, &["justfile", "Justfile", ".justfile"])
}

pub(crate) fn load_just(cwd: &Path) -> Vec<Item> {
    just_file(cwd)
        .and_then(|path| read_capped(&path))
        .map(|text| parse_just_recipes(&text))
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::TestDir;

    fn values(items: &[Item]) -> Vec<&str> {
        items.iter().map(|item| item.value.as_str()).collect()
    }

    #[test]
    fn finds_targets_and_ignores_variables_recipes_and_special_targets() {
        let text = "CC = gcc\nCFLAGS := -O2 -Wall\nOUT ?= build\nexport PATH := /x:$(PATH)\n.PHONY: all clean test\n\nall: build test\n\nbuild: main.o util.o\n\t$(CC) -o app $^\n\nclean:\n\trm -rf build\n\n%.o: %.c\n\t$(CC) -c $<\n\ndeps := a b\n\tindented: not a target\n# comment: here\nifeq ($(OS),Linux)\nlinux-only:\nendif\nbuild/app: main.o  # trailing: comment\n.DEFAULT_GOAL := all\n.SUFFIXES:\n";
        let items = parse_make_targets(text);
        let names = values(&items);
        for want in ["all", "clean", "test", "build", "linux-only", "build/app"] {
            assert!(names.contains(&want), "{want} in {names:?}");
        }
        for not in ["CC", "CFLAGS", "OUT", "PATH", "%.o", "deps", "indented", "comment", ".PHONY", ".SUFFIXES", ".DEFAULT_GOAL", "main.o"] {
            assert!(!names.contains(&not), "{not} in {names:?}");
        }
        assert!(items.iter().all(|item| item.kind == Kind::Target));
    }

    #[test]
    fn multiple_targets_on_one_rule_and_double_colon_rules() {
        let items = parse_make_targets("a b c: dep\nd:: dep\n");
        assert_eq!(values(&items), ["a", "b", "c", "d"]);
    }

    #[test]
    fn duplicates_are_listed_once_and_odd_input_never_panics() {
        let items = parse_make_targets("a:\na:\n.PHONY: a b\n");
        assert_eq!(values(&items), ["a", "b"]);
        for text in ["", ":", "::", "\u{0}:", ": a", "a b", "日本: x\n", "x:=\n", "\\\n:\n"] {
            let _ = parse_make_targets(text);
        }
    }

    #[test]
    fn nothing_from_the_repository_is_executed_only_parsed() {
        let dir = TestDir::new("make-noexec");
        let marker = dir.path().join("pwned");
        std::fs::write(
            dir.path().join("Makefile"),
            format!("$(shell touch {})\nall:\n\ttouch {}\n", marker.display(), marker.display()),
        )
        .unwrap();
        let items = load_make(dir.path());
        assert_eq!(values(&items), ["all"]);
        assert!(!marker.exists());
    }

    #[test]
    fn load_make_prefers_gnumakefile_and_reads_only_the_cwd() {
        let dir = TestDir::new("make-load");
        std::fs::write(dir.path().join("Makefile"), "mk:\n").unwrap();
        std::fs::write(dir.path().join("GNUmakefile"), "gnu:\n").unwrap();
        assert_eq!(values(&load_make(dir.path())), ["gnu"]);
        let sub = dir.path().join("sub");
        std::fs::create_dir_all(&sub).unwrap();
        assert!(load_make(&sub).is_empty());
    }

    #[test]
    fn just_recipes_skip_assignments_settings_attributes_and_private_names() {
        let text = "set shell := [\"bash\", \"-c\"]\nversion := \"1\"\nalias b := build\n\n# Build everything\nbuild target='all' *flags: setup\n    cargo build\n\n[private]\n_helper:\n    true\n\n@quiet:\n    echo hi\n\ntest-all: build\n    cargo test\n";
        let items = parse_just_recipes(text);
        assert_eq!(values(&items), ["build", "quiet", "test-all"]);
        assert_eq!(items[0].detail, "Build everything");
    }

    #[test]
    fn just_is_searched_upwards() {
        let dir = TestDir::new("just-up");
        std::fs::write(dir.path().join("justfile"), "go:\n    true\n").unwrap();
        let nested = dir.path().join("a/b");
        std::fs::create_dir_all(&nested).unwrap();
        assert_eq!(values(&load_just(&nested)), ["go"]);
    }
}
