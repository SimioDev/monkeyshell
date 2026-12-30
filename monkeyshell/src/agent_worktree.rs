use std::fmt;
use std::path::{Path, PathBuf};
use std::process::Command;

use monkeyshell_config::AgentProfile;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorktreeEntry {
    pub path: PathBuf,
    pub branch: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WorktreeError {
    NotAGitRepository,
    InvalidBranchName,
    PathExistsAndIsNotAWorktree(PathBuf),
    GitCommandFailed(String),
}

impl fmt::Display for WorktreeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            WorktreeError::NotAGitRepository => {
                write!(f, "{}", monkeyshell_ui::tr("worktree.err.not_a_repo"))
            }
            WorktreeError::InvalidBranchName => write!(f, "{}", monkeyshell_ui::tr("worktree.err.invalid_branch")),
            WorktreeError::PathExistsAndIsNotAWorktree(path) => {
                write!(f, "{}", monkeyshell_ui::tr_args("worktree.err.path_exists", &[("path", &path.display().to_string())]))
            }
            WorktreeError::GitCommandFailed(message) => {
                write!(f, "{}", monkeyshell_ui::tr_args("worktree.err.git_failed", &[("message", message)]))
            }
        }
    }
}

pub fn sanitize_branch_name(name: &str) -> Option<String> {
    let trimmed = name.trim();
    if trimmed.is_empty() || trimmed == "." || trimmed == ".." {
        return None;
    }
    if trimmed.starts_with('-') {
        return None;
    }
    if trimmed.contains("..") || trimmed.ends_with(".lock") {
        return None;
    }
    let valid_chars = trimmed
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '.');
    if !valid_chars {
        return None;
    }
    Some(trimmed.to_string())
}

pub fn repo_toplevel(start_dir: &Path) -> Option<PathBuf> {
    let output = Command::new("git")
        .arg("-C")
        .arg(start_dir)
        .arg("rev-parse")
        .arg("--show-toplevel")
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let text = String::from_utf8(output.stdout).ok()?;
    let trimmed = text.trim();
    if trimmed.is_empty() { None } else { Some(PathBuf::from(trimmed)) }
}

pub fn agent_worktrees_root(repo_root: &Path) -> PathBuf {
    repo_root.join(".monkeyshell").join("agent-worktrees")
}

fn parse_worktree_list_porcelain(text: &str) -> Vec<WorktreeEntry> {
    let mut entries = Vec::new();
    let mut path: Option<PathBuf> = None;
    let mut branch: Option<String> = None;

    let flush = |path: &mut Option<PathBuf>, branch: &mut Option<String>, entries: &mut Vec<WorktreeEntry>| {
        if let Some(path) = path.take() {
            entries.push(WorktreeEntry { path, branch: branch.take() });
        }
    };

    for line in text.lines() {
        if let Some(value) = line.strip_prefix("worktree ") {
            flush(&mut path, &mut branch, &mut entries);
            path = Some(PathBuf::from(value));
        } else if let Some(value) = line.strip_prefix("branch ") {
            branch = Some(value.strip_prefix("refs/heads/").unwrap_or(value).to_string());
        } else if line.is_empty() {
            flush(&mut path, &mut branch, &mut entries);
        }
    }
    flush(&mut path, &mut branch, &mut entries);
    entries
}

pub fn list_agent_worktrees(repo_root: &Path) -> Vec<WorktreeEntry> {
    let Ok(output) =
        Command::new("git").arg("-C").arg(repo_root).arg("worktree").arg("list").arg("--porcelain").output()
    else {
        return Vec::new();
    };
    if !output.status.success() {
        return Vec::new();
    }
    let Ok(text) = String::from_utf8(output.stdout) else {
        return Vec::new();
    };
    let root = agent_worktrees_root(repo_root);
    parse_worktree_list_porcelain(&text).into_iter().filter(|entry| entry.path.starts_with(&root)).collect()
}

fn run_worktree_add(repo_root: &Path, target: &Path, args: &[&std::ffi::OsStr]) -> std::io::Result<std::process::Output> {
    Command::new("git")
        .arg("-C")
        .arg(repo_root)
        .arg("worktree")
        .arg("add")
        .arg(target)
        .args(args)
        .output()
}

