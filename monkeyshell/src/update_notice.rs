use std::io::Read;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::update_cmd::{Backend, parse_version};

pub(crate) const CHECK_INTERVAL_SECS: u64 = 24 * 60 * 60;
pub(crate) const RELEASES_PAGE: &str = "https://github.com/SimioDev/monkeyshell/releases/latest";
const LATEST_URL: &str = "https://api.github.com/repos/SimioDev/monkeyshell/releases/latest";
const MAX_STATE_BYTES: u64 = 4096;
const MAX_TAG_LEN: usize = 32;
const FILE_NAME: &str = "update-check.json";

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Latest {
    pub(crate) tag: String,
    pub(crate) version: (u64, u64, u64),
}

#[derive(Deserialize)]
struct RawLatest {
    tag_name: String,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
}

pub(crate) fn parse_latest(json: &str) -> Option<Latest> {
    let raw: RawLatest = serde_json::from_str(json).ok()?;
    if raw.draft || raw.prerelease || raw.tag_name.len() > MAX_TAG_LEN {
        return None;
    }
    let version = parse_version(&raw.tag_name)?;
    Some(Latest { tag: raw.tag_name, version })
}

pub(crate) fn is_newer(current: &str, tag: &str) -> bool {
    match (parse_version(current), parse_version(tag)) {
        (Some(current), Some(latest)) => latest > current,
        _ => false,
    }
}

#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct CheckState {
    #[serde(default)]
    pub(crate) checked_at: u64,
    #[serde(default)]
    pub(crate) latest_tag: Option<String>,
    #[serde(default)]
    pub(crate) dismissed_tag: Option<String>,
}

impl CheckState {
    pub(crate) fn due(&self, now: u64) -> bool {
        self.checked_at > now || now - self.checked_at >= CHECK_INTERVAL_SECS
    }

    pub(crate) fn newer(&self, current: &str) -> Option<&str> {
        let tag = self.latest_tag.as_deref()?;
        is_newer(current, tag).then_some(tag)
    }

    pub(crate) fn pending(&self, current: &str) -> Option<&str> {
        self.newer(current).filter(|tag| self.dismissed_tag.as_deref() != Some(*tag))
    }

    pub(crate) fn dismiss_latest(&mut self) {
        self.dismissed_tag = self.latest_tag.clone();
    }

    fn sanitized(mut self) -> CheckState {
        let valid = |tag: &Option<String>| tag.as_deref().is_none_or(|tag| tag.len() <= MAX_TAG_LEN && parse_version(tag).is_some());
        if !valid(&self.latest_tag) {
            self.latest_tag = None;
        }
        if !valid(&self.dismissed_tag) {
            self.dismissed_tag = None;
        }
        self
    }
}

pub(crate) fn state_path() -> Option<PathBuf> {
    Some(monkeyshell_platform::dirs::state_dir()?.join(FILE_NAME))
}

pub(crate) fn load(path: &Path) -> CheckState {
    let Ok(file) = std::fs::File::open(path) else {
        return CheckState::default();
    };
    let mut bytes = Vec::new();
    if file.take(MAX_STATE_BYTES).read_to_end(&mut bytes).is_err() {
        return CheckState::default();
    }
    serde_json::from_slice::<CheckState>(&bytes).map(CheckState::sanitized).unwrap_or_default()
}

pub(crate) fn save(path: &Path, state: &CheckState) -> std::io::Result<()> {
    let bytes = serde_json::to_vec(state).map_err(std::io::Error::other)?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    monkeyshell_platform::fs_private::write_atomic_private(path, &bytes)
}

pub(crate) fn unix_now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |elapsed| elapsed.as_secs())
}

pub(crate) fn check(backend: &dyn Backend, path: &Path, now: u64, force: bool) -> (CheckState, bool) {
    let mut state = load(path);
    if !force && !state.due(now) {
        return (state, true);
    }
    let Some(latest) = backend.get_text(LATEST_URL).ok().and_then(|json| parse_latest(&json)) else {
        return (state, false);
    };
    state.checked_at = now;
    state.latest_tag = Some(latest.tag);
    let _ = save(path, &state);
    (state, true)
}

