use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Sender};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use monkeyshell_config::RestoreMode;
use serde::{Deserialize, Serialize};

use crate::layout::{PaneId, SplitNode};
use crate::saved_layouts::{SavedChild, SavedNode, SavedTab, capture_tab};
use crate::session::Tab;

pub const SCHEMA_VERSION: u32 = 1;
pub const MAX_FILE_BYTES: usize = 256 * 1024;
pub const MAX_TABS: usize = 32;
pub const MAX_PANES_PER_TAB: usize = 24;
pub const MAX_PANES_TOTAL: usize = 96;
pub const SAVE_INTERVAL: Duration = Duration::from_secs(10);
const MAX_NAME_CHARS: usize = 120;
const MAX_CWD_CHARS: usize = 4096;
const MAX_HINT_CHARS: usize = 200;
const FILE_NAME: &str = "session.json";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Reason {
    Missing,
    Unreadable,
    TooLarge,
    Corrupt,
    FutureVersion(u32),
    Empty,
    TooManyTabs,
    TooManyPanes,
}

impl Reason {
    pub fn key(&self) -> &'static str {
        match self {
            Reason::Missing => "session.problem.missing",
            Reason::Unreadable => "session.problem.unreadable",
            Reason::TooLarge => "session.problem.too_large",
            Reason::Corrupt => "session.problem.corrupt",
            Reason::FutureVersion(_) => "session.problem.future_version",
            Reason::Empty => "session.problem.empty",
            Reason::TooManyTabs | Reason::TooManyPanes => "session.problem.too_many",
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LeafMeta {
    #[serde(default)]
    pub group: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hint: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub host: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub host_pane: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SessionTab {
    pub tab: SavedTab,
    #[serde(default)]
    pub focused: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub zoomed: Option<usize>,
    #[serde(default)]
    pub leaves: Vec<LeafMeta>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Session {
    pub version: u32,
    #[serde(default)]
    pub active_tab: usize,
    pub tabs: Vec<SessionTab>,
}

pub fn leaf_count(node: &SavedNode) -> usize {
    match node {
        SavedNode::Leaf { .. } => 1,
        SavedNode::Split { children, .. } => children.iter().map(|child| leaf_count(&child.node)).sum(),
    }
}

fn prune(node: SavedNode) -> Option<SavedNode> {
    match node {
        leaf @ SavedNode::Leaf { .. } => Some(leaf),
        SavedNode::Split { orientation, children } => {
            let kept: Vec<SavedChild> = children
                .into_iter()
                .filter_map(|child| prune(child.node).map(|node| SavedChild { ratio: child.ratio, node }))
                .collect();
            if kept.is_empty() { None } else { Some(SavedNode::Split { orientation, children: kept }) }
        }
    }
}

fn to_split(node: &SavedNode, cwds: &mut Vec<Option<String>>) -> SplitNode {
    match node {
        SavedNode::Leaf { cwd } => {
            cwds.push(cwd.clone());
            SplitNode::Leaf(PaneId::new(cwds.len() as u64 - 1))
        }
        SavedNode::Split { orientation, children } => SplitNode::Split {
            orientation: (*orientation).into(),
            children: children.iter().map(|child| (to_split(&child.node, cwds), child.ratio)).collect(),
        },
    }
}

fn from_split(node: &SplitNode, cwds: &[Option<String>]) -> SavedNode {
    match node {
        SplitNode::Leaf(id) => SavedNode::Leaf { cwd: cwds.get(id.raw() as usize).cloned().flatten() },
        SplitNode::Split { orientation, children } => SavedNode::Split {
            orientation: (*orientation).into(),
            children: children
                .iter()
                .map(|(child, ratio)| SavedChild { ratio: *ratio, node: from_split(child, cwds) })
                .collect(),
        },
    }
}

fn sanitize_tree(node: SavedNode) -> Option<SavedNode> {
    let pruned = prune(node)?;
    let mut cwds = Vec::new();
    let mut split = to_split(&pruned, &mut cwds);
    split.sanitize();
    Some(from_split(&split, &cwds))
}

fn clean_text(text: &str, max_chars: usize) -> String {
    text.chars().filter(|c| !c.is_control()).collect::<String>().trim().chars().take(max_chars).collect()
}

fn clean_cwd(cwd: Option<String>) -> Option<String> {
    let cwd = cwd?;
    if cwd.is_empty() || cwd.contains('\0') || cwd.chars().count() > MAX_CWD_CHARS {
        return None;
    }
    Some(cwd)
}

fn clean_tree_cwds(node: SavedNode) -> SavedNode {
    match node {
        SavedNode::Leaf { cwd } => SavedNode::Leaf { cwd: clean_cwd(cwd) },
        SavedNode::Split { orientation, children } => SavedNode::Split {
            orientation,
            children: children
                .into_iter()
                .map(|child| SavedChild { ratio: child.ratio, node: clean_tree_cwds(child.node) })
                .collect(),
        },
    }
}

const SENSITIVE_MARKERS: &[&str] = &[
    "password",
    "passwd",
    "secret",
    "token",
    "apikey",
    "api_key",
    "api-key",
    "authorization",
    "bearer",
    "credential",
    "private_key",
    "_key=",
    "--key",
    "aws_",
];

pub fn looks_sensitive(command: &str) -> bool {
    let lower = command.to_ascii_lowercase();
    if SENSITIVE_MARKERS.iter().any(|marker| lower.contains(marker)) {
        return true;
    }
    lower.split("://").skip(1).any(|rest| {
        let authority: &str = rest.split(['/', ' ', '\t']).next().unwrap_or("");
        authority.contains('@')
    })
}

pub fn clean_hint(command: &str) -> Option<String> {
    let line = command.lines().map(str::trim).find(|line| !line.is_empty())?;
    let cleaned = clean_text(line, MAX_HINT_CHARS);
    if cleaned.is_empty() || looks_sensitive(&cleaned) {
        return None;
    }
    Some(cleaned)
}

impl Session {
    pub fn counts(&self) -> (usize, usize) {
        (self.tabs.len(), self.tabs.iter().map(|tab| leaf_count(&tab.tab.root)).sum())
    }

    pub fn normalize(&mut self) -> Result<(), Reason> {
        if self.tabs.len() > MAX_TABS {
            return Err(Reason::TooManyTabs);
        }
        let mut total = 0usize;
        let mut kept = Vec::with_capacity(self.tabs.len());
        for mut tab in std::mem::take(&mut self.tabs) {
            let Some(root) = sanitize_tree(tab.tab.root.clone()) else {
                continue;
            };
            let root = clean_tree_cwds(root);
            let leaves = leaf_count(&root);
            if leaves > MAX_PANES_PER_TAB {
                return Err(Reason::TooManyPanes);
            }
            total += leaves;
            if total > MAX_PANES_TOTAL {
                return Err(Reason::TooManyPanes);
            }
            tab.tab.root = root;
            tab.tab.name = clean_text(&tab.tab.name, MAX_NAME_CHARS);
            tab.leaves.resize(leaves, LeafMeta::default());
            for meta in &mut tab.leaves {
                meta.hint = meta.hint.take().and_then(|hint| clean_hint(&hint));
            }
            if tab.focused >= leaves {
                tab.focused = 0;
            }
            tab.zoomed = tab.zoomed.filter(|zoomed| *zoomed < leaves && leaves > 1);
            kept.push(tab);
        }
        if kept.is_empty() {
            return Err(Reason::Empty);
        }
        self.tabs = kept;
        self.version = SCHEMA_VERSION;
        if self.active_tab >= self.tabs.len() {
            self.active_tab = 0;
        }
        Ok(())
    }
}

#[cfg(test)]
pub fn capture<C, H, G>(tabs: &[Tab], active_tab: usize, cwd_of: &C, hint_of: &H, in_group: &G) -> Session
where
    C: Fn(PaneId) -> Option<String>,
    H: Fn(PaneId) -> Option<String>,
    G: Fn(PaneId) -> bool,
{
    capture_with_hosts(tabs, active_tab, cwd_of, hint_of, in_group, &|_| None)
}

pub fn capture_with_hosts<C, H, G, K>(
    tabs: &[Tab],
    active_tab: usize,
    cwd_of: &C,
    hint_of: &H,
    in_group: &G,
    host_of: &K,
) -> Session
where
    C: Fn(PaneId) -> Option<String>,
    H: Fn(PaneId) -> Option<String>,
    G: Fn(PaneId) -> bool,
    K: Fn(PaneId) -> Option<String>,
{
    let mut captured = Vec::new();
    let mut active = 0;
    let mut total = 0usize;
    for (index, tab) in tabs.iter().enumerate() {
        let panes = tab.root.panes();
        if captured.len() >= MAX_TABS || panes.len() > MAX_PANES_PER_TAB || total + panes.len() > MAX_PANES_TOTAL {
            continue;
        }
        total += panes.len();
        if index == active_tab {
            active = captured.len();
        }
        captured.push(SessionTab {
            tab: capture_tab(tab, cwd_of),
            focused: panes.iter().position(|id| *id == tab.focused).unwrap_or(0),
            zoomed: tab.zoomed.and_then(|zoomed| panes.iter().position(|id| *id == zoomed)),
            leaves: panes
                .iter()
                .map(|id| {
                    let host = host_of(*id);
                    LeafMeta {
                        group: in_group(*id),
                        hint: hint_of(*id).and_then(|hint| clean_hint(&hint)),
                        host_pane: host.is_some().then(|| id.raw()),
                        host,
                    }
                })
                .collect(),
        });
    }
    let mut session = Session { version: SCHEMA_VERSION, active_tab: active, tabs: captured };
    if session.normalize().is_err() {
        session.tabs.clear();
    }
    session
}

pub fn encode(session: &Session) -> Result<Vec<u8>, Reason> {
    let bytes = serde_json::to_vec_pretty(session).map_err(|_| Reason::Corrupt)?;
    if bytes.len() > MAX_FILE_BYTES {
        return Err(Reason::TooLarge);
    }
    Ok(bytes)
}

pub fn decode(bytes: &[u8]) -> Result<Session, Reason> {
    if bytes.len() > MAX_FILE_BYTES {
        return Err(Reason::TooLarge);
    }
    let value: serde_json::Value = serde_json::from_slice(bytes).map_err(|_| Reason::Corrupt)?;
    let version = value.get("version").and_then(serde_json::Value::as_u64).ok_or(Reason::Corrupt)?;
    if version == 0 {
        return Err(Reason::Corrupt);
    }
    if version > SCHEMA_VERSION as u64 {
        return Err(Reason::FutureVersion(u32::try_from(version).unwrap_or(u32::MAX)));
    }
    let mut session: Session = serde_json::from_value(value).map_err(|_| Reason::Corrupt)?;
    session.normalize()?;
    Ok(session)
}

pub fn session_path() -> Option<PathBuf> {
    Some(monkeyshell_platform::dirs::state_dir()?.join(FILE_NAME))
}

pub fn read(path: &Path) -> Result<Session, Reason> {
    let file = std::fs::File::open(path).map_err(|err| {
        if err.kind() == std::io::ErrorKind::NotFound { Reason::Missing } else { Reason::Unreadable }
    })?;
    let mut bytes = Vec::new();
    file.take(MAX_FILE_BYTES as u64 + 1).read_to_end(&mut bytes).map_err(|_| Reason::Unreadable)?;
    decode(&bytes)
}

#[cfg(test)]
pub fn write(path: &Path, session: &Session) -> Result<(), Reason> {
    let bytes = encode(session)?;
    monkeyshell_platform::fs_private::write_atomic_private(path, &bytes).map_err(|_| Reason::Unreadable)
}

pub fn clear(path: &Path) -> std::io::Result<bool> {
    match std::fs::remove_file(path) {
        Ok(()) => Ok(true),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(err) => Err(err),
    }
}

pub fn quarantine(path: &Path) {
    let mut broken = path.as_os_str().to_owned();
    broken.push(".broken");
    let _ = std::fs::rename(path, PathBuf::from(broken));
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Decision {
    Skip,
    Restore,
    Ask,
}

pub fn decide(mode: RestoreMode, plain_request: bool, primary: bool) -> Decision {
    if !plain_request || !primary {
        return Decision::Skip;
    }
    match mode {
        RestoreMode::Off => Decision::Skip,
        RestoreMode::Ask => Decision::Ask,
        RestoreMode::On => Decision::Restore,
    }
}

pub fn resolve_cwd(cwd: Option<&str>, home: Option<&Path>) -> (Option<PathBuf>, bool) {
    match cwd.map(Path::new) {
        None => (None, false),
        Some(path) if path.is_dir() => (Some(path.to_path_buf()), false),
        Some(_) => (home.filter(|home| home.is_dir()).map(Path::to_path_buf), true),
    }
}

pub struct SaveGate {
    interval: Duration,
    last_check: Instant,
    last_saved: Option<Session>,
}

impl SaveGate {
    pub fn new(interval: Duration, now: Instant) -> SaveGate {
        SaveGate { interval, last_check: now, last_saved: None }
    }

    pub fn due(&mut self, now: Instant) -> bool {
        if now.saturating_duration_since(self.last_check) < self.interval {
            return false;
        }
        self.last_check = now;
        true
    }

    pub fn changed(&self, snapshot: &Session) -> bool {
        self.last_saved.as_ref() != Some(snapshot)
    }

    pub fn mark_saved(&mut self, snapshot: Session) {
        self.last_saved = Some(snapshot);
    }

    pub fn forget(&mut self) {
        self.last_saved = None;
    }
}

struct Job {
    path: PathBuf,
    bytes: Vec<u8>,
}

#[derive(Default)]
pub struct SessionWriter {
    tx: Option<Sender<Job>>,
    handle: Option<JoinHandle<()>>,
}

impl SessionWriter {
    pub fn submit(&mut self, path: PathBuf, bytes: Vec<u8>) {
        if self.tx.is_none() {
            let (tx, rx) = mpsc::channel::<Job>();
            let spawned = std::thread::Builder::new().name("session-writer".into()).spawn(move || {
                while let Ok(job) = rx.recv() {
                    let _ = monkeyshell_platform::fs_private::write_atomic_private(&job.path, &job.bytes);
                }
            });
            match spawned {
                Ok(handle) => {
                    self.tx = Some(tx);
                    self.handle = Some(handle);
                }
                Err(_) => {
                    let _ = monkeyshell_platform::fs_private::write_atomic_private(&path, &bytes);
                    return;
                }
            }
        }
        if let Some(tx) = self.tx.as_ref() {
            let _ = tx.send(Job { path, bytes });
        }
    }

    pub fn finish(&mut self) {
        self.tx = None;
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

impl Drop for SessionWriter {
    fn drop(&mut self) {
        self.finish();
    }
}

fn collect_cwds(node: &SavedNode, out: &mut Vec<Option<String>>) {
    match node {
        SavedNode::Leaf { cwd } => out.push(cwd.clone()),
        SavedNode::Split { children, .. } => children.iter().for_each(|child| collect_cwds(&child.node, out)),
    }
}

pub fn describe(session: &Session) -> Vec<String> {
    let mut lines = Vec::new();
    for (index, tab) in session.tabs.iter().enumerate() {
        let panes = leaf_count(&tab.tab.root);
        let name = if tab.tab.name.is_empty() { (index + 1).to_string() } else { tab.tab.name.clone() };
        let mut cwds = Vec::new();
        collect_cwds(&tab.tab.root, &mut cwds);
        lines.push(monkeyshell_ui::tr_args(
            "session.show_tab",
            &[
                ("number", &(index + 1).to_string()),
                ("name", &name),
                ("panes", &monkeyshell_ui::tr_plural("session.panes", panes as u64)),
                ("active", if index == session.active_tab { "*" } else { " " }),
            ],
        ));
        for (leaf, cwd) in cwds.iter().enumerate() {
            let hint = tab.leaves.get(leaf).and_then(|meta| meta.hint.as_deref());
            let mut line = format!("    {}", cwd.as_deref().unwrap_or("-"));
            if let Some(hint) = hint {
                line.push_str(&format!("  ({}: {hint})", monkeyshell_ui::tr("session.show_last_command")));
            }
            lines.push(line);
        }
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::Orientation;
    use std::collections::HashMap;

    fn two_pane_tab() -> Tab {
        let mut tab = Tab::single_pane("1", PaneId::new(0));
        assert!(tab.root.split(PaneId::new(0), Orientation::Vertical, PaneId::new(1)));
        tab.panes = tab.root.panes();
        tab
    }

    fn sample() -> Session {
        let mut cwds = HashMap::new();
        cwds.insert(PaneId::new(0), "/a".to_string());
        cwds.insert(PaneId::new(1), "/b".to_string());
        let mut tab = two_pane_tab();
        tab.name = "build".into();
        tab.custom_name = true;
        tab.focused = PaneId::new(1);
        tab.zoomed = Some(PaneId::new(1));
        let tabs = vec![tab, Tab::single_pane("2", PaneId::new(7))];
        capture(
            &tabs,
            1,
            &|id| cwds.get(&id).cloned(),
            &|id| (id == PaneId::new(1)).then(|| "cargo test".to_string()),
            &|id| id == PaneId::new(0),
        )
    }

    fn leaf_tab(leaves: usize) -> SessionTab {
        let children = (0..leaves)
            .map(|_| SavedChild { ratio: 1.0, node: SavedNode::Leaf { cwd: None } })
            .collect();
        let root = if leaves == 1 {
            SavedNode::Leaf { cwd: None }
        } else {
            SavedNode::Split { orientation: crate::saved_layouts::SavedOrientation::Vertical, children }
        };
        SessionTab {
            tab: SavedTab { name: "t".into(), custom_name: false, root },
            focused: 0,
            zoomed: None,
            leaves: Vec::new(),
        }
    }

    #[test]
    fn a_session_round_trips_through_json() {
        let session = sample();
        let bytes = encode(&session).unwrap();
        assert_eq!(decode(&bytes).unwrap(), session);
        assert_eq!(session.counts(), (2, 3));
        assert_eq!(session.active_tab, 1);
        assert_eq!(session.tabs[0].focused, 1);
        assert_eq!(session.tabs[0].zoomed, Some(1));
        assert!(session.tabs[0].leaves[0].group);
        assert_eq!(session.tabs[0].leaves[1].hint.as_deref(), Some("cargo test"));
        assert!(session.tabs[0].tab.custom_name);
    }

    #[test]
    fn the_saved_json_has_only_layout_fields() {
        fn walk(value: &serde_json::Value, keys: &mut std::collections::BTreeSet<String>) {
            match value {
                serde_json::Value::Object(map) => {
                    for (key, child) in map {
                        keys.insert(key.clone());
                        walk(child, keys);
                    }
                }
                serde_json::Value::Array(items) => items.iter().for_each(|item| walk(item, keys)),
                _ => {}
            }
        }
        let json = String::from_utf8(encode(&sample()).unwrap()).unwrap();
        let value: serde_json::Value = serde_json::from_str(&json).unwrap();
        let mut keys = std::collections::BTreeSet::new();
        walk(&value, &mut keys);
        let allowed: std::collections::BTreeSet<String> = [
            "version",
            "active_tab",
            "tabs",
            "tab",
            "name",
            "custom_name",
            "root",
            "kind",
            "cwd",
            "orientation",
            "children",
            "ratio",
            "node",
            "focused",
            "zoomed",
            "leaves",
            "group",
            "hint",
        ]
        .iter()
        .map(|key| key.to_string())
        .collect();
        assert_eq!(keys, allowed);
    }

    #[test]
    fn the_saved_json_never_contains_environment_or_screen_content() {
        let tabs = vec![Tab::single_pane("1", PaneId::new(0))];
        let session = capture(&tabs, 0, &|_| Some("/work".to_string()), &|_| None, &|_| false);
        let json = String::from_utf8(encode(&session).unwrap()).unwrap();
        assert!(json.contains("/work"));
        assert!(!json.contains("HOME="));
        assert!(!json.contains("PATH"));
        for forbidden in ["env", "screen", "output", "clipboard", "scrollback", "text"] {
            assert!(!json.contains(&format!("\"{forbidden}\"")));
        }
    }

    #[test]
    fn commands_that_look_like_they_carry_secrets_are_never_stored() {
        assert_eq!(clean_hint("cargo build"), Some("cargo build".to_string()));
        assert_eq!(clean_hint("export API_TOKEN=abc"), None);
        assert_eq!(clean_hint("curl -H 'Authorization: Bearer x' host"), None);
        assert_eq!(clean_hint("mysql --password=hunter2"), None);
        assert_eq!(clean_hint("git clone https://user:pw@example.com/r.git"), None);
        assert_eq!(
            clean_hint("git clone https://example.com/r.git"),
            Some("git clone https://example.com/r.git".to_string())
        );
        assert_eq!(clean_hint("   \n  "), None);
        assert_eq!(clean_hint("\x1b[31mls\x07"), Some("[31mls".to_string()));
    }

    #[test]
    fn a_long_hint_is_truncated_and_only_its_first_line_is_kept() {
        let long = format!("echo {}\nsecond line", "x".repeat(500));
        let hint = clean_hint(&long).unwrap();
        assert_eq!(hint.chars().count(), MAX_HINT_CHARS);
        assert!(!hint.contains("second"));
    }

    #[test]
    fn a_file_over_the_size_cap_is_refused_on_read_and_never_written() {
        let big = vec![b' '; MAX_FILE_BYTES + 1];
        assert_eq!(decode(&big), Err(Reason::TooLarge));
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("session.json");
        std::fs::write(&path, &big).unwrap();
        assert_eq!(read(&path), Err(Reason::TooLarge));
        let mut session = sample();
        session.tabs[0].leaves[0].hint = Some("h".repeat(100));
        for _ in 0..4000 {
            session.tabs.push(session.tabs[0].clone());
        }
        assert_eq!(encode(&session), Err(Reason::TooLarge));
        assert_eq!(write(&dir.path().join("other.json"), &session), Err(Reason::TooLarge));
        assert!(!dir.path().join("other.json").exists());
    }

    #[test]
    fn too_many_tabs_or_panes_are_rejected() {
        let mut session = Session { version: 1, active_tab: 0, tabs: (0..MAX_TABS + 1).map(|_| leaf_tab(1)).collect() };
        assert_eq!(session.normalize(), Err(Reason::TooManyTabs));
        let mut session = Session { version: 1, active_tab: 0, tabs: vec![leaf_tab(MAX_PANES_PER_TAB + 1)] };
        assert_eq!(session.normalize(), Err(Reason::TooManyPanes));
        let mut session =
            Session { version: 1, active_tab: 0, tabs: (0..5).map(|_| leaf_tab(MAX_PANES_PER_TAB)).collect() };
        assert_eq!(session.normalize(), Err(Reason::TooManyPanes));
    }

    #[test]
    fn the_background_session_of_each_pane_is_saved_and_read_back() {
        let tab = two_pane_tab();
        let session = capture_with_hosts(
            &[tab],
            0,
            &|_| None,
            &|_| None,
            &|_| false,
            &|id| (id == PaneId::new(1)).then(|| "/run/user/1000/monkeyshell/hosts/ab.sock".to_string()),
        );
        assert_eq!(session.tabs[0].leaves[0].host, None);
        assert_eq!(session.tabs[0].leaves[1].host.as_deref(), Some("/run/user/1000/monkeyshell/hosts/ab.sock"));
        assert_eq!(session.tabs[0].leaves[1].host_pane, Some(1));
        let decoded = decode(&encode(&session).unwrap()).unwrap();
        assert_eq!(decoded.tabs[0].leaves, session.tabs[0].leaves);
    }

    #[test]
    fn sessions_saved_before_background_sessions_still_load_without_them() {
        let json = r#"{"version":1,"tabs":[{"tab":{"name":"x","root":{"kind":"leaf","cwd":"/a"}},"leaves":[{"group":true,"hint":"ls"}]}]}"#;
        let session = decode(json.as_bytes()).unwrap();
        assert_eq!(session.tabs[0].leaves[0].host, None);
        assert_eq!(session.tabs[0].leaves[0].host_pane, None);
        assert!(session.tabs[0].leaves[0].group);
    }

    #[test]
    fn a_session_without_background_sessions_does_not_write_the_fields() {
        let session = capture(&[Tab::single_pane("1", PaneId::new(0))], 0, &|_| None, &|_| None, &|_| false);
        let text = String::from_utf8(encode(&session).unwrap()).unwrap();
        assert!(!text.contains("host"));
    }

    #[test]
    fn capture_skips_what_would_exceed_the_limits_instead_of_failing() {
        let tabs: Vec<Tab> = (0..MAX_TABS as u64 + 5).map(|i| Tab::single_pane("t", PaneId::new(i))).collect();
        let session = capture(&tabs, 0, &|_| None, &|_| None, &|_| false);
        assert_eq!(session.tabs.len(), MAX_TABS);
        assert!(encode(&session).is_ok());
    }

    #[test]
    fn invalid_ratios_degrade_to_valid_ones_and_single_child_splits_collapse() {
        let json = r#"{"version":1,"tabs":[{"tab":{"name":"x","root":{"kind":"split","orientation":"vertical","children":[
            {"ratio":0.0,"node":{"kind":"leaf","cwd":"/a"}},
            {"ratio":-3.0,"node":{"kind":"leaf","cwd":"/b"}},
            {"ratio":1.0,"node":{"kind":"split","orientation":"horizontal","children":[{"ratio":2.0,"node":{"kind":"leaf"}}]}}]}}}]}"#;
        let session = decode(json.as_bytes()).unwrap();
        let SavedNode::Split { children, .. } = &session.tabs[0].tab.root else { panic!("split expected") };
        assert_eq!(children.len(), 3);
        assert!(children.iter().all(|child| child.ratio.is_finite() && child.ratio > 0.0));
        assert!(matches!(children[2].node, SavedNode::Leaf { .. }));
        assert_eq!(session.tabs[0].leaves.len(), 3);
    }

    #[test]
    fn a_ratio_that_is_not_a_number_never_survives_normalization() {
        let mut session = Session { version: 1, active_tab: 0, tabs: vec![leaf_tab(2)] };
        if let SavedNode::Split { children, .. } = &mut session.tabs[0].tab.root {
            children[0].ratio = f32::NAN;
            children[1].ratio = f32::INFINITY;
        }
        session.normalize().unwrap();
        let SavedNode::Split { children, .. } = &session.tabs[0].tab.root else { panic!("split expected") };
        assert!(children.iter().all(|child| child.ratio.is_finite() && child.ratio > 0.0));
    }

    #[test]
    fn empty_splits_and_tabs_without_panes_are_dropped() {
        let json = r#"{"version":1,"tabs":[
            {"tab":{"name":"empty","root":{"kind":"split","orientation":"vertical","children":[]}}},
            {"tab":{"name":"ok","root":{"kind":"split","orientation":"vertical","children":[
                {"ratio":1.0,"node":{"kind":"split","orientation":"horizontal","children":[]}},
                {"ratio":1.0,"node":{"kind":"leaf","cwd":"/a"}}]}}}]}"#;
        let session = decode(json.as_bytes()).unwrap();
        assert_eq!(session.tabs.len(), 1);
        assert_eq!(session.tabs[0].tab.name, "ok");
        assert_eq!(session.tabs[0].tab.root, SavedNode::Leaf { cwd: Some("/a".into()) });
        let only_empty =
            r#"{"version":1,"tabs":[{"tab":{"name":"e","root":{"kind":"split","orientation":"vertical","children":[]}}}]}"#;
        assert_eq!(decode(only_empty.as_bytes()), Err(Reason::Empty));
        assert_eq!(decode(br#"{"version":1,"tabs":[]}"#), Err(Reason::Empty));
    }

    #[test]
    fn out_of_range_indices_fall_back_to_safe_values() {
        let json = r#"{"version":1,"active_tab":9,"tabs":[{"tab":{"name":"a","root":{"kind":"leaf"}},"focused":5,"zoomed":3}]}"#;
        let session = decode(json.as_bytes()).unwrap();
        assert_eq!(session.active_tab, 0);
        assert_eq!(session.tabs[0].focused, 0);
        assert_eq!(session.tabs[0].zoomed, None);
    }

    #[test]
    fn a_future_schema_version_is_reported_not_guessed() {
        let json = br#"{"version":2,"tabs":[{"tab":{"name":"a","root":{"kind":"leaf"}}}],"brand_new":true}"#;
        assert_eq!(decode(json), Err(Reason::FutureVersion(2)));
        assert_eq!(decode(br#"{"version":99999999999,"tabs":[]}"#), Err(Reason::FutureVersion(u32::MAX)));
    }

    #[test]
    fn garbage_never_panics_and_reports_corrupt() {
        for input in [
            &b""[..],
            b"not json",
            b"{",
            b"[]",
            b"null",
            br#"{"tabs":[]}"#,
            br#"{"version":"1","tabs":[]}"#,
            br#"{"version":0,"tabs":[]}"#,
            br#"{"version":1,"tabs":"x"}"#,
            br#"{"version":1,"tabs":[{"tab":5}]}"#,
            &[0xff, 0xfe, 0x00],
        ] {
            assert_eq!(decode(input), Err(Reason::Corrupt), "{:?}", String::from_utf8_lossy(input));
        }
    }

    #[test]
    fn deeply_nested_input_is_rejected_without_overflowing_the_stack() {
        let depth = 1500;
        let mut text = String::from(r#"{"version":1,"tabs":[{"tab":{"name":"a","root":"#);
        for _ in 0..depth {
            text.push_str(r#"{"kind":"split","orientation":"vertical","children":[{"ratio":1.0,"node":"#);
        }
        text.push_str(r#"{"kind":"leaf"}"#);
        for _ in 0..depth {
            text.push_str("}]}");
        }
        text.push_str("}}]}");
        assert_eq!(decode(text.as_bytes()), Err(Reason::Corrupt));
    }

    #[test]
    fn names_and_cwds_are_cleaned() {
        let json = r#"{"version":1,"tabs":[{"tab":{"name":"  a\u001b[31mb\u0007  ","root":{"kind":"leaf","cwd":""}}}]}"#;
        let session = decode(json.as_bytes()).unwrap();
        assert_eq!(session.tabs[0].tab.name, "a[31mb");
        assert_eq!(session.tabs[0].tab.root, SavedNode::Leaf { cwd: None });
    }

    #[test]
    fn a_missing_directory_falls_back_to_home_and_is_flagged() {
        let home = tempfile::tempdir().unwrap();
        let real = tempfile::tempdir().unwrap();
        let (found, missing) = resolve_cwd(Some(real.path().to_str().unwrap()), Some(home.path()));
        assert_eq!((found.as_deref(), missing), (Some(real.path()), false));
        let (found, missing) = resolve_cwd(Some("/no/such/dir/monkeyshell"), Some(home.path()));
        assert_eq!((found.as_deref(), missing), (Some(home.path()), true));
        let (found, missing) = resolve_cwd(Some("/no/such/dir/monkeyshell"), None);
        assert_eq!((found, missing), (None, true));
        assert_eq!(resolve_cwd(None, Some(home.path())), (None, false));
    }

    #[test]
    fn nothing_is_restored_unless_the_mode_allows_it_and_the_launch_is_plain_and_primary() {
        assert_eq!(decide(RestoreMode::Off, true, true), Decision::Skip);
        assert_eq!(decide(RestoreMode::On, true, true), Decision::Restore);
        assert_eq!(decide(RestoreMode::Ask, true, true), Decision::Ask);
        assert_eq!(decide(RestoreMode::On, false, true), Decision::Skip);
        assert_eq!(decide(RestoreMode::Ask, true, false), Decision::Skip);
        assert_eq!(decide(RestoreMode::On, false, false), Decision::Skip);
    }

    #[test]
    fn the_save_gate_fires_once_per_interval_and_only_for_changed_snapshots() {
        let start = Instant::now();
        let mut gate = SaveGate::new(Duration::from_secs(10), start);
        assert!(!gate.due(start + Duration::from_secs(9)));
        assert!(gate.due(start + Duration::from_secs(10)));
        assert!(!gate.due(start + Duration::from_secs(11)));
        assert!(!gate.due(start + Duration::from_secs(19)));
        assert!(gate.due(start + Duration::from_secs(20)));
        let snapshot = sample();
        assert!(gate.changed(&snapshot));
        gate.mark_saved(snapshot.clone());
        assert!(!gate.changed(&snapshot));
        let mut other = snapshot;
        other.active_tab = 0;
        assert!(gate.changed(&other));
        gate.forget();
        assert!(gate.changed(&other));
    }

    #[cfg(unix)]
    #[test]
    fn writing_is_atomic_private_and_replaces_the_previous_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("state").join("session.json");
        write(&path, &sample()).unwrap();
        assert_eq!(monkeyshell_platform::fs_private::mode_of(&path).unwrap() & 0o777, 0o600);
        let mut second = sample();
        second.active_tab = 0;
        write(&path, &second).unwrap();
        assert_eq!(read(&path).unwrap(), second);
        let names: Vec<_> = std::fs::read_dir(path.parent().unwrap())
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(names, vec!["session.json".to_string()]);
    }

    #[test]
    fn reading_a_missing_file_is_missing_and_clearing_reports_whether_it_existed() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("session.json");
        assert_eq!(read(&path), Err(Reason::Missing));
        assert!(!clear(&path).unwrap());
        write(&path, &sample()).unwrap();
        assert!(clear(&path).unwrap());
        assert_eq!(read(&path), Err(Reason::Missing));
    }

    #[test]
    fn a_corrupt_file_is_quarantined_next_to_the_original() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("session.json");
        std::fs::write(&path, b"{ broken").unwrap();
        assert_eq!(read(&path), Err(Reason::Corrupt));
        quarantine(&path);
        assert!(!path.exists());
        assert!(dir.path().join("session.json.broken").exists());
    }

    #[test]
    fn the_writer_thread_writes_in_order_and_finish_waits_for_it() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("session.json");
        let mut writer = SessionWriter::default();
        let first = sample();
        let mut last = sample();
        last.active_tab = 0;
        writer.submit(path.clone(), encode(&first).unwrap());
        writer.submit(path.clone(), encode(&last).unwrap());
        writer.finish();
        assert_eq!(read(&path).unwrap(), last);
    }

    #[test]
    fn describe_lists_every_tab_with_its_directories() {
        let lines = describe(&sample());
        assert!(lines.iter().any(|line| line.contains("build")));
        assert!(lines.iter().any(|line| line.trim() == "/a"));
        assert!(lines.iter().any(|line| line.contains("/b") && line.contains("cargo test")));
    }
}
