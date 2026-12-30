use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use monkeyshell_config::BellSettings;
use monkeyshell_pty::find_executable;

pub const AUDIBLE_MIN_INTERVAL: Duration = Duration::from_millis(250);
const FREEDESKTOP_BELL: &str = "/usr/share/sounds/freedesktop/stereo/bell.oga";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct BellActions {
    pub visual: bool,
    pub audible: bool,
    pub urgent: bool,
}

#[derive(Debug, Default)]
pub struct BellLimiter {
    last_audible: Option<Instant>,
}

impl BellLimiter {
    pub fn decide(&mut self, bell: BellSettings, window_focused: bool, now: Instant) -> BellActions {
        let audible = bell.audible
            && self.last_audible.is_none_or(|last| now.saturating_duration_since(last) >= AUDIBLE_MIN_INTERVAL);
        if audible {
            self.last_audible = Some(now);
        }
        BellActions { visual: bell.visual, audible, urgent: bell.urgent && !window_focused }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SoundCommand {
    pub program: PathBuf,
    pub args: Vec<OsString>,
}

pub fn pick_sound_command(
    path_var: Option<&OsString>,
    bell_sound: &Path,
    sound_exists: impl Fn(&Path) -> bool,
) -> Option<SoundCommand> {
    if let Some(program) = find_executable(&OsString::from("canberra-gtk-play"), path_var) {
        return Some(SoundCommand { program, args: vec![OsString::from("-i"), OsString::from("bell")] });
    }
    if sound_exists(bell_sound)
        && let Some(program) = find_executable(&OsString::from("paplay"), path_var)
    {
        return Some(SoundCommand { program, args: vec![bell_sound.as_os_str().to_os_string()] });
    }
    None
}

fn system_sound_command() -> Option<&'static SoundCommand> {
    static COMMAND: OnceLock<Option<SoundCommand>> = OnceLock::new();
    COMMAND
        .get_or_init(|| {
            let path_var = std::env::var_os("PATH");
            pick_sound_command(path_var.as_ref(), Path::new(FREEDESKTOP_BELL), |path| path.is_file())
        })
        .as_ref()
}

pub fn play_system_bell() {
    let Some(command) = system_sound_command() else {
        return;
    };
    let Ok(mut child) = Command::new(&command.program)
        .args(&command.args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    else {
        return;
    };
    std::thread::spawn(move || {
        let _ = child.wait();
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    const BELL: BellSettings = BellSettings { visual: true, audible: true, urgent: true };

    #[test]
    fn none_triggers_nothing() {
        let mut limiter = BellLimiter::default();
        assert_eq!(limiter.decide(BellSettings::NONE, false, Instant::now()), BellActions::default());
    }

    #[test]
    fn each_mode_triggers_only_its_own_action() {
        let now = Instant::now();
        let visual = BellSettings { visual: true, ..BellSettings::NONE };
        let audible = BellSettings { audible: true, ..BellSettings::NONE };
        let urgent = BellSettings { urgent: true, ..BellSettings::NONE };
        assert_eq!(BellLimiter::default().decide(visual, false, now), BellActions { visual: true, ..Default::default() });
        assert_eq!(BellLimiter::default().decide(audible, true, now), BellActions { audible: true, ..Default::default() });
        assert_eq!(BellLimiter::default().decide(urgent, false, now), BellActions { urgent: true, ..Default::default() });
    }

    #[test]
    fn urgent_is_requested_only_while_the_window_is_unfocused() {
        let now = Instant::now();
        assert!(!BellLimiter::default().decide(BELL, true, now).urgent);
        assert!(BellLimiter::default().decide(BELL, false, now).urgent);
    }

    #[test]
    fn combinations_trigger_every_selected_action() {
        let actions = BellLimiter::default().decide(BELL, false, Instant::now());
        assert_eq!(actions, BellActions { visual: true, audible: true, urgent: true });
    }

    #[test]
    fn audible_is_limited_to_one_per_250_ms() {
        let mut limiter = BellLimiter::default();
        let audible = BellSettings { audible: true, ..BellSettings::NONE };
        let t0 = Instant::now();
        assert!(limiter.decide(audible, true, t0).audible);
        assert!(!limiter.decide(audible, true, t0 + Duration::from_millis(100)).audible);
        assert!(!limiter.decide(audible, true, t0 + Duration::from_millis(249)).audible);
        assert!(limiter.decide(audible, true, t0 + Duration::from_millis(250)).audible);
        assert!(!limiter.decide(audible, true, t0 + Duration::from_millis(300)).audible);
    }

    #[test]
    fn rate_limiting_does_not_suppress_visual_or_urgent() {
        let mut limiter = BellLimiter::default();
        let t0 = Instant::now();
        limiter.decide(BELL, false, t0);
        let second = limiter.decide(BELL, false, t0 + Duration::from_millis(10));
        assert_eq!(second, BellActions { visual: true, audible: false, urgent: true });
    }

    #[test]
    fn a_disabled_audible_bell_never_consumes_the_rate_limit() {
        let mut limiter = BellLimiter::default();
        let t0 = Instant::now();
        limiter.decide(BellSettings { visual: true, ..BellSettings::NONE }, true, t0);
        assert!(limiter.decide(BellSettings { audible: true, ..BellSettings::NONE }, true, t0).audible);
    }

    #[cfg(unix)]
    #[test]
    fn sound_command_prefers_canberra_then_paplay_then_nothing() {
        let dir = monkeyshell_platform::dirs::short_temp_dir().join(format!("monkeyshell-bell-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let make = |name: &str| {
            #[cfg(unix)]
            #[cfg(unix)]
            use std::os::unix::fs::PermissionsExt;
            let path = dir.join(name);
            std::fs::write(&path, "#!/bin/sh\n").unwrap();
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
        };
        let path_var = OsString::from(dir.as_os_str());
        let sound = Path::new("/sound/bell.oga");
        assert_eq!(pick_sound_command(Some(&path_var), sound, |_| true), None);
        make("paplay");
        assert_eq!(pick_sound_command(Some(&path_var), sound, |_| false), None);
        let paplay = pick_sound_command(Some(&path_var), sound, |_| true).unwrap();
        assert_eq!(paplay.program, dir.join("paplay"));
        assert_eq!(paplay.args, vec![OsString::from("/sound/bell.oga")]);
        make("canberra-gtk-play");
        let canberra = pick_sound_command(Some(&path_var), sound, |_| false).unwrap();
        assert_eq!(canberra.program, dir.join("canberra-gtk-play"));
        assert_eq!(canberra.args, vec![OsString::from("-i"), OsString::from("bell")]);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn playing_without_any_player_available_is_silent_and_never_panics() {
        play_system_bell();
    }
}
