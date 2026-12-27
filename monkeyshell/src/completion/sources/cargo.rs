use std::path::{Path, PathBuf};

use super::super::{Item, Kind};
use super::npm::{find_up, read_capped};

pub(crate) const SUBCOMMANDS: [(&str, &str); 36] = [
    ("add", "add dependencies"),
    ("bench", "run the benchmarks"),
    ("build", "compile the package"),
    ("check", "analyze without building"),
    ("clean", "remove the target directory"),
    ("clippy", "run the linter"),
    ("doc", "build the documentation"),
    ("fetch", "fetch dependencies"),
    ("fix", "apply compiler suggestions"),
    ("fmt", "format the code"),
    ("generate-lockfile", "generate Cargo.lock"),
    ("init", "create a package in this directory"),
    ("install", "install a binary"),
    ("locate-project", "print the Cargo.toml path"),
    ("login", "save a registry token"),
    ("logout", "remove a registry token"),
    ("metadata", "print package metadata"),
    ("new", "create a new package"),
    ("owner", "manage crate owners"),
    ("package", "assemble the package"),
    ("pkgid", "print a package id"),
    ("publish", "upload to the registry"),
    ("remove", "remove dependencies"),
    ("report", "show saved reports"),
    ("run", "run a binary or example"),
    ("rustc", "compile with extra rustc flags"),
    ("rustdoc", "build docs with extra flags"),
    ("search", "search the registry"),
    ("test", "run the tests"),
    ("tree", "show the dependency tree"),
    ("uninstall", "remove an installed binary"),
    ("update", "update Cargo.lock"),
    ("vendor", "vendor the dependencies"),
    ("verify-project", "check the manifest"),
    ("version", "show the cargo version"),
    ("yank", "remove a version from the index"),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TargetFlag {
    Bin,
    Example,
    Package,
    Test,
    Bench,
}

impl TargetFlag {
    pub(crate) fn from_flag(flag: &str) -> Option<TargetFlag> {
        match flag {
            "--bin" => Some(TargetFlag::Bin),
            "--example" => Some(TargetFlag::Example),
            "--package" | "-p" => Some(TargetFlag::Package),
            "--test" => Some(TargetFlag::Test),
            "--bench" => Some(TargetFlag::Bench),
            _ => None,
        }
    }
}

pub(crate) fn subcommands() -> Vec<Item> {
    SUBCOMMANDS.iter().map(|(name, about)| Item::new(name, Kind::Subcommand, about)).collect()
}

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(crate) struct PackageTargets {
    pub(crate) name: String,
    pub(crate) bins: Vec<String>,
    pub(crate) examples: Vec<String>,
    pub(crate) tests: Vec<String>,
    pub(crate) benches: Vec<String>,
}

const MAX_MEMBERS: usize = 200;
const MAX_FILES_PER_DIR: usize = 500;

fn file_stems(dir: &Path) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(dir) else { return Vec::new() };
    let mut names = Vec::new();
    for entry in entries.flatten().take(MAX_FILES_PER_DIR) {
        let path = entry.path();
        let Some(name) = path.file_name().and_then(|n| n.to_str()).map(str::to_string) else { continue };
        if path.is_dir() {
            if path.join("main.rs").is_file() {
                names.push(name);
            }
        } else if let Some(stem) = name.strip_suffix(".rs") {
            names.push(stem.to_string());
        }
    }
    names.sort();
    names
}