pub fn create_agent_worktree(start_dir: &Path, branch_input: &str) -> Result<WorktreeEntry, WorktreeError> {
    let branch = sanitize_branch_name(branch_input).ok_or(WorktreeError::InvalidBranchName)?;
    let repo_root = repo_toplevel(start_dir).ok_or(WorktreeError::NotAGitRepository)?;
    let target = agent_worktrees_root(&repo_root).join(&branch);

    if target.exists() {
        let already_tracked =
            list_agent_worktrees(&repo_root).into_iter().find(|entry| entry.path == target);
        return match already_tracked {
            Some(entry) => Ok(entry),
            None => Err(WorktreeError::PathExistsAndIsNotAWorktree(target)),
        };
    }

    if let Some(parent) = target.parent() {
        let _ = std::fs::create_dir_all(parent);
    }

    let branch_flag = std::ffi::OsStr::new("-b");
    let branch_arg = std::ffi::OsStr::new(branch.as_str());

    match run_worktree_add(&repo_root, &target, &[branch_flag, branch_arg]) {
        Ok(output) if output.status.success() => Ok(WorktreeEntry { path: target, branch: Some(branch) }),
        Ok(new_branch_failure) => match run_worktree_add(&repo_root, &target, &[branch_arg]) {
            Ok(output) if output.status.success() => Ok(WorktreeEntry { path: target, branch: Some(branch) }),
            Ok(existing_branch_failure) => Err(WorktreeError::GitCommandFailed(
                String::from_utf8_lossy(&existing_branch_failure.stderr).trim().to_string(),
            )),
            Err(_) => Err(WorktreeError::GitCommandFailed(
                String::from_utf8_lossy(&new_branch_failure.stderr).trim().to_string(),
            )),
        },
        Err(err) => Err(WorktreeError::GitCommandFailed(err.to_string())),
    }
}

fn shell_single_quote(value: &str) -> String {
    let mut quoted = String::with_capacity(value.len() + 2);
    quoted.push('\'');
    for ch in value.chars() {
        if ch == '\'' {
            quoted.push_str("'\\''");
        } else {
            quoted.push(ch);
        }
    }
    quoted.push('\'');
    quoted
}

fn sanitize_task_description_for_typing(text: &str) -> String {
    text.chars().map(|c| if c.is_control() { ' ' } else { c }).collect()
}

const PROMPT_MARKER: &str = "{prompt}";

fn template_token_is_plain(token: &str) -> bool {
    !token.is_empty()
        && token.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '/' | '=' | ':' | '-'))
}

pub fn launch_argv(profile: &AgentProfile) -> Vec<String> {
    if !profile.launch.is_empty() {
        return profile.launch.clone();
    }
    let program = profile.processes.first().cloned().unwrap_or_else(|| profile.id.clone());
    let mut argv = vec![program];
    if profile.initial_prompt {
        argv.push(PROMPT_MARKER.to_string());
    }
    argv
}

pub fn launch_binary(profile: &AgentProfile) -> Option<String> {
    launch_argv(profile).into_iter().next().filter(|program| !program.is_empty())
}

pub fn launch_keystrokes(profile: &AgentProfile, task_description: &str) -> Vec<u8> {
    let safe = sanitize_task_description_for_typing(task_description);
    let mut parts: Vec<String> = Vec::new();
    for token in launch_argv(profile) {
        if token.contains(PROMPT_MARKER) {
            if profile.initial_prompt {
                parts.push(shell_single_quote(&token.replace(PROMPT_MARKER, &safe)));
            }
        } else if template_token_is_plain(&token) {
            parts.push(token);
        } else {
            parts.push(shell_single_quote(&token));
        }
    }
    parts.join(" ").into_bytes()
}

#[cfg(test)]
mod tests {
    use super::*;

    struct TempRepo {
        dir: PathBuf,
    }

    impl TempRepo {
        fn new(tag: &str) -> TempRepo {
            let nanos =
                std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
            let dir = monkeyshell_platform::dirs::short_temp_dir().join(format!("monkeyshell-agent-worktree-test-{tag}-{nanos}"));
            std::fs::create_dir_all(&dir).unwrap();
            let run = |args: &[&str]| {
                let status = Command::new("git").arg("-C").arg(&dir).args(args).status().unwrap();
                assert!(status.success(), "git {args:?} failed");
            };
            run(&["init", "-q"]);
            run(&["config", "user.email", "test@monkeyshell.invalid"]);
            run(&["config", "user.name", "monkeyshell-test"]);
            std::fs::write(dir.join("f.txt"), b"hi\n").unwrap();
            run(&["add", "f.txt"]);
            run(&["commit", "-q", "-m", "init"]);
            TempRepo { dir }
        }

        fn path(&self) -> &Path {
            &self.dir
        }
    }

    impl Drop for TempRepo {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }

    #[test]
    fn sanitize_branch_name_rejects_empty_and_dot_names() {
        assert_eq!(sanitize_branch_name(""), None);
        assert_eq!(sanitize_branch_name("   "), None);
        assert_eq!(sanitize_branch_name("."), None);
        assert_eq!(sanitize_branch_name(".."), None);
    }

    #[test]
    fn sanitize_branch_name_rejects_path_traversal_and_separators() {
        assert_eq!(sanitize_branch_name("../../etc/passwd"), None);
        assert_eq!(sanitize_branch_name("feature/foo"), None);
        assert_eq!(sanitize_branch_name("a\\b"), None);
    }

    #[test]
    fn sanitize_branch_name_rejects_a_leading_dash_to_avoid_flag_injection() {
        assert_eq!(sanitize_branch_name("-b"), None);
        assert_eq!(sanitize_branch_name("--force"), None);
    }

    #[test]
    fn sanitize_branch_name_rejects_control_characters_and_odd_suffixes() {
        assert_eq!(sanitize_branch_name("name\0"), None);
        assert_eq!(sanitize_branch_name("name.lock"), None);
    }

    #[test]
    fn sanitize_branch_name_accepts_a_normal_task_name() {
        assert_eq!(sanitize_branch_name("  fix-login-bug  "), Some("fix-login-bug".to_string()));
        assert_eq!(sanitize_branch_name("RAD_12345"), Some("RAD_12345".to_string()));
    }

    #[test]
    fn repo_toplevel_on_a_real_repo_finds_its_root() {
        let repo = TempRepo::new("toplevel");
        let found = repo_toplevel(repo.path()).expect("expected a git repository to be found");
        let canonical_expected = std::fs::canonicalize(repo.path()).unwrap();
        let canonical_found = std::fs::canonicalize(&found).unwrap();
        assert_eq!(canonical_found, canonical_expected);
    }

