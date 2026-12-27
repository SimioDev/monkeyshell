use std::path::{Path, PathBuf};

use super::super::{Item, Kind};
use super::npm::read_capped;

const MAX_HOSTS: usize = 500;
const MAX_INCLUDE_DEPTH: usize = 3;

fn plain_host(name: &str) -> bool {
    !name.is_empty()
        && !name.starts_with('-')
        && name.chars().all(|c| c.is_alphanumeric() || matches!(c, '.' | '_' | '-' | ':' | '@' | '%' | '+'))
}

pub(crate) fn parse_config_hosts(text: &str) -> Vec<String> {
    let mut hosts = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        let Some((keyword, rest)) = line.split_once(|c: char| c.is_whitespace() || c == '=') else { continue };
        if !keyword.eq_ignore_ascii_case("host") {
            continue;
        }
        for pattern in rest.trim_start_matches(['=', ' ', '\t']).split_whitespace() {
            if plain_host(pattern) && !hosts.contains(&pattern.to_string()) {
                hosts.push(pattern.to_string());
            }
        }
    }
    hosts
}

fn include_targets(text: &str) -> Vec<String> {
    text.lines()
        .filter_map(|line| {
            let line = line.trim();
            let (keyword, rest) = line.split_once(|c: char| c.is_whitespace() || c == '=')?;
            keyword.eq_ignore_ascii_case("include").then(|| rest.trim_start_matches(['=', ' ', '\t']).to_string())
        })
        .flat_map(|rest| rest.split_whitespace().map(str::to_string).collect::<Vec<_>>())
        .collect()
}

fn resolve_include(home: &Path, ssh_dir: &Path, pattern: &str) -> Vec<PathBuf> {
    let path = if let Some(rest) = pattern.strip_prefix("~/") {
        home.join(rest)
    } else if pattern.starts_with('/') {
        PathBuf::from(pattern)
    } else {
        ssh_dir.join(pattern)
    };
    let Some(name) = path.file_name().and_then(|n| n.to_str()) else { return Vec::new() };
    let Some(parent) = path.parent() else { return Vec::new() };
    if !name.contains('*') {
        return vec![path];
    }
    if name.matches('*').count() != 1 || parent.to_string_lossy().contains('*') {
        return Vec::new();
    }
    let (prefix, suffix) = name.split_once('*').unwrap_or((name, ""));
    let Ok(entries) = std::fs::read_dir(parent) else { return Vec::new() };
    let mut found: Vec<PathBuf> = entries
        .flatten()
        .take(200)
        .filter(|entry| {
            let file = entry.file_name();
            let file = file.to_string_lossy();
            file.starts_with(prefix) && file.ends_with(suffix) && entry.path().is_file()
        })
        .map(|entry| entry.path())
        .collect();
    found.sort();
    found
}

fn collect_config(home: &Path, ssh_dir: &Path, path: &Path, depth: usize, hosts: &mut Vec<String>) {
    let Some(text) = read_capped(path) else { return };
    for host in parse_config_hosts(&text) {
        if !hosts.contains(&host) {
            hosts.push(host);
        }
    }
    if depth >= MAX_INCLUDE_DEPTH {
        return;
    }
    for pattern in include_targets(&text) {
        for included in resolve_include(home, ssh_dir, &pattern) {
            collect_config(home, ssh_dir, &included, depth + 1, hosts);
        }
    }
}

pub(crate) fn parse_known_hosts(text: &str) -> Vec<String> {
    let mut hosts = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with("|1|") {
            continue;
        }
        let mut fields = line.split_whitespace();
        let Some(mut first) = fields.next() else { continue };
        if first.starts_with('@') {
            if first == "@revoked" {
                continue;
            }
            let Some(next) = fields.next() else { continue };
            first = next;
        }
        for entry in first.split(',') {
            let host = match entry.strip_prefix('[').and_then(|rest| rest.split_once("]:")) {
                Some((host, _port)) => host,
                None => entry,
            };
            if entry.starts_with('|') || host.contains(['*', '?', '!']) {
                continue;
            }
            if plain_host(host) && !hosts.contains(&host.to_string()) {
                hosts.push(host.to_string());
            }
        }
    }
    hosts
}