fn named_entries(table: &toml::Table, key: &str) -> Vec<String> {
    table
        .get(key)
        .and_then(|value| value.as_array())
        .map(|array| {
            array
                .iter()
                .filter_map(|entry| entry.get("name").and_then(|name| name.as_str()))
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default()
}

fn push_unique(list: &mut Vec<String>, names: Vec<String>) {
    for name in names {
        if !name.is_empty() && !list.contains(&name) {
            list.push(name);
        }
    }
}

pub(crate) fn package_targets(manifest_dir: &Path, table: &toml::Table) -> Option<PackageTargets> {
    let name = table.get("package")?.get("name")?.as_str()?.to_string();
    let mut targets = PackageTargets { name: name.clone(), ..PackageTargets::default() };
    push_unique(&mut targets.bins, named_entries(table, "bin"));
    if manifest_dir.join("src/main.rs").is_file() {
        push_unique(&mut targets.bins, vec![name]);
    }
    push_unique(&mut targets.bins, file_stems(&manifest_dir.join("src/bin")));
    push_unique(&mut targets.examples, named_entries(table, "example"));
    push_unique(&mut targets.examples, file_stems(&manifest_dir.join("examples")));
    push_unique(&mut targets.tests, named_entries(table, "test"));
    push_unique(&mut targets.tests, file_stems(&manifest_dir.join("tests")));
    push_unique(&mut targets.benches, named_entries(table, "bench"));
    push_unique(&mut targets.benches, file_stems(&manifest_dir.join("benches")));
    Some(targets)
}

fn expand_member(root: &Path, pattern: &str) -> Vec<PathBuf> {
    if pattern.contains("..") || pattern.starts_with('/') {
        return Vec::new();
    }
    match pattern.split_once('*') {
        None => vec![root.join(pattern)],
        Some((prefix, suffix)) if !suffix.contains('*') && !prefix.contains('*') => {
            let (parent, name_prefix) = match prefix.rsplit_once('/') {
                Some((parent, name_prefix)) => (root.join(parent), name_prefix),
                None => (root.to_path_buf(), prefix),
            };
            let Ok(entries) = std::fs::read_dir(parent) else { return Vec::new() };
            let mut found: Vec<PathBuf> = entries
                .flatten()
                .take(MAX_MEMBERS * 4)
                .filter(|entry| {
                    let name = entry.file_name();
                    let name = name.to_string_lossy();
                    name.starts_with(name_prefix) && name.ends_with(suffix) && entry.path().is_dir()
                })
                .map(|entry| entry.path())
                .collect();
            found.sort();
            found
        }
        Some(_) => Vec::new(),
    }
}

fn read_manifest(dir: &Path) -> Option<toml::Table> {
    read_capped(&dir.join("Cargo.toml"))?.parse::<toml::Table>().ok()
}

pub(crate) fn workspace_packages(cwd: &Path) -> Vec<PackageTargets> {
    let Some(nearest) = find_up(cwd, &["Cargo.toml"]) else { return Vec::new() };
    let Some(nearest_dir) = nearest.parent() else { return Vec::new() };
    let mut root_dir = nearest_dir.to_path_buf();
    let mut root_table = read_manifest(nearest_dir);
    if root_table.as_ref().is_none_or(|table| !table.contains_key("workspace"))
        && let Some(ancestor) = nearest_dir.parent().and_then(|parent| find_up(parent, &["Cargo.toml"]))
        && let Some(ancestor_dir) = ancestor.parent()
        && let Some(table) = read_manifest(ancestor_dir)
        && table.contains_key("workspace")
    {
        root_dir = ancestor_dir.to_path_buf();
        root_table = Some(table);
    }
    let Some(root_table) = root_table else { return Vec::new() };
    let mut packages = Vec::new();
    if let Some(package) = package_targets(&root_dir, &root_table) {
        packages.push(package);
    }
    let members: Vec<String> = root_table
        .get("workspace")
        .and_then(|workspace| workspace.get("members"))
        .and_then(|members| members.as_array())
        .map(|members| members.iter().filter_map(|m| m.as_str().map(str::to_string)).collect())
        .unwrap_or_default();
    let mut seen = 0;
    for pattern in members {
        for dir in expand_member(&root_dir, &pattern) {
            seen += 1;
            if seen > MAX_MEMBERS {
                return packages;
            }
            if let Some(table) = read_manifest(&dir)
                && let Some(package) = package_targets(&dir, &table)
                && !packages.iter().any(|existing| existing.name == package.name)
            {
                packages.push(package);
            }
        }
    }
    packages
}

pub(crate) fn load_targets(cwd: &Path, flag: TargetFlag) -> Vec<Item> {
    let packages = workspace_packages(cwd);
    let several = packages.len() > 1;
    let mut items = Vec::new();
    for package in &packages {
        let detail = if several { package.name.as_str() } else { "" };
        let names: &[String] = match flag {
            TargetFlag::Bin => &package.bins,
            TargetFlag::Example => &package.examples,
            TargetFlag::Test => &package.tests,
            TargetFlag::Bench => &package.benches,
            TargetFlag::Package => {
                items.push(Item::new(&package.name, Kind::Target, ""));
                continue;
            }
        };
        for name in names {
            if !items.iter().any(|item: &Item| item.value == *name) {
                items.push(Item::new(name, Kind::Target, detail));
            }
        }
    }
    items
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::TestDir;

    fn write(dir: &Path, rel: &str, text: &str) {
        let path = dir.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    fn values(items: &[Item]) -> Vec<String> {
        items.iter().map(|i| i.value.clone()).collect()
    }

    fn workspace(tag: &str) -> TestDir {
        let dir = TestDir::new(tag);
        write(dir.path(), "Cargo.toml", "[workspace]\nmembers = [\"app\", \"crates/*\"]\n");
        write(dir.path(), "app/Cargo.toml", "[package]\nname = \"app\"\nversion = \"0.1.0\"\n\n[[bin]]\nname = \"app-cli\"\npath = \"src/cli.rs\"\n");
        write(dir.path(), "app/src/main.rs", "fn main() {}\n");
        write(dir.path(), "app/src/bin/extra.rs", "fn main() {}\n");
        write(dir.path(), "app/examples/demo.rs", "fn main() {}\n");
        write(dir.path(), "app/examples/multi/main.rs", "fn main() {}\n");
        write(dir.path(), "app/tests/it.rs", "");
        write(dir.path(), "crates/lib/Cargo.toml", "[package]\nname = \"lib-core\"\nversion = \"0.1.0\"\n\n[[bench]]\nname = \"speed\"\nharness = false\n");
        write(dir.path(), "crates/lib/src/lib.rs", "");
        write(dir.path(), "crates/tool/Cargo.toml", "[package]\nname = \"tool\"\nversion = \"0.1.0\"\n");
        write(dir.path(), "crates/tool/src/main.rs", "fn main() {}\n");
        dir
    }

    #[test]
    fn the_subcommand_list_is_sorted_and_has_the_common_ones() {
        let names: Vec<&str> = SUBCOMMANDS.iter().map(|(name, _)| *name).collect();
        let mut sorted = names.clone();
        sorted.sort();
        assert_eq!(names, sorted);
        for want in ["build", "run", "test", "clippy", "check", "add"] {
            assert!(names.contains(&want));
        }
        assert!(subcommands().iter().all(|i| i.kind == Kind::Subcommand));
    }

    #[test]
    fn flags_map_to_target_kinds() {
        assert_eq!(TargetFlag::from_flag("--bin"), Some(TargetFlag::Bin));
        assert_eq!(TargetFlag::from_flag("-p"), Some(TargetFlag::Package));
        assert_eq!(TargetFlag::from_flag("--package"), Some(TargetFlag::Package));
        assert_eq!(TargetFlag::from_flag("--release"), None);
    }

    #[test]
    fn a_workspace_lists_every_member_package_and_their_targets() {
        let dir = workspace("cargo-ws");
        let packages = values(&load_targets(dir.path(), TargetFlag::Package));
        assert_eq!(packages, ["app", "lib-core", "tool"]);
        let bins = values(&load_targets(dir.path(), TargetFlag::Bin));
        assert_eq!(bins, ["app-cli", "app", "extra", "tool"]);
        assert_eq!(values(&load_targets(dir.path(), TargetFlag::Example)), ["demo", "multi"]);
        assert_eq!(values(&load_targets(dir.path(), TargetFlag::Test)), ["it"]);
        assert_eq!(values(&load_targets(dir.path(), TargetFlag::Bench)), ["speed"]);
    }

    #[test]
    fn running_from_inside_a_member_still_sees_the_whole_workspace() {
        let dir = workspace("cargo-inside");
        let inside = dir.path().join("crates/tool/src");
        let packages = values(&load_targets(&inside, TargetFlag::Package));
        assert_eq!(packages, ["app", "lib-core", "tool"]);
    }

    #[test]
    fn a_single_package_has_no_package_detail() {
        let dir = TestDir::new("cargo-single");
        write(dir.path(), "Cargo.toml", "[package]\nname = \"solo\"\nversion = \"0.1.0\"\n");
        write(dir.path(), "src/main.rs", "fn main() {}\n");
        let items = load_targets(dir.path(), TargetFlag::Bin);
        assert_eq!(values(&items), ["solo"]);
        assert_eq!(items[0].detail, "");
    }

    #[test]
    fn workspace_members_that_escape_the_root_are_ignored() {
        let dir = TestDir::new("cargo-escape");
        write(dir.path(), "Cargo.toml", "[workspace]\nmembers = [\"../outside\", \"/etc\", \"a/*/*\"]\n");
        assert!(load_targets(dir.path(), TargetFlag::Package).is_empty());
    }

    #[test]
    fn broken_manifests_never_panic() {
        let dir = TestDir::new("cargo-broken");
        for text in ["", "[", "package = 3", "[package]\nname = 5", "[workspace]\nmembers = 4", "\u{0}"] {
            write(dir.path(), "Cargo.toml", text);
            let _ = load_targets(dir.path(), TargetFlag::Bin);
            let _ = load_targets(dir.path(), TargetFlag::Package);
        }
    }

    #[test]
    fn no_manifest_gives_nothing() {
        let dir = TestDir::new("cargo-none");
        let nested = dir.path().join("x");
        std::fs::create_dir_all(&nested).unwrap();
        let items = load_targets(&nested, TargetFlag::Bin);
        assert!(items.iter().all(|i| i.kind == Kind::Target));
    }
}