pub(crate) fn remember_dismissal(path: &Path) {
    let mut state = load(path);
    state.dismiss_latest();
    let _ = save(path, &state);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    struct Fake {
        body: Result<String, String>,
        calls: Cell<u32>,
    }

    impl Fake {
        fn ok(body: &str) -> Fake {
            Fake { body: Ok(body.to_string()), calls: Cell::new(0) }
        }

        fn failing() -> Fake {
            Fake { body: Err("offline".into()), calls: Cell::new(0) }
        }
    }

    impl Backend for Fake {
        fn get_text(&self, _url: &str) -> Result<String, String> {
            self.calls.set(self.calls.get() + 1);
            self.body.clone()
        }

        fn download(&self, _url: &str, _dest: &Path) -> Result<(), String> {
            Err("unused".into())
        }

        fn run(&self, _program: &str, _args: &[&str], _cwd: &Path) -> Result<(), String> {
            Err("unused".into())
        }
    }

    fn temp_path(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("ms_notice_{}_{}", std::process::id(), name));
        std::fs::create_dir_all(&dir).unwrap();
        dir.join(FILE_NAME)
    }

    #[test]
    fn only_a_higher_version_counts_as_newer() {
        assert!(is_newer("0.12.0", "v0.13.0"));
        assert!(is_newer("0.12.0", "v0.12.1"));
        assert!(is_newer("0.9.0", "v0.10.0"));
        assert!(!is_newer("0.12.0", "v0.12.0"));
        assert!(!is_newer("0.12.0", "v0.11.9"));
        assert!(!is_newer("0.12.0", "not-a-version"));
        assert!(!is_newer("dev", "v1.0.0"));
    }

    #[test]
    fn a_latest_release_needs_a_stable_parsable_tag() {
        assert_eq!(parse_latest(r#"{"tag_name":"v0.13.0"}"#).unwrap().version, (0, 13, 0));
        assert!(parse_latest(r#"{"tag_name":"v0.13.0","prerelease":true}"#).is_none());
        assert!(parse_latest(r#"{"tag_name":"v0.13.0","draft":true}"#).is_none());
        assert!(parse_latest(r#"{"tag_name":"nightly"}"#).is_none());
        assert!(parse_latest(r#"{"tag_name":"v1.2.3.4"}"#).is_none());
        assert!(parse_latest("not json").is_none());
        assert!(parse_latest("[1,2]").is_none());
        assert!(parse_latest(&format!(r#"{{"tag_name":"v1.{}.0"}}"#, "0".repeat(100))).is_none());
    }

    #[test]
    fn a_check_is_due_after_a_day_or_when_the_clock_went_back() {
        let state = CheckState { checked_at: 1_000, ..CheckState::default() };
        assert!(!state.due(1_000));
        assert!(!state.due(1_000 + CHECK_INTERVAL_SECS - 1));
        assert!(state.due(1_000 + CHECK_INTERVAL_SECS));
        assert!(state.due(10));
        assert!(CheckState::default().due(CHECK_INTERVAL_SECS));
    }

    #[test]
    fn a_dismissed_version_is_not_offered_again_but_a_newer_one_is() {
        let mut state = CheckState { latest_tag: Some("v0.13.0".into()), ..CheckState::default() };
        assert_eq!(state.pending("0.12.0"), Some("v0.13.0"));
        assert_eq!(state.pending("0.13.0"), None);
        state.dismiss_latest();
        assert_eq!(state.pending("0.12.0"), None);
        assert_eq!(state.newer("0.12.0"), Some("v0.13.0"));
        state.latest_tag = Some("v0.14.0".into());
        assert_eq!(state.pending("0.12.0"), Some("v0.14.0"));
    }

    #[test]
    fn checking_saves_the_result_and_the_next_check_inside_a_day_is_offline() {
        let path = temp_path("cache");
        std::fs::remove_file(&path).ok();
        let fake = Fake::ok(r#"{"tag_name":"v0.13.0"}"#);
        let (state, fresh) = check(&fake, &path, 1_700_000_000, false);
        assert!(fresh);
        assert_eq!(state.latest_tag.as_deref(), Some("v0.13.0"));
        assert_eq!(fake.calls.get(), 1);
        let (again, _) = check(&fake, &path, 1_700_000_000 + 60, false);
        assert_eq!(again.latest_tag.as_deref(), Some("v0.13.0"));
        assert_eq!(fake.calls.get(), 1);
        let (forced, _) = check(&fake, &path, 1_700_000_000 + 120, true);
        assert_eq!(forced.checked_at, 1_700_000_120);
        assert_eq!(fake.calls.get(), 2);
        std::fs::remove_file(&path).ok();
    }

    #[test]
    fn a_failed_check_keeps_the_old_state_and_is_retried() {
        let path = temp_path("offline");
        std::fs::remove_file(&path).ok();
        save(&path, &CheckState { checked_at: 1, latest_tag: Some("v0.12.5".into()), dismissed_tag: None }).unwrap();
        let fake = Fake::failing();
        let (state, fresh) = check(&fake, &path, 1 + CHECK_INTERVAL_SECS, false);
        assert!(!fresh);
        assert_eq!(state.latest_tag.as_deref(), Some("v0.12.5"));
        assert_eq!(state.checked_at, 1);
        assert!(state.due(1 + CHECK_INTERVAL_SECS));
        let garbage = Fake::ok("<html>rate limited</html>");
        assert_eq!(check(&garbage, &path, 1 + CHECK_INTERVAL_SECS, false).0.checked_at, 1);
        std::fs::remove_file(&path).ok();
    }

    #[test]
    fn a_broken_oversized_or_hostile_state_file_is_ignored() {
        let path = temp_path("broken");
        std::fs::write(&path, b"{not json").unwrap();
        assert_eq!(load(&path), CheckState::default());
        std::fs::write(&path, vec![b'x'; 100_000]).unwrap();
        assert_eq!(load(&path), CheckState::default());
        std::fs::write(&path, br#"{"checked_at":"soon","latest_tag":5}"#).unwrap();
        assert_eq!(load(&path), CheckState::default());
        std::fs::write(&path, br#"{"checked_at":7,"latest_tag":"v9.9.9; rm -rf /","dismissed_tag":"zzz"}"#).unwrap();
        let state = load(&path);
        assert_eq!((state.checked_at, state.latest_tag, state.dismissed_tag), (7, None, None));
        assert_eq!(load(&path.with_file_name("missing.json")), CheckState::default());
        std::fs::remove_file(&path).ok();
    }

    #[test]
    fn remembering_a_dismissal_survives_a_reload() {
        let path = temp_path("dismiss");
        save(&path, &CheckState { checked_at: 9, latest_tag: Some("v0.13.0".into()), dismissed_tag: None }).unwrap();
        remember_dismissal(&path);
        let state = load(&path);
        assert_eq!(state.dismissed_tag.as_deref(), Some("v0.13.0"));
        assert_eq!(state.pending("0.12.0"), None);
        std::fs::remove_file(&path).ok();
    }
}
