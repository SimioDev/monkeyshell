use std::ffi::OsString;
use std::path::PathBuf;

#[cfg(unix)]
const HOME_VAR: &str = "HOME";
#[cfg(not(unix))]
const HOME_VAR: &str = "USERPROFILE";

pub fn home_dir() -> Option<PathBuf> {
    std::env::var_os(HOME_VAR).map(PathBuf::from)
}

pub fn config_dir() -> Option<PathBuf> {
    config_dir_from(home_dir(), std::env::var_os("APPDATA"))
}

#[cfg(unix)]
fn config_dir_from(home: Option<PathBuf>, _appdata: Option<OsString>) -> Option<PathBuf> {
    Some(home?.join(".config").join("monkeyshell"))
}

#[cfg(not(unix))]
fn config_dir_from(_home: Option<PathBuf>, appdata: Option<OsString>) -> Option<PathBuf> {
    Some(PathBuf::from(appdata?).join("monkeyshell"))
}

pub fn state_dir() -> Option<PathBuf> {
    state_dir_from(
        std::env::var_os("XDG_STATE_HOME"),
        std::env::var_os("LOCALAPPDATA"),
        home_dir(),
    )
}

#[cfg(unix)]
fn state_dir_from(xdg: Option<OsString>, _local: Option<OsString>, home: Option<PathBuf>) -> Option<PathBuf> {
    let base = match xdg.filter(|dir| PathBuf::from(dir).is_absolute()) {
        Some(dir) => PathBuf::from(dir),
        None => home?.join(".local").join("state"),
    };
    Some(base.join("monkeyshell"))
}

#[cfg(not(unix))]
fn state_dir_from(_xdg: Option<OsString>, local: Option<OsString>, _home: Option<PathBuf>) -> Option<PathBuf> {
    Some(PathBuf::from(local?).join("monkeyshell"))
}

pub fn runtime_base_dir() -> PathBuf {
    runtime_base_dir_from(
        std::env::var_os("XDG_RUNTIME_DIR"),
        std::env::var_os("LOCALAPPDATA"),
        home_dir(),
    )
}

#[cfg(unix)]
fn runtime_base_dir_from(xdg: Option<OsString>, _local: Option<OsString>, home: Option<PathBuf>) -> PathBuf {
    if let Some(dir) = xdg {
        return PathBuf::from(dir);
    }
    home.unwrap_or_else(|| PathBuf::from("/tmp")).join(".local/state")
}

#[cfg(not(unix))]
fn runtime_base_dir_from(_xdg: Option<OsString>, local: Option<OsString>, home: Option<PathBuf>) -> PathBuf {
    match local {
        Some(dir) => PathBuf::from(dir),
        None => home.unwrap_or_else(std::env::temp_dir),
    }
}

#[cfg(target_os = "macos")]
pub fn short_temp_dir() -> PathBuf {
    PathBuf::from("/private/tmp")
}

#[cfg(not(target_os = "macos"))]
pub fn short_temp_dir() -> PathBuf {
    std::env::temp_dir()
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    #[test]
    fn the_short_temp_dir_exists_and_is_already_canonical() {
        let dir = short_temp_dir();
        assert!(dir.is_dir());
        if cfg!(target_os = "macos") {
            assert_eq!(dir.canonicalize().unwrap(), dir);
        }
    }

    #[test]
    fn config_dir_lives_under_home_dot_config() {
        assert_eq!(
            config_dir_from(Some(PathBuf::from("/home/u")), None),
            Some(PathBuf::from("/home/u/.config/monkeyshell"))
        );
        assert_eq!(config_dir_from(None, None), None);
    }

    #[test]
    fn state_dir_prefers_an_absolute_xdg_state_home_then_home_local_state() {
        let home = Some(PathBuf::from("/home/u"));
        assert_eq!(
            state_dir_from(Some(OsString::from("/var/st")), None, home.clone()),
            Some(PathBuf::from("/var/st/monkeyshell"))
        );
        assert_eq!(
            state_dir_from(Some(OsString::from("relative")), None, home.clone()),
            Some(PathBuf::from("/home/u/.local/state/monkeyshell"))
        );
        assert_eq!(state_dir_from(None, None, home), Some(PathBuf::from("/home/u/.local/state/monkeyshell")));
        assert_eq!(state_dir_from(None, None, None), None);
    }

    #[test]
    fn runtime_dir_prefers_xdg_then_home_state_then_tmp() {
        let home = Some(PathBuf::from("/home/u"));
        assert_eq!(
            runtime_base_dir_from(Some(OsString::from("/run/user/1")), None, home.clone()),
            PathBuf::from("/run/user/1")
        );
        assert_eq!(runtime_base_dir_from(None, None, home), PathBuf::from("/home/u/.local/state"));
        assert_eq!(runtime_base_dir_from(None, None, None), PathBuf::from("/tmp/.local/state"));
    }
}
