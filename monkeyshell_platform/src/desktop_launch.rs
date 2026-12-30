use std::path::{Path, PathBuf};

pub fn prepare() {
    hide_own_console();
    if let Some(home) = start_folder(cfg!(target_os = "macos"), std::env::current_dir().ok(), crate::dirs::home_dir()) {
        let _ = std::env::set_current_dir(home);
    }
}

fn start_folder(macos: bool, current: Option<PathBuf>, home: Option<PathBuf>) -> Option<PathBuf> {
    let at_root = current.is_none_or(|dir| dir == Path::new("/"));
    if macos && at_root { home } else { None }
}

#[cfg(windows)]
fn hide_own_console() {
    use windows_sys::Win32::System::Console::{GetConsoleProcessList, GetConsoleWindow};
    use windows_sys::Win32::UI::WindowsAndMessaging::{SW_HIDE, ShowWindow};

    let mut processes = [0u32; 2];
    let attached = unsafe { GetConsoleProcessList(processes.as_mut_ptr(), processes.len() as u32) };
    if attached != 1 {
        return;
    }
    let window = unsafe { GetConsoleWindow() };
    if !window.is_null() {
        unsafe { ShowWindow(window, SW_HIDE) };
    }
}

#[cfg(not(windows))]
fn hide_own_console() {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_app_opened_from_the_finder_starts_in_the_home_folder() {
        let home = || Some(PathBuf::from("/Users/u"));
        assert_eq!(start_folder(true, Some(PathBuf::from("/")), home()), home());
        assert_eq!(start_folder(true, None, home()), home());
        assert_eq!(start_folder(true, Some(PathBuf::from("/Users/u/code")), home()), None);
        assert_eq!(start_folder(true, Some(PathBuf::from("/")), None), None);
    }

    #[test]
    fn other_systems_keep_the_folder_they_were_started_in() {
        assert_eq!(start_folder(false, Some(PathBuf::from("/")), Some(PathBuf::from("/home/u"))), None);
    }
}
