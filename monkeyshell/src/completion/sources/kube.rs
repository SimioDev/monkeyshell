use std::path::{Path, PathBuf};

use super::super::{Item, Kind};
use super::npm::read_capped;

const MAX_CONTEXTS: usize = 300;
const MAX_FILES: usize = 8;

fn unquote(value: &str) -> &str {
    let value = value.trim();
    value
        .strip_prefix('"')
        .and_then(|rest| rest.strip_suffix('"'))
        .or_else(|| value.strip_prefix('\'').and_then(|rest| rest.strip_suffix('\'')))
        .unwrap_or(value)
}

fn plain_context(name: &str) -> bool {
    !name.is_empty() && !name.starts_with('-') && !name.chars().any(|c| c.is_control())
}

pub(crate) fn parse_contexts(text: &str) -> (Vec<String>, Option<String>) {
    let mut contexts = Vec::new();
    let mut current = None;
    let mut in_contexts = false;
    for line in text.lines() {
        if line.trim().is_empty() || line.trim_start().starts_with('#') {
            continue;
        }
        let top_level = !line.starts_with(char::is_whitespace) && !line.starts_with('-');
        if top_level {
            in_contexts = line.trim_end() == "contexts:";
            if let Some(value) = line.strip_prefix("current-context:") {
                let value = unquote(value);
                if plain_context(value) {
                    current = Some(value.to_string());
                }
            }
            continue;
        }
        if !in_contexts {
            continue;
        }
        let body = line.trim_start().trim_start_matches("- ").trim_start();
        if let Some(value) = body.strip_prefix("name:") {
            let name = unquote(value);
            let item_level = line.len() - line.trim_start().len();
            if plain_context(name) && item_level <= 2 && !contexts.contains(&name.to_string()) {
                contexts.push(name.to_string());
            }
        }
    }
    (contexts, current)
}

pub(crate) fn kubeconfig_paths(home: Option<&Path>, kubeconfig_env: Option<&str>) -> Vec<PathBuf> {
    let mut paths: Vec<PathBuf> = kubeconfig_env
        .filter(|value| !value.is_empty())
        .map(|value| std::env::split_paths(value).filter(|part| !part.as_os_str().is_empty()).collect())
        .unwrap_or_default();
    if paths.is_empty()
        && let Some(home) = home
    {
        paths.push(home.join(".kube").join("config"));
    }
    paths.truncate(MAX_FILES);
    paths
}

pub(crate) fn load(home: Option<&Path>, kubeconfig_env: Option<&str>) -> Vec<Item> {
    let mut items: Vec<Item> = Vec::new();
    for path in kubeconfig_paths(home, kubeconfig_env) {
        let Some(text) = read_capped(&path) else { continue };
        let (contexts, current) = parse_contexts(&text);
        for name in contexts {
            if items.len() < MAX_CONTEXTS && !items.iter().any(|item| item.value == name) {
                let detail = if current.as_deref() == Some(name.as_str()) { "current" } else { "" };
                items.push(Item::new(&name, Kind::Context, detail));
            }
        }
    }
    items
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::TestDir;

    const KUBECONFIG: &str = "apiVersion: v1\nclusters:\n- cluster:\n    server: https://a\n  name: cluster-a\ncontexts:\n- context:\n    cluster: cluster-a\n    user: admin\n  name: mtx-pro\n- context:\n    cluster: cluster-a\n    namespace: ns\n    user: admin\n  name: \"mtx-pre\"\ncurrent-context: mtx-pre\nkind: Config\nusers:\n- name: admin\n  user:\n    token: secret\n";

    #[test]
    fn reads_only_the_context_names_and_the_current_one() {
        let (contexts, current) = parse_contexts(KUBECONFIG);
        assert_eq!(contexts, ["mtx-pro", "mtx-pre"]);
        assert_eq!(current.as_deref(), Some("mtx-pre"));
    }

    #[test]
    fn cluster_and_user_names_are_not_contexts() {
        let (contexts, _) = parse_contexts(KUBECONFIG);
        assert!(!contexts.contains(&"cluster-a".to_string()));
        assert!(!contexts.contains(&"admin".to_string()));
    }

    #[test]
    fn indented_style_lists_and_odd_input_never_panic() {
        let text = "contexts:\n  - name: a\n    context:\n      cluster: c\n  - name: 'b'\n";
        assert_eq!(parse_contexts(text).0, ["a", "b"]);
        for odd in ["", "contexts:", "contexts:\n- name:", ":::", "\u{0}", "contexts:\n- name: -x\n- name: a\u{1}b\n"] {
            let _ = parse_contexts(odd);
        }
        assert!(parse_contexts("contexts:\n- name: -x\n").0.is_empty());
    }

    #[test]
    fn nothing_is_executed_and_secrets_are_not_returned() {
        let home = TestDir::new("kube-load");
        std::fs::create_dir_all(home.path().join(".kube")).unwrap();
        std::fs::write(home.path().join(".kube").join("config"), KUBECONFIG).unwrap();
        let items = load(Some(home.path()), None);
        let all: String = items.iter().map(|i| format!("{} {}", i.value, i.detail)).collect();
        assert!(!all.contains("secret"));
        assert_eq!(items.len(), 2);
        assert_eq!(items[1].detail, "current");
        assert!(items.iter().all(|i| i.kind == Kind::Context));
    }

    #[test]
    fn kubeconfig_env_lists_several_files_and_wins_over_the_default() {
        let dir = TestDir::new("kube-env");
        let a = dir.path().join("a.yaml");
        let b = dir.path().join("b.yaml");
        std::fs::write(&a, "contexts:\n- context: {}\n  name: one\n").unwrap();
        std::fs::write(&b, "contexts:\n- context: {}\n  name: two\n- context: {}\n  name: one\n").unwrap();
        let env = std::env::join_paths([&a, &b]).unwrap().to_string_lossy().to_string();
        let items = load(None, Some(&env));
        let names: Vec<&str> = items.iter().map(|i| i.value.as_str()).collect();
        assert_eq!(names, ["one", "two"]);
        assert!(load(None, None).is_empty());
    }
}
