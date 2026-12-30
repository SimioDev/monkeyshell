use std::path::{Path, PathBuf};

fn marker_for(config_path: &Path) -> PathBuf {
    config_path.with_file_name("welcome-seen")
}

pub(crate) fn take_first_run(config_path: &Path) -> bool {
    let marker = marker_for(config_path);
    if marker.exists() || config_path.exists() {
        return false;
    }
    if let Some(dir) = marker.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    std::fs::write(&marker, b"").is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sandbox(tag: &str) -> PathBuf {
        let dir = monkeyshell_platform::dirs::short_temp_dir().join(format!("ms welcome {tag} {}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn a_fresh_install_is_welcomed_exactly_once() {
        let dir = sandbox("fresh");
        let config = dir.join("monkeyshell.toml");
        assert!(take_first_run(&config));
        assert!(!take_first_run(&config));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn an_existing_config_means_an_existing_user() {
        let dir = sandbox("existing");
        std::fs::create_dir_all(&dir).unwrap();
        let config = dir.join("monkeyshell.toml");
        std::fs::write(&config, "").unwrap();
        assert!(!take_first_run(&config));
        assert!(!dir.join("welcome-seen").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn an_unwritable_location_never_welcomes_in_a_loop() {
        assert!(!take_first_run(Path::new("/proc/monkeyshell-none/monkeyshell.toml")));
    }
}
