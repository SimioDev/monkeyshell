use std::path::Path;

use super::super::proc::{self, SUBPROCESS_MAX_BYTES, SUBPROCESS_TIMEOUT};
use super::super::{Item, Kind};

const REF_CAP: usize = 1000;

fn git(cwd: &Path, args: &[&str]) -> Option<Vec<u8>> {
    let mut argv = vec!["git", "--no-pager", "--no-optional-locks", "-c", "core.fsmonitor=false"];
    argv.extend_from_slice(args);
    proc::run(
        &argv,
        cwd,
        &[("GIT_OPTIONAL_LOCKS", "0"), ("GIT_TERMINAL_PROMPT", "0"), ("LC_ALL", "C")],
        &["GIT_DIR", "GIT_WORK_TREE", "GIT_INDEX_FILE", "GIT_COMMON_DIR"],
        SUBPROCESS_TIMEOUT,
        SUBPROCESS_MAX_BYTES,
    )
    .ok()
}

pub(crate) fn parse_refs(output: &str) -> Vec<Item> {
    let mut items = Vec::new();
    for line in output.lines() {
        let mut fields = line.splitn(3, '\t');
        let (Some(name), date, head) = (fields.next(), fields.next().unwrap_or(""), fields.next().unwrap_or("")) else {
            continue;
        };
        let current = head.trim() == "*";
        let detail = if current { "current".to_string() } else { date.trim().to_string() };
        if let Some(branch) = name.strip_prefix("refs/heads/") {
            items.push(Item::new(branch, Kind::Branch, &detail));
        } else if let Some(tag) = name.strip_prefix("refs/tags/") {
            items.push(Item::new(tag, Kind::Tag, &detail));
        } else if let Some(remote_branch) = name.strip_prefix("refs/remotes/") {
            if remote_branch.ends_with("/HEAD") || !remote_branch.contains('/') {
                continue;
            }
            items.push(Item::new(remote_branch, Kind::RemoteBranch, &detail));
        }
        if items.len() >= REF_CAP {
            break;
        }
    }
    items
}

pub(crate) fn parse_remotes(output: &str) -> Vec<Item> {
    output
        .lines()
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .take(64)
        .map(|name| Item::new(name, Kind::Remote, ""))
        .collect()
}

pub(crate) fn load(cwd: &Path) -> Vec<Item> {
    let refs = git(
        cwd,
        &[
            "for-each-ref",
            "--count=1000",
            "--sort=-committerdate",
            "--format=%(refname)%09%(committerdate:relative)%09%(HEAD)",
            "refs/heads",
            "refs/tags",
            "refs/remotes",
        ],
    );
    let Some(refs) = refs else { return Vec::new() };
    let mut items = parse_refs(&String::from_utf8_lossy(&refs));
    if let Some(remotes) = git(cwd, &["remote"]) {
        items.extend(parse_remotes(&String::from_utf8_lossy(&remotes)));
    }
    items
}

#[cfg(test)]
pub(crate) mod fixtures {
    use crate::test_support::TestDir;
    use std::path::Path;
    use std::process::Command;

    pub(crate) fn run_git(dir: &Path, args: &[&str]) {
        let status = Command::new("git")
            .current_dir(dir)
            .args(["-c", "user.name=t", "-c", "user.email=t@example.com", "-c", "commit.gpgsign=false"])
            .args(args)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .status()
            .unwrap();
        assert!(status.success(), "git {args:?}");
    }

    pub(crate) fn temp_repo(tag: &str) -> TestDir {
        let dir = TestDir::new(tag);
        run_git(dir.path(), &["init", "-q", "-b", "main"]);
        run_git(dir.path(), &["commit", "-q", "--allow-empty", "-m", "first"]);
        run_git(dir.path(), &["branch", "feature/login"]);
        run_git(dir.path(), &["branch", "fix-typo"]);
        run_git(dir.path(), &["tag", "v1.0"]);
        run_git(dir.path(), &["remote", "add", "origin", "https://example.invalid/x.git"]);
        dir
    }
}

#[cfg(test)]
mod tests {
    use super::fixtures::{run_git, temp_repo};
    use super::*;
    use crate::test_support::TestDir;

    fn names(items: &[Item], kind: Kind) -> Vec<String> {
        items.iter().filter(|item| item.kind == kind).map(|item| item.value.clone()).collect()
    }

    #[test]
    fn parses_branches_tags_remote_branches_and_skips_remote_head() {
        let text = "refs/heads/main\t2 days ago\t*\nrefs/heads/dev\t3 days ago\t \nrefs/tags/v1\t1 week ago\t \nrefs/remotes/origin/HEAD\tx\t \nrefs/remotes/origin/main\t3 days ago\t \nrefs/remotes/origin\tweird\t \nrefs/stash\tx\t \n";
        let items = parse_refs(text);
        assert_eq!(names(&items, Kind::Branch), ["main", "dev"]);
        assert_eq!(items[0].detail, "current");
        assert_eq!(names(&items, Kind::Tag), ["v1"]);
        assert_eq!(names(&items, Kind::RemoteBranch), ["origin/main"]);
    }

    #[test]
    fn parses_remotes() {
        let items = parse_remotes("origin\nupstream\n\n");
        assert_eq!(names(&items, Kind::Remote), ["origin", "upstream"]);
    }

    #[test]
    fn lists_the_refs_of_a_real_repository() {
        let repo = temp_repo("git-refs");
        let items = load(repo.path());
        let branches = names(&items, Kind::Branch);
        assert!(branches.contains(&"main".to_string()), "{branches:?}");
        assert!(branches.contains(&"feature/login".to_string()));
        assert!(branches.contains(&"fix-typo".to_string()));
        assert_eq!(names(&items, Kind::Tag), ["v1.0"]);
        assert_eq!(names(&items, Kind::Remote), ["origin"]);
        let main = items.iter().find(|item| item.value == "main").unwrap();
        assert_eq!(main.detail, "current");
    }

    #[test]
    fn a_directory_that_is_not_a_repository_yields_nothing() {
        let dir = TestDir::new("git-none");
        assert!(load(dir.path()).is_empty());
        assert!(load(Path::new("/nonexistent/x-dir")).is_empty());
    }

    #[test]
    fn hostile_branch_names_come_back_verbatim() {
        let repo = temp_repo("git-hostile");
        for name in ["a;touch-pwn", "x$(id)y", "q'uote"] {
            run_git(repo.path(), &["branch", name]);
        }
        let items = load(repo.path());
        let branches = names(&items, Kind::Branch);
        for name in ["a;touch-pwn", "x$(id)y", "q'uote"] {
            assert!(branches.contains(&name.to_string()), "{name}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn the_repository_cannot_run_its_fsmonitor_hook() {
        let repo = temp_repo("git-fsmonitor");
        let marker = repo.path().join("ran-hook");
        let hook = repo.path().join("hook.sh");
        std::fs::write(&hook, format!("#!/bin/sh\ntouch {}\n", marker.display())).unwrap();
        #[cfg(unix)]
        #[cfg(unix)]
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&hook, std::fs::Permissions::from_mode(0o755)).unwrap();
        run_git(repo.path(), &["config", "core.fsmonitor", hook.to_str().unwrap()]);
        let items = load(repo.path());
        assert!(!items.is_empty());
        assert!(!marker.exists());
    }
}