pub(crate) fn load(home: Option<&Path>) -> Vec<Item> {
    let Some(home) = home else { return Vec::new() };
    let ssh_dir = home.join(".ssh");
    let mut hosts = Vec::new();
    collect_config(home, &ssh_dir, &ssh_dir.join("config"), 0, &mut hosts);
    let configured = hosts.len();
    if let Some(text) = read_capped(&ssh_dir.join("known_hosts")) {
        for host in parse_known_hosts(&text) {
            if !hosts.contains(&host) {
                hosts.push(host);
            }
        }
    }
    hosts
        .into_iter()
        .enumerate()
        .take(MAX_HOSTS)
        .map(|(index, host)| Item::new(&host, Kind::Host, if index < configured { "ssh config" } else { "known hosts" }))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::TestDir;

    #[test]
    fn config_hosts_skip_wildcards_negations_and_options() {
        let text = "Host *\n  ForwardAgent yes\nHost prod web-1 *.internal !bad\n  HostName 10.0.0.1\nhost=staging\nHostName not-a-host\nHost db?\nMatch host x\nHost  spaced   other  \n";
        assert_eq!(parse_config_hosts(text), ["prod", "web-1", "staging", "spaced", "other"]);
    }

    #[test]
    fn known_hosts_keep_only_plain_unhashed_names() {
        let text = "|1|abc=|def= ssh-ed25519 AAAA\ngithub.com,140.82.1.1 ssh-rsa AAAA\n[example.org]:2222 ssh-ed25519 AAAA\n*.wild.com ssh-rsa AAAA\n@cert-authority ca.example.net ssh-rsa AAAA\n@revoked old.example.net ssh-rsa AAAA\n# comment\n\n!neg.example.com ssh-rsa AAAA\n";
        assert_eq!(parse_known_hosts(text), ["github.com", "140.82.1.1", "example.org", "ca.example.net"]);
    }

    #[test]
    fn hostile_entries_are_dropped() {
        let text = "Host a;b $(x) `y` -oProxyCommand=evil ok\n";
        assert_eq!(parse_config_hosts(text), ["ok"]);
        assert!(parse_known_hosts("a;b ssh-rsa AAAA\n-oBad ssh-rsa A\n").is_empty());
    }

    #[test]
    fn load_reads_config_includes_and_known_hosts_with_sources() {
        let home = TestDir::new("ssh-load");
        let ssh = home.path().join(".ssh");
        std::fs::create_dir_all(ssh.join("conf.d")).unwrap();
        std::fs::write(ssh.join("config"), "Include conf.d/*.conf\nHost alpha\n").unwrap();
        std::fs::write(ssh.join("conf.d/team.conf"), "Host beta gamma\n").unwrap();
        std::fs::write(ssh.join("known_hosts"), "alpha ssh-rsa A\ndelta ssh-rsa A\n").unwrap();
        let items = load(Some(home.path()));
        let names: Vec<&str> = items.iter().map(|i| i.value.as_str()).collect();
        assert_eq!(names, ["alpha", "beta", "gamma", "delta"]);
        assert_eq!(items[0].detail, "ssh config");
        assert_eq!(items[3].detail, "known hosts");
        assert!(items.iter().all(|i| i.kind == Kind::Host));
    }

    #[test]
    fn missing_files_and_include_loops_are_harmless() {
        let home = TestDir::new("ssh-loop");
        assert!(load(Some(home.path())).is_empty());
        assert!(load(None).is_empty());
        let ssh = home.path().join(".ssh");
        std::fs::create_dir_all(&ssh).unwrap();
        std::fs::write(ssh.join("config"), "Include config\nHost loop\n").unwrap();
        let items = load(Some(home.path()));
        assert_eq!(items.len(), 1);
    }
}
