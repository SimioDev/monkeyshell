mod cache;
mod escape;
mod pane_cwd;
mod proc;
mod sources;
mod tokens;

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use monkeyshell_config::CompletionSettings;

pub(crate) use cache::Cache;
use cache::SourceKey;
pub(crate) use escape::{Edit, bytes_to_send};
pub(crate) use pane_cwd::pane_cwd;
use sources::cargo::{self, TargetFlag};
use sources::{git, kube, make, npm, paths, ssh};
use tokens::{Tokens, Word, tokenize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(crate) enum Kind {
    Branch,
    RemoteBranch,
    Tag,
    Remote,
    Script,
    Target,
    Subcommand,
    Host,
    Context,
    Directory,
    File,
}

impl Kind {
    pub(crate) fn tag_key(self) -> &'static str {
        match self {
            Kind::Branch | Kind::RemoteBranch => "completion.kind.branch",
            Kind::Tag => "completion.kind.tag",
            Kind::Remote => "completion.kind.remote",
            Kind::Script => "completion.kind.script",
            Kind::Target => "completion.kind.target",
            Kind::Subcommand => "completion.kind.command",
            Kind::Host => "completion.kind.host",
            Kind::Context => "completion.kind.context",
            Kind::Directory => "completion.kind.directory",
            Kind::File => "completion.kind.file",
        }
    }

    #[cfg(test)]
    pub(crate) const ALL: [Kind; 11] = [
        Kind::Branch,
        Kind::RemoteBranch,
        Kind::Tag,
        Kind::Remote,
        Kind::Script,
        Kind::Target,
        Kind::Subcommand,
        Kind::Host,
        Kind::Context,
        Kind::Directory,
        Kind::File,
    ];
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Item {
    pub(crate) value: String,
    pub(crate) kind: Kind,
    pub(crate) detail: String,
}

impl Item {
    pub(crate) fn new(value: &str, kind: Kind, detail: &str) -> Item {
        Item { value: value.to_string(), kind, detail: detail.to_string() }
    }
}

#[derive(Debug, Clone)]
pub(crate) struct Request {
    pub(crate) line: String,
    pub(crate) cwd: PathBuf,
    pub(crate) home: Option<PathBuf>,
    pub(crate) env: Arc<HashMap<String, String>>,
    pub(crate) settings: CompletionSettings,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Candidate {
    pub(crate) label: String,
    pub(crate) detail: String,
    pub(crate) kind: Kind,
    pub(crate) positions: Vec<usize>,
    pub(crate) edit: Edit,
    pub(crate) value: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Outcome {
    pub(crate) candidates: Vec<Candidate>,
    pub(crate) typed: String,
}

struct Group {
    prefix: String,
    suffix: &'static str,
    query: String,
    items: Vec<Item>,
}

enum Decision {
    Nothing,
    Groups(Vec<Group>),
    Paths { dirs_only: bool },
}

const GIT_TTL: Duration = Duration::from_secs(3);
const FILE_TTL: Duration = Duration::from_secs(2);
const SLOW_TTL: Duration = Duration::from_secs(10);
const PREFIX_BONUS: i32 = 1000;

const GIT_REF_COMMANDS: [&str; 12] =
    ["checkout", "switch", "merge", "rebase", "branch", "diff", "log", "cherry-pick", "reset", "show", "revert", "tag"];
const GIT_REMOTE_COMMANDS: [&str; 3] = ["push", "pull", "fetch"];
const SSH_VALUE_OPTIONS: &str = "bcDEeFIiJLlmOopQRSWw";

fn program_name(word: &str) -> &str {
    Path::new(word).file_name().and_then(|name| name.to_str()).unwrap_or(word)
}

fn positional<'a>(args: &'a [Word], options_with_value: &str) -> Vec<&'a Word> {
    let mut found = Vec::new();
    let mut index = 0;
    while index < args.len() {
        let value = args[index].value.as_str();
        if value == "--" {
            index += 1;
            continue;
        }
        if value.starts_with('-') && value.len() > 1 {
            let takes_value = value.len() == 2
                && value.chars().nth(1).is_some_and(|flag| options_with_value.contains(flag));
            index += if takes_value { 2 } else { 1 };
            continue;
        }
        found.push(&args[index]);
        index += 1;
    }
    found
}

fn previous_word(tokens: &Tokens) -> Option<&str> {
    tokens.words.last().map(|word| word.value.as_str())
}

fn group_of(items: Vec<Item>, prefix: &str, query: &str) -> Group {
    Group { prefix: prefix.to_string(), suffix: "", query: query.to_string(), items }
}

fn load_git(request: &Request, cache: &mut Cache, now: Instant) -> Arc<Vec<Item>> {
    cache.get_or_load(SourceKey::Git, request.cwd.clone(), GIT_TTL, now, || git::load(&request.cwd))
}

fn git_decision(request: &Request, tokens: &Tokens, args: &[Word], cache: &mut Cache, now: Instant) -> Decision {
    let current = tokens.current.value.as_str();
    let mut index = 0;
    while let Some(word) = args.get(index) {
        let value = word.value.as_str();
        if !value.starts_with('-') {
            break;
        }
        index += if matches!(value, "-C" | "-c" | "--git-dir" | "--work-tree" | "--namespace") { 2 } else { 1 };
    }
    let Some(sub) = args.get(index).map(|word| word.value.as_str()) else {
        return Decision::Nothing;
    };
    let rest = &args[index + 1..];
    if current.starts_with('-') {
        return Decision::Nothing;
    }
    if rest.iter().any(|word| word.value == "--") {
        return Decision::Paths { dirs_only: false };
    }
    let positional_words: Vec<&Word> = rest.iter().filter(|word| !word.value.starts_with('-')).collect();
    let is_ref_command = GIT_REF_COMMANDS.contains(&sub);
    let is_remote_command = GIT_REMOTE_COMMANDS.contains(&sub);
    if !is_ref_command && !is_remote_command {
        return Decision::Paths { dirs_only: false };
    }
    if matches!(previous_word(tokens), Some("-b" | "-B" | "-c" | "-C" | "--orphan" | "-m" | "-M" | "--track" | "-t")) && !GIT_REMOTE_COMMANDS.contains(&sub) {
        return Decision::Nothing;
    }
    if looks_like_path(current) {
        return Decision::Paths { dirs_only: false };
    }
    if !request.settings.sources.git {
        return Decision::Nothing;
    }
    let all = load_git(request, cache, now);
    let pick = |kinds: &[Kind]| -> Vec<Item> { all.iter().filter(|item| kinds.contains(&item.kind)).cloned().collect() };
    let items = if is_remote_command {
        match positional_words.len() {
            0 => pick(&[Kind::Remote]),
            _ => {
                let remote = positional_words[0].value.as_str();
                if sub == "push" {
                    pick(&[Kind::Branch, Kind::Tag])
                } else {
                    let prefix = format!("{remote}/");
                    all.iter()
                        .filter(|item| item.kind == Kind::RemoteBranch)
                        .filter_map(|item| {
                            item.value.strip_prefix(&prefix).map(|name| Item::new(name, Kind::Branch, &item.detail))
                        })
                        .collect()
                }
            }
        }
    } else {
        match sub {
            "switch" | "branch" => pick(&[Kind::Branch, Kind::RemoteBranch]),
            _ => pick(&[Kind::Branch, Kind::RemoteBranch, Kind::Tag]),
        }
    };
    Decision::Groups(vec![group_of(items, "", current)])
}

fn looks_like_path(text: &str) -> bool {
    text.starts_with("./") || text.starts_with("../") || text.starts_with('/') || text.starts_with('~') || text == "."
}

fn scripts_decision(request: &Request, tokens: &Tokens, program: &str, args: &[Word], cache: &mut Cache, now: Instant) -> Decision {
    let current = tokens.current.value.as_str();
    if current.starts_with('-') {
        return Decision::Nothing;
    }
    let words = positional(args, "");
    let run_words = ["run", "run-script", "rum", "urn"];
    let applies = match program {
        "npm" => words.len() == 1 && run_words.contains(&words[0].value.as_str()),
        "pnpm" => words.is_empty() || (words.len() == 1 && words[0].value == "run"),
        "yarn" => words.is_empty() || (words.len() == 1 && words[0].value == "run"),
        "bun" => words.len() == 1 && words[0].value == "run",
        _ => false,
    };
    if !applies {
        return Decision::Paths { dirs_only: false };
    }
    if !request.settings.sources.npm {
        return Decision::Nothing;
    }
    let items = cache.get_or_load(SourceKey::Npm, request.cwd.clone(), FILE_TTL, now, || npm::load(&request.cwd));
    Decision::Groups(vec![group_of(items.to_vec(), "", current)])
}

fn make_decision(request: &Request, tokens: &Tokens, program: &str, args: &[Word], cache: &mut Cache, now: Instant) -> Decision {
    let current = tokens.current.value.as_str();
    if current.starts_with('-') {
        return Decision::Nothing;
    }
    let previous = previous_word(tokens).unwrap_or("");
    let path_options: &[&str] = if program == "just" {
        &["-f", "--justfile", "-d", "--working-directory"]
    } else {
        &["-C", "--directory", "-f", "--file", "--makefile", "-I", "--include-dir"]
    };
    if path_options.contains(&previous) {
        return Decision::Paths { dirs_only: matches!(previous, "-C" | "--directory" | "-d" | "--working-directory") };
    }
    if matches!(previous, "-j" | "--jobs" | "-l" | "--load-average" | "-o" | "-W" | "-O") {
        return Decision::Nothing;
    }
    if !request.settings.sources.make {
        return Decision::Nothing;
    }
    let mut dir = request.cwd.clone();
    if program != "just"
        && let Some(position) = args.iter().position(|word| word.value == "-C" || word.value == "--directory")
        && let Some(value) = args.get(position + 1)
    {
        dir = request.cwd.join(&value.value);
    }
    let items = if program == "just" {
        cache.get_or_load(SourceKey::Just, dir.clone(), FILE_TTL, now, || make::load_just(&dir))
    } else {
        cache.get_or_load(SourceKey::Make, dir.clone(), FILE_TTL, now, || make::load_make(&dir))
    };
    Decision::Groups(vec![group_of(items.to_vec(), "", current)])
}

fn cargo_decision(request: &Request, tokens: &Tokens, args: &[Word], cache: &mut Cache, now: Instant) -> Decision {
    let current = tokens.current.value.as_str();
    if args.iter().any(|word| word.value == "--") {
        return Decision::Nothing;
    }
    let subcommands_words: Vec<&Word> = args.iter().filter(|word| !word.value.starts_with('-') && !word.value.starts_with('+')).collect();
    let previous = previous_word(tokens).unwrap_or("");
    let (flag, prefix, query) = match current.split_once('=') {
        Some((flag, value)) if TargetFlag::from_flag(flag).is_some() => (TargetFlag::from_flag(flag), format!("{flag}="), value.to_string()),
        _ => (TargetFlag::from_flag(previous), String::new(), current.to_string()),
    };
    if let Some(flag) = flag
        && !subcommands_words.is_empty()
    {
        if !request.settings.sources.cargo {
            return Decision::Nothing;
        }
        let key = request.cwd.clone();
        let items = load_cargo_targets(cache, key, flag, request, now);
        return Decision::Groups(vec![group_of(items, &prefix, &query)]);
    }
    if matches!(previous, "--path" | "--manifest-path" | "--target-dir") {
        return Decision::Paths { dirs_only: previous != "--manifest-path" };
    }
    if current.starts_with('-') || current.starts_with('+') {
        return Decision::Nothing;
    }
    if subcommands_words.is_empty() {
        if !request.settings.sources.cargo {
            return Decision::Nothing;
        }
        return Decision::Groups(vec![group_of(cargo::subcommands(), "", current)]);
    }
    if matches!(subcommands_words[0].value.as_str(), "new" | "init") && subcommands_words.len() == 1 {
        return Decision::Paths { dirs_only: true };
    }
    Decision::Nothing
}

fn load_cargo_targets(cache: &mut Cache, dir: PathBuf, flag: TargetFlag, request: &Request, now: Instant) -> Vec<Item> {
    let key = match flag {
        TargetFlag::Bin => dir.join("\u{0}bin"),
        TargetFlag::Example => dir.join("\u{0}example"),
        TargetFlag::Package => dir.join("\u{0}package"),
        TargetFlag::Test => dir.join("\u{0}test"),
        TargetFlag::Bench => dir.join("\u{0}bench"),
    };
    cache.get_or_load(SourceKey::Cargo, key, GIT_TTL, now, || cargo::load_targets(&request.cwd, flag)).to_vec()
}

fn ssh_decision(request: &Request, tokens: &Tokens, program: &str, args: &[Word], cache: &mut Cache, now: Instant) -> Decision {
    let current = tokens.current.value.as_str();
    let previous = previous_word(tokens).unwrap_or("");
    if previous.len() == 2 && previous.starts_with('-') {
        let flag = previous.chars().nth(1).unwrap_or(' ');
        if SSH_VALUE_OPTIONS.contains(flag) {
            return if matches!(flag, 'i' | 'F' | 'I') { Decision::Paths { dirs_only: false } } else { Decision::Nothing };
        }
    }
    if current.starts_with('-') {
        return Decision::Nothing;
    }
    let words = positional(args, SSH_VALUE_OPTIONS);
    let remote_copy = matches!(program, "scp" | "rsync");
    if !remote_copy && !words.is_empty() {
        return if program == "sftp" || program == "ssh" { Decision::Nothing } else { Decision::Paths { dirs_only: false } };
    }
    if current.contains(':') {
        return Decision::Nothing;
    }
    if !request.settings.sources.ssh {
        return if remote_copy { Decision::Paths { dirs_only: false } } else { Decision::Nothing };
    }
    let items = cache.get_or_load(SourceKey::Ssh, request.home.clone().unwrap_or_default(), SLOW_TTL, now, || {
        ssh::load(request.home.as_deref())
    });
    let (prefix, query) = match current.rsplit_once('@') {
        Some((user, host)) => (format!("{user}@"), host.to_string()),
        None => (String::new(), current.to_string()),
    };
    let mut group = group_of(items.to_vec(), &prefix, &query);
    if remote_copy {
        group.suffix = ":";
        if looks_like_path(current) && !current.contains('@') {
            return Decision::Paths { dirs_only: false };
        }
        return Decision::Groups(vec![group, path_group_marker()]);
    }
    Decision::Groups(vec![group])
}

fn path_group_marker() -> Group {
    Group { prefix: String::new(), suffix: "\u{0}paths", query: String::new(), items: Vec::new() }
}

fn kube_decision(request: &Request, tokens: &Tokens, program: &str, args: &[Word], cache: &mut Cache, now: Instant) -> Decision {
    let current = tokens.current.value.as_str();
    let previous = previous_word(tokens).unwrap_or("");
    let (applies, prefix, query) = match current.strip_prefix("--context=") {
        Some(value) if program == "kubectl" => (true, "--context=", value),
        _ => {
            let words = positional(args, "");
            let by_flag = program == "kubectl" && previous == "--context";
            let by_subcommand = program == "kubectl"
                && words.len() == 2
                && words[0].value == "config"
                && matches!(words[1].value.as_str(), "use-context" | "delete-context" | "rename-context");
            let by_kubectx = program == "kubectx" && words.is_empty() && !current.starts_with('-');
            (by_flag || by_subcommand || by_kubectx, "", current)
        }
    };
    if !applies {
        return if program == "kubectx" || current.starts_with('-') {
            Decision::Nothing
        } else {
            Decision::Paths { dirs_only: false }
        };
    }
    if !request.settings.sources.kube {
        return Decision::Nothing;
    }
    let kubeconfig = request.env.get("KUBECONFIG").map(String::as_str);
    let key = PathBuf::from(format!("{}|{}", request.home.as_deref().map(|p| p.to_string_lossy()).unwrap_or_default(), kubeconfig.unwrap_or("")));
    let items = cache.get_or_load(SourceKey::Kube, key, SLOW_TTL, now, || kube::load(request.home.as_deref(), kubeconfig));
    Decision::Groups(vec![group_of(items.to_vec(), prefix, query)])
}

fn decide(request: &Request, tokens: &Tokens, cache: &mut Cache, now: Instant) -> Decision {
    if tokens.substitution || tokens.dangling_escape {
        return Decision::Nothing;
    }
    if tokens.redirect {
        return Decision::Paths { dirs_only: false };
    }
    let command = tokens.command_words();
    let Some(first) = command.first() else { return Decision::Nothing };
    let program = program_name(&first.value);
    let args = &command[1..];
    match program {
        "git" => git_decision(request, tokens, args, cache, now),
        "npm" | "pnpm" | "yarn" | "bun" => scripts_decision(request, tokens, program, args, cache, now),
        "make" | "gmake" => make_decision(request, tokens, "make", args, cache, now),
        "just" => make_decision(request, tokens, "just", args, cache, now),
        "cargo" => cargo_decision(request, tokens, args, cache, now),
        "ssh" | "scp" | "sftp" | "rsync" => ssh_decision(request, tokens, program, args, cache, now),
        "kubectl" | "kubectx" => kube_decision(request, tokens, program, args, cache, now),
        "cd" | "pushd" => {
            if tokens.current.value.starts_with('-') {
                Decision::Nothing
            } else {
                Decision::Paths { dirs_only: true }
            }
        }
        _ => {
            if tokens.current.value.starts_with('-') {
                Decision::Nothing
            } else {
                Decision::Paths { dirs_only: false }
            }
        }
    }
}

fn path_group(request: &Request, typed: &str, dirs_only: bool) -> Group {
    let (query, items) = paths::list(typed, &request.cwd, request.home.as_deref(), &request.env, dirs_only);
    Group { prefix: query.dir_prefix, suffix: "", query: query.base, items }
}

struct Scored {
    score: i32,
    kind: Kind,
    order: usize,
    candidate: Candidate,
}

fn score_group(group: &Group, tokens: &Tokens, order_base: usize, out: &mut Vec<Scored>) {
    let query = group.query.as_str();
    let query_lower = query.to_lowercase();
    for (index, item) in group.items.iter().enumerate() {
        let label = item.value.trim_end_matches('/');
        let label = if label.is_empty() { item.value.as_str() } else { label };
        let Some(mut score) = crate::palette::fuzzy_score(query, label) else { continue };
        if !query.is_empty() && label.to_lowercase().starts_with(&query_lower) {
            score += PREFIX_BONUS + i32::from(label.starts_with(query));
        }
        let value = format!("{}{}{}", group.prefix, item.value, group.suffix);
        let Some(edit) = escape::plan_edit(&tokens.current, tokens.quote, &value) else { continue };
        if edit.delete == 0 && edit.text.is_empty() {
            continue;
        }
        let shown = if group.suffix.is_empty() { item.value.clone() } else { format!("{}{}", item.value, group.suffix) };
        let positions = crate::palette::fuzzy_positions(query, &shown);
        out.push(Scored {
            score,
            kind: item.kind,
            order: order_base + index,
            candidate: Candidate {
                label: shown,
                detail: item.detail.clone(),
                kind: item.kind,
                positions,
                edit,
                value,
            },
        });
    }
}

pub(crate) fn complete(request: &Request, cache: &mut Cache, now: Instant) -> Outcome {
    let tokens = tokenize(&request.line);
    let typed = tokens.current.raw.clone();
    let mut groups = match decide(request, &tokens, cache, now) {
        Decision::Nothing => return Outcome { candidates: Vec::new(), typed },
        Decision::Groups(groups) => groups,
        Decision::Paths { dirs_only } => {
            if !request.settings.sources.paths {
                return Outcome { candidates: Vec::new(), typed };
            }
            vec![path_group(request, &tokens.current.value, dirs_only)]
        }
    };
    for group in groups.iter_mut() {
        if group.suffix == "\u{0}paths" {
            *group = if request.settings.sources.paths {
                path_group(request, &tokens.current.value, false)
            } else {
                Group { prefix: String::new(), suffix: "", query: String::new(), items: Vec::new() }
            };
        }
    }
    let mut scored = Vec::new();
    let mut base = 0;
    for group in &groups {
        score_group(group, &tokens, base, &mut scored);
        base += group.items.len();
    }
    scored.sort_by(|a, b| b.score.cmp(&a.score).then(a.kind.cmp(&b.kind)).then(a.order.cmp(&b.order)));
    let limit = request.settings.max_results as usize;
    let candidates = scored.into_iter().take(limit).map(|scored| scored.candidate).collect();
    Outcome { candidates, typed }
}

pub(crate) fn typed_chars(line: &str) -> usize {
    tokenize(line).current.value.chars().count()
}

#[cfg(test)]
pub(crate) use sources::git::fixtures;

#[cfg(test)]
mod tests;