    #[test]
    fn repo_toplevel_on_a_plain_directory_returns_none_instead_of_failing() {
        let dir = monkeyshell_platform::dirs::short_temp_dir().join(format!("monkeyshell-not-a-repo-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        assert_eq!(repo_toplevel(&dir), None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn create_agent_worktree_rejects_an_invalid_branch_name_without_touching_git() {
        let repo = TempRepo::new("invalid-branch");
        let result = create_agent_worktree(repo.path(), "../escape");
        assert_eq!(result, Err(WorktreeError::InvalidBranchName));
    }

    #[test]
    fn create_agent_worktree_fails_clearly_outside_a_git_repository() {
        let dir = monkeyshell_platform::dirs::short_temp_dir().join(format!("monkeyshell-no-repo-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let result = create_agent_worktree(&dir, "my-task");
        assert_eq!(result, Err(WorktreeError::NotAGitRepository));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn create_agent_worktree_creates_a_real_worktree_with_a_new_branch() {
        let repo = TempRepo::new("create");
        let entry = create_agent_worktree(repo.path(), "my-new-task").expect("worktree creation should succeed");
        assert!(entry.path.is_dir());
        assert_eq!(entry.branch.as_deref(), Some("my-new-task"));
        assert!(entry.path.join("f.txt").is_file());

        let listed = list_agent_worktrees(&repo_toplevel(repo.path()).unwrap());
        assert!(listed.iter().any(|w| w.path == entry.path));
    }

    #[test]
    fn create_agent_worktree_called_twice_with_the_same_branch_reuses_the_existing_worktree() {
        let repo = TempRepo::new("reuse");
        let first = create_agent_worktree(repo.path(), "same-task").expect("first creation should succeed");
        let second = create_agent_worktree(repo.path(), "same-task").expect("second call should reuse, not fail");
        assert_eq!(first.path, second.path);
    }

    #[test]
    fn create_agent_worktree_reports_a_conflict_when_the_path_exists_but_is_not_a_worktree() {
        let repo = TempRepo::new("conflict");
        let target = agent_worktrees_root(&repo_toplevel(repo.path()).unwrap()).join("taken");
        std::fs::create_dir_all(&target).unwrap();
        std::fs::write(target.join("not-a-worktree.txt"), b"hi").unwrap();

        let result = create_agent_worktree(repo.path(), "taken");
        assert_eq!(result, Err(WorktreeError::PathExistsAndIsNotAWorktree(target)));
    }

    #[test]
    fn list_agent_worktrees_on_a_repo_with_none_created_yet_is_empty() {
        let repo = TempRepo::new("empty-list");
        assert_eq!(list_agent_worktrees(repo.path()), Vec::new());
    }

    #[test]
    fn list_agent_worktrees_never_includes_the_main_worktree_itself() {
        let repo = TempRepo::new("excludes-main");
        create_agent_worktree(repo.path(), "a-task").unwrap();
        let listed = list_agent_worktrees(repo.path());
        let canonical_repo = std::fs::canonicalize(repo.path()).unwrap();
        assert!(!listed.iter().any(|w| w.path == canonical_repo));
    }

    #[test]
    fn shell_single_quote_escapes_embedded_single_quotes() {
        assert_eq!(shell_single_quote("it's here"), "'it'\\''s here'");
    }

    fn profile(id: &str) -> AgentProfile {
        monkeyshell_config::default_known_agents().into_iter().find(|p| p.id == id).unwrap()
    }

    #[test]
    fn launch_keystrokes_for_claude_wraps_the_task_description_in_single_quotes() {
        let bytes = launch_keystrokes(&profile("claude"), "fix the login bug");
        assert_eq!(String::from_utf8(bytes).unwrap(), "claude 'fix the login bug'");
    }

    #[test]
    fn launch_keystrokes_for_claude_never_lets_a_quote_break_out_of_the_argument() {
        let bytes = launch_keystrokes(&profile("claude"), "say 'hi' then `whoami`");
        let text = String::from_utf8(bytes).unwrap();
        assert_eq!(text, "claude 'say '\\''hi'\\'' then `whoami`'");
    }

    #[test]
    fn launch_keystrokes_for_claude_strips_embedded_control_characters_so_newlines_cannot_submit_early() {
        let bytes = launch_keystrokes(&profile("claude"), "line one\nrm -rf /\r\ttab");
        let text = String::from_utf8(bytes).unwrap();
        assert!(!text.contains('\n'));
        assert!(!text.contains('\r'));
        assert!(!text.contains('\t'));
    }

    #[test]
    fn launch_keystrokes_for_claude_never_includes_a_trailing_newline_so_the_user_must_confirm() {
        let bytes = launch_keystrokes(&profile("claude"), "do the thing");
        assert!(!bytes.ends_with(b"\n"));
    }

    #[test]
    fn launch_keystrokes_keeps_flags_and_quotes_only_the_prompt() {
        let text = String::from_utf8(launch_keystrokes(&profile("opencode"), "fix it")).unwrap();
        assert_eq!(text, "opencode --prompt 'fix it'");
        let text = String::from_utf8(launch_keystrokes(&profile("gemini"), "a")).unwrap();
        assert_eq!(text, "gemini -i 'a'");
    }

    #[test]
    fn launch_keystrokes_quotes_template_tokens_with_unsafe_characters() {
        let mut custom = profile("claude");
        custom.launch = vec!["my agent".to_string(), "--x=$HOME".to_string(), "a/b_c.d=e:f-g".to_string(), "{prompt}".to_string()];
        let text = String::from_utf8(launch_keystrokes(&custom, "t")).unwrap();
        assert_eq!(text, "'my agent' '--x=$HOME' a/b_c.d=e:f-g 't'");
    }

    #[test]
    fn launch_keystrokes_embeds_the_prompt_inside_a_larger_token_and_still_quotes_it() {
        let mut custom = profile("claude");
        custom.launch = vec!["agent".to_string(), "--prompt={prompt}".to_string()];
        let text = String::from_utf8(launch_keystrokes(&custom, "it's; rm -rf /")).unwrap();
        assert_eq!(text, "agent '--prompt=it'\\''s; rm -rf /'");
    }

    #[test]
    fn launch_keystrokes_without_initial_prompt_types_only_the_command() {
        for id in ["amp", "aider", "goose", "cursor"] {
            let text = String::from_utf8(launch_keystrokes(&profile(id), "ignored task")).unwrap();
            assert!(!text.contains("ignored"), "{id}");
            assert!(!text.contains(' '), "{id}");
        }
        let mut forced = profile("claude");
        forced.initial_prompt = false;
        assert_eq!(String::from_utf8(launch_keystrokes(&forced, "x")).unwrap(), "claude");
    }

    #[test]
    fn launch_keystrokes_falls_back_to_the_process_name_when_launch_is_empty() {
        let mut custom = profile("claude");
        custom.launch.clear();
        custom.processes = vec!["mine".to_string()];
        assert_eq!(String::from_utf8(launch_keystrokes(&custom, "t")).unwrap(), "mine 't'");
        custom.initial_prompt = false;
        assert_eq!(String::from_utf8(launch_keystrokes(&custom, "t")).unwrap(), "mine");
        custom.processes.clear();
        custom.id = "ident".to_string();
        assert_eq!(launch_binary(&custom).as_deref(), Some("ident"));
    }
}
