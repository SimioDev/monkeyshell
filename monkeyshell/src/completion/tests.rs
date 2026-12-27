use super::*;
use crate::test_support::TestDir;
use sources::git::fixtures::{run_git, temp_repo};
use std::path::Path;

fn request(line: &str, cwd: &Path) -> Request {
    Request {
        line: line.to_string(),
        cwd: cwd.to_path_buf(),
        home: None,
        env: Arc::new(HashMap::new()),
        settings: CompletionSettings::default(),
    }
}

fn run(request: &Request) -> Outcome {
    complete(request, &mut Cache::default(), Instant::now())
}

fn labels(outcome: &Outcome) -> Vec<String> {
    outcome.candidates.iter().map(|c| c.label.clone()).collect()
}

fn write(dir: &Path, rel: &str, text: &str) {
    let path = dir.join(rel);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

#[test]
fn git_checkout_offers_branches_and_tags_ranked_by_prefix() {
    let repo = temp_repo("engine-git");
    let outcome = run(&request("git checkout fe", repo.path()));
    assert_eq!(labels(&outcome)[0], "feature/login");
    assert_eq!(outcome.candidates[0].kind, Kind::Branch);
    assert_eq!(outcome.candidates[0].edit, Edit { delete: 0, text: "ature/login".to_string() });
    assert_eq!(outcome.candidates[0].positions, vec![0, 1]);
    assert_eq!(outcome.typed, "fe");

    let all = run(&request("git checkout ", repo.path()));
    let names = labels(&all);
    for want in ["main", "feature/login", "fix-typo", "v1.0"] {
        assert!(names.contains(&want.to_string()), "{want} in {names:?}");
    }
    let tag = all.candidates.iter().find(|c| c.label == "v1.0").unwrap();
    assert_eq!(tag.kind, Kind::Tag);
}

#[test]
fn git_commands_cover_the_requested_subcommands() {
    let repo = temp_repo("engine-git-cmds");
    for sub in ["checkout", "switch", "merge", "rebase", "branch", "diff", "log", "cherry-pick", "reset"] {
        let outcome = run(&request(&format!("git {sub} fi"), repo.path()));
        assert!(labels(&outcome).contains(&"fix-typo".to_string()), "{sub}");
    }
}

#[test]
fn switch_and_branch_do_not_offer_tags_but_checkout_does() {
    let repo = temp_repo("engine-git-tags");
    assert!(!labels(&run(&request("git switch v", repo.path()))).contains(&"v1.0".to_string()));
    assert!(labels(&run(&request("git checkout v", repo.path()))).contains(&"v1.0".to_string()));
}

#[test]
fn push_pull_fetch_offer_remotes_first_then_branches() {
    let repo = temp_repo("engine-git-remote");
    for sub in ["push", "pull", "fetch"] {
        let outcome = run(&request(&format!("git {sub} or"), repo.path()));
        assert_eq!(labels(&outcome), ["origin"], "{sub}");
        assert_eq!(outcome.candidates[0].kind, Kind::Remote);
    }
    let outcome = run(&request("git push origin fe", repo.path()));
    assert_eq!(labels(&outcome)[0], "feature/login");
}

#[test]
fn git_global_options_and_flags_are_skipped() {
    let repo = temp_repo("engine-git-opts");
    let outcome = run(&request("git -C . --no-pager checkout fe", repo.path()));
    assert_eq!(labels(&outcome)[0], "feature/login");
    assert!(run(&request("git checkout -b fe", repo.path())).candidates.is_empty());
    let outcome = run(&request("git commit -m x fe", repo.path()));
    assert!(outcome.candidates.iter().all(|c| matches!(c.kind, Kind::File | Kind::Directory)));
}

#[test]
fn the_git_subcommand_itself_is_left_to_the_shell() {
    let repo = temp_repo("engine-git-sub");
    assert!(run(&request("git che", repo.path())).candidates.is_empty());
    assert!(run(&request("git ", repo.path())).candidates.is_empty());
}

#[test]
fn remote_branches_are_offered_and_pull_strips_the_remote_prefix() {
    let repo = temp_repo("engine-git-remote-branches");
    run_git(repo.path(), &["update-ref", "refs/remotes/origin/release", "HEAD"]);
    let outcome = run(&request("git checkout origin/re", repo.path()));
    assert_eq!(labels(&outcome)[0], "origin/release");
    let outcome = run(&request("git pull origin re", repo.path()));
    assert_eq!(labels(&outcome)[0], "release");
}

#[test]
fn a_non_prefix_fuzzy_match_replaces_the_typed_text() {
    let repo = temp_repo("engine-git-fuzzy");
    let outcome = run(&request("git checkout ftl", repo.path()));
    let candidate = outcome.candidates.iter().find(|c| c.label == "feature/login").expect("fuzzy hit");
    assert_eq!(candidate.edit, Edit { delete: 3, text: "feature/login".to_string() });
}

#[cfg(unix)]
#[test]
fn hostile_branch_names_are_quoted_and_never_sent_raw() {
    let repo = temp_repo("engine-git-hostile");
    for name in ["x;touch-pwned", "x$(touch-pwned)", "x`id`", "x'q", "x\"d", "x&&y|z"] {
        run_git(repo.path(), &["branch", name]);
    }
    let mut outcome = run(&request("git checkout x", repo.path()));
    outcome.candidates.retain(|c| c.label.starts_with('x'));
    assert_eq!(outcome.candidates.len(), 6);
    for candidate in &outcome.candidates {
        assert_eq!(candidate.edit.delete, 0);
        assert!(candidate.edit.text.starts_with('\''), "{:?}", candidate.edit);
        assert!(candidate.edit.text.chars().all(|c| !c.is_control()));
    }
    let semicolon = outcome.candidates.iter().find(|c| c.label == "x;touch-pwned").unwrap();
    assert_eq!(semicolon.edit.text, "';touch-pwned'");
}

#[test]
fn a_branch_with_a_newline_is_never_offered() {
    let repo = temp_repo("engine-git-newline");
    let head = std::process::Command::new("git").current_dir(repo.path()).args(["rev-parse", "HEAD"]).output().unwrap();
    let head = String::from_utf8(head.stdout).unwrap().trim().to_string();
    let result = std::process::Command::new("git")
        .current_dir(repo.path())
        .args(["update-ref", "refs/heads/bad\nname", &head])
        .stderr(std::process::Stdio::null())
        .status();
    let _ = result;
    let outcome = run(&request("git checkout ba", repo.path()));
    assert!(outcome.candidates.iter().all(|c| !c.value.contains('\n')));
}

#[test]
fn nothing_is_offered_outside_a_repository() {
    let dir = TestDir::new("engine-git-none");
    assert!(run(&request("git checkout ma", dir.path())).candidates.is_empty());
}

#[test]
fn npm_pnpm_yarn_bun_offer_the_package_scripts() {
    let dir = TestDir::new("engine-npm");
    write(dir.path(), "package.json", r#"{"scripts":{"build":"tsc","test":"jest","dev":"vite"}}"#);
    for line in ["npm run b", "npm run-script b", "pnpm run b", "yarn b", "yarn run b", "bun run b", "pnpm b"] {
        let outcome = run(&request(line, dir.path()));
        assert_eq!(labels(&outcome), ["build"], "{line}");
        assert_eq!(outcome.candidates[0].kind, Kind::Script);
        assert_eq!(outcome.candidates[0].detail, "tsc");
    }
    let all = run(&request("npm run ", dir.path()));
    assert_eq!(all.candidates.len(), 3);
}

#[test]
fn npm_install_and_other_positions_do_not_get_scripts() {
    let dir = TestDir::new("engine-npm-other");
    write(dir.path(), "package.json", r#"{"scripts":{"build":"tsc"}}"#);
    assert!(run(&request("npm install b", dir.path())).candidates.iter().all(|c| c.kind != Kind::Script));
    assert!(run(&request("npm run build b", dir.path())).candidates.iter().all(|c| c.kind != Kind::Script));
    assert!(run(&request("bun b", dir.path())).candidates.iter().all(|c| c.kind != Kind::Script));
}

#[test]
fn make_and_just_offer_targets_by_parsing_only() {
    let dir = TestDir::new("engine-make");
    write(dir.path(), "Makefile", "CC=gcc\n.PHONY: build test\nbuild:\n\techo b\ntest:\n\techo t\nclean:\n");
    write(dir.path(), "justfile", "# Run it\nserve port='80':\n    true\n");
    let outcome = run(&request("make t", dir.path()));
    assert_eq!(labels(&outcome)[0], "test");
    assert_eq!(outcome.candidates[0].kind, Kind::Target);
    assert_eq!(labels(&run(&request("make ", dir.path()))).len(), 3);
    let just = run(&request("just se", dir.path()));
    assert_eq!(labels(&just), ["serve"]);
    assert_eq!(just.candidates[0].detail, "Run it");
}

#[test]
fn make_dash_c_reads_the_named_directory() {
    let dir = TestDir::new("engine-make-c");
    write(dir.path(), "sub/Makefile", "inner:\n");
    assert_eq!(labels(&run(&request("make -C sub in", dir.path()))), ["inner"]);
}

#[test]
fn make_flags_arguments_that_are_paths_complete_paths() {
    let dir = TestDir::new("engine-make-f");
    write(dir.path(), "build.mk", "");
    let outcome = run(&request("make -f bu", dir.path()));
    assert_eq!(labels(&outcome), ["build.mk"]);
}

#[test]
fn cargo_subcommands_and_targets() {
    let dir = TestDir::new("engine-cargo");
    write(dir.path(), "Cargo.toml", "[workspace]\nmembers = [\"app\", \"crates/*\"]\n");
    write(dir.path(), "app/Cargo.toml", "[package]\nname = \"app\"\nversion = \"0.1.0\"\n");
    write(dir.path(), "app/src/main.rs", "");
    write(dir.path(), "app/examples/demo.rs", "");
    write(dir.path(), "crates/core/Cargo.toml", "[package]\nname = \"core-lib\"\nversion = \"0.1.0\"\n");
    write(dir.path(), "crates/core/src/lib.rs", "");
    let sub = run(&request("cargo bu", dir.path()));
    assert_eq!(labels(&sub)[0], "build");
    assert_eq!(sub.candidates[0].kind, Kind::Subcommand);
    assert_eq!(labels(&run(&request("cargo run --bin ap", dir.path()))), ["app"]);
    assert_eq!(labels(&run(&request("cargo run --bin=ap", dir.path()))), ["app"]);
    assert_eq!(run(&request("cargo run --bin=ap", dir.path())).candidates[0].edit.text, "p");
    assert_eq!(labels(&run(&request("cargo run --example de", dir.path()))), ["demo"]);
    assert_eq!(labels(&run(&request("cargo test -p co", dir.path()))), ["core-lib"]);
    assert_eq!(labels(&run(&request("cargo build --package=ap", dir.path()))), ["app"]);
    assert!(run(&request("cargo run -- ap", dir.path())).candidates.is_empty());
    assert!(run(&request("cargo run --rel", dir.path())).candidates.is_empty());
    assert_eq!(labels(&run(&request("cargo +nightly bu", dir.path())))[0], "build");
}

#[test]
fn ssh_hosts_come_from_config_and_known_hosts() {
    let home = TestDir::new("engine-ssh");
    write(home.path(), ".ssh/config", "Host prod-1 *.wild\n  HostName 10.0.0.1\nHost staging\n");
    write(home.path(), ".ssh/known_hosts", "|1|aaa=|bbb= ssh-rsa A\ngithub.com ssh-rsa A\n");
    let mut req = request("ssh pr", home.path());
    req.home = Some(home.path().to_path_buf());
    let outcome = run(&req);
    assert_eq!(labels(&outcome), ["prod-1"]);
    assert_eq!(outcome.candidates[0].kind, Kind::Host);
    req.line = "ssh ".to_string();
    assert_eq!(labels(&run(&req)), ["prod-1", "staging", "github.com"]);
    req.line = "ssh root@gi".to_string();
    let outcome = run(&req);
    assert_eq!(labels(&outcome)[0], "github.com");
    assert_eq!(outcome.candidates[0].edit.text, "thub.com");
    req.line = "ssh prod-1 ".to_string();
    assert!(run(&req).candidates.is_empty());
    req.line = "ssh -p 22 st".to_string();
    assert_eq!(labels(&run(&req)), ["staging"]);
    req.line = "ssh -i ".to_string();
    assert!(run(&req).candidates.iter().all(|c| matches!(c.kind, Kind::File | Kind::Directory)));
}

#[test]
fn scp_and_rsync_offer_hosts_with_a_colon_and_local_files() {
    let home = TestDir::new("engine-scp");
    write(home.path(), ".ssh/config", "Host box\n");
    write(home.path(), "boxfile.txt", "");
    let mut req = request("scp bo", home.path());
    req.home = Some(home.path().to_path_buf());
    let outcome = run(&req);
    let names = labels(&outcome);
    assert!(names.contains(&"box:".to_string()), "{names:?}");
    assert!(names.contains(&"boxfile.txt".to_string()));
    let host = outcome.candidates.iter().find(|c| c.label == "box:").unwrap();
    assert_eq!(host.edit.text, "x:");
    req.line = "rsync -av box:/var/".to_string();
    assert!(run(&req).candidates.is_empty());
}

#[test]
fn kube_contexts_for_flag_subcommand_and_kubectx() {
    let home = TestDir::new("engine-kube");
    write(
        home.path(),
        ".kube/config",
        "contexts:\n- context:\n    cluster: c\n  name: mtx-pro\n- context:\n    cluster: c\n  name: mtx-pre\ncurrent-context: mtx-pre\n",
    );
    let mut req = request("kubectl --context mtx-p", home.path());
    req.home = Some(home.path().to_path_buf());
    assert_eq!(labels(&run(&req)).len(), 2);
    for line in ["kubectx mtx-pr", "kubectl config use-context mtx-pr", "kubectl --context=mtx-pr get pods --context mtx-pr"] {
        req.line = line.to_string();
        let outcome = run(&req);
        assert_eq!(outcome.candidates.len(), 2, "{line}");
        assert!(outcome.candidates.iter().all(|c| c.kind == Kind::Context));
    }
    req.line = "kubectl --context=mtx-pr".to_string();
    let outcome = run(&req);
    assert_eq!(outcome.candidates[0].edit.text, "o");
    req.line = "kubectl get po".to_string();
    assert!(run(&req).candidates.iter().all(|c| c.kind != Kind::Context));
}

#[test]
fn cd_offers_directories_only_and_other_commands_offer_files_too() {
    let dir = TestDir::new("engine-paths");
    write(dir.path(), "docs/a.md", "");
    write(dir.path(), "data.txt", "");
    let cd = run(&request("cd d", dir.path()));
    assert_eq!(labels(&cd), ["docs/"]);
    assert_eq!(cd.candidates[0].kind, Kind::Directory);
    let cat = run(&request("cat d", dir.path()));
    assert_eq!(labels(&cat).len(), 2);
    assert!(cat.candidates.iter().any(|c| c.kind == Kind::File && c.label == "data.txt"));
    let nested = run(&request("cat docs/", dir.path()));
    assert_eq!(labels(&nested), ["a.md"]);
    assert_eq!(nested.candidates[0].edit.text, "a.md");
}

#[test]
fn paths_expand_tilde_and_variables_without_changing_what_was_typed() {
    let home = TestDir::new("engine-tilde");
    write(home.path(), "projects/x/f", "");
    let mut req = request("cd ~/pro", Path::new("/"));
    req.home = Some(home.path().to_path_buf());
    let outcome = run(&req);
    assert_eq!(outcome.candidates[0].edit.text, "jects/");
    let mut env = HashMap::new();
    env.insert("H".to_string(), home.path().to_string_lossy().to_string());
    req.env = Arc::new(env);
    req.line = "ls $H/pro".to_string();
    assert_eq!(run(&req).candidates[0].edit.text, "jects/");
}

#[test]
fn file_names_with_spaces_and_quotes_are_escaped_for_the_shell() {
    let dir = TestDir::new("engine-spaces");
    write(dir.path(), "my file.txt", "");
    write(dir.path(), "it's.txt", "");
    let outcome = run(&request("cat my", dir.path()));
    assert_eq!(outcome.candidates[0].edit.text, "' file.txt'");
    let outcome = run(&request("cat it", dir.path()));
    assert_eq!(outcome.candidates[0].edit.text, "''\\''s.txt'");
    let outcome = run(&request("cat 'my", dir.path()));
    assert_eq!(outcome.candidates[0].edit.text, " file.txt'");
    let outcome = run(&request("cat my\\ f", dir.path()));
    assert_eq!(outcome.candidates[0].edit.text, "ile.txt");
}

#[cfg(unix)]
#[test]
fn a_file_name_with_a_newline_is_not_offered() {
    let dir = TestDir::new("engine-newline");
    write(dir.path(), "a\nb", "");
    write(dir.path(), "a-ok", "");
    let outcome = run(&request("cat a", dir.path()));
    assert_eq!(labels(&outcome), ["a-ok"]);
}

#[test]
fn the_command_name_itself_and_flags_are_left_to_the_shell() {
    let dir = TestDir::new("engine-shell-part");
    write(dir.path(), "f", "");
    assert!(run(&request("ca", dir.path())).candidates.is_empty());
    assert!(run(&request("", dir.path())).candidates.is_empty());
    assert!(run(&request("ls -", dir.path())).candidates.is_empty());
    assert!(run(&request("ls --al", dir.path())).candidates.is_empty());
    assert!(run(&request("echo hi | ", dir.path())).candidates.iter().all(|c| matches!(c.kind, Kind::File | Kind::Directory)));
    assert!(run(&request("echo hi | gre", dir.path())).candidates.is_empty());
}

#[test]
fn substitutions_and_dangling_escapes_are_not_completed() {
    let dir = TestDir::new("engine-subst");
    write(dir.path(), "f", "");
    assert!(run(&request("echo $(cat f", dir.path())).candidates.is_empty());
    assert!(run(&request("echo `cat f", dir.path())).candidates.is_empty());
    assert!(run(&request("cat f\\", dir.path())).candidates.is_empty());
}

#[test]
fn redirections_complete_paths() {
    let dir = TestDir::new("engine-redirect");
    write(dir.path(), "out.log", "");
    assert_eq!(labels(&run(&request("git log > ou", dir.path()))), ["out.log"]);
}

#[test]
fn wrappers_and_env_assignments_do_not_hide_the_command() {
    let repo = temp_repo("engine-wrappers");
    assert_eq!(labels(&run(&request("sudo -u root git checkout fe", repo.path())))[0], "feature/login");
    assert_eq!(labels(&run(&request("FOO=1 git checkout fe", repo.path())))[0], "feature/login");
    assert_eq!(labels(&run(&request("cd /tmp && git switch fe", repo.path())))[0], "feature/login");
}

#[test]
fn the_result_limit_is_honoured() {
    let dir = TestDir::new("engine-limit");
    for index in 0..80 {
        write(dir.path(), &format!("file{index:02}"), "");
    }
    let mut req = request("cat ", dir.path());
    req.settings.max_results = 8;
    assert_eq!(run(&req).candidates.len(), 8);
    req.settings.max_results = 50;
    assert_eq!(run(&req).candidates.len(), 50);
}

#[test]
fn disabled_sources_offer_nothing_and_do_not_fall_back() {
    let repo = temp_repo("engine-disabled");
    write(repo.path(), "package.json", r#"{"scripts":{"build":"x"}}"#);
    write(repo.path(), "Makefile", "all:\n");
    let mut req = request("git checkout fe", repo.path());
    req.settings.sources.git = false;
    assert!(run(&req).candidates.is_empty());
    req.line = "npm run b".to_string();
    req.settings.sources.npm = false;
    assert!(run(&req).candidates.is_empty());
    req.line = "make a".to_string();
    req.settings.sources.make = false;
    assert!(run(&req).candidates.is_empty());
    req.line = "cat pac".to_string();
    req.settings.sources.paths = false;
    assert!(run(&req).candidates.is_empty());
    req.settings.sources.paths = true;
    assert_eq!(labels(&run(&req)), ["package.json"]);
}

#[test]
fn an_exact_unique_match_has_nothing_to_complete() {
    let dir = TestDir::new("engine-exact");
    write(dir.path(), "only", "");
    assert!(run(&request("cat only", dir.path())).candidates.is_empty());
}

#[test]
fn matches_are_case_insensitive_and_highlight_their_letters() {
    let dir = TestDir::new("engine-case");
    write(dir.path(), "README.md", "");
    let outcome = run(&request("cat rea", dir.path()));
    assert_eq!(labels(&outcome), ["README.md"]);
    assert_eq!(outcome.candidates[0].positions, vec![0, 1, 2]);
    assert_eq!(outcome.candidates[0].edit.delete, 3);
}

#[test]
fn the_engine_reuses_the_cache_between_keystrokes() {
    let repo = temp_repo("engine-cache");
    let mut cache = Cache::default();
    let now = Instant::now();
    let first = complete(&request("git checkout f", repo.path()), &mut cache, now);
    run_git(repo.path(), &["branch", "created-later"]);
    let second = complete(&request("git checkout c", repo.path()), &mut cache, now + Duration::from_millis(500));
    assert!(!first.candidates.is_empty());
    assert!(second.candidates.iter().all(|c| c.label != "created-later"));
    let third = complete(&request("git checkout c", repo.path()), &mut cache, now + Duration::from_secs(10));
    assert!(third.candidates.iter().any(|c| c.label == "created-later"));
}

#[test]
fn hostile_and_degenerate_lines_never_panic() {
    let dir = TestDir::new("engine-hostile");
    write(dir.path(), "f", "");
    for line in [
        "git checkout '", "git checkout \"", "git \\", "ssh @", "ssh a@@b", "cargo --bin=", "kubectl --context=", "cd ~", "cd ~/", "cd $", "cd ${",
        "cat \u{0}", "日本語 ß", "git checkout \u{202e}", &"a ".repeat(5000), &"x".repeat(100_000),
    ] {
        let _ = run(&request(line, dir.path()));
    }
}

#[test]
fn every_kind_has_a_translation_key_in_both_catalogs() {
    use monkeyshell_ui::i18n::{Lang, catalog};
    for kind in Kind::ALL {
        for lang in Lang::ALL {
            assert!(catalog(lang).contains_key(kind.tag_key()), "{} missing in {}", kind.tag_key(), lang.code());
        }
    }
}
