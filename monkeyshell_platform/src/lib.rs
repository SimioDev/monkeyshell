mod error;

pub mod desktop_launch;
pub mod dirs;
pub mod fs;
pub mod fs_private;
pub mod instance;
pub mod ipc;
pub mod notify;
pub mod open;
pub mod pipe;
pub mod process;
#[cfg(target_os = "macos")]
mod process_macos;
pub mod random;
pub mod shell;

pub use error::PlatformError;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Os {
    Linux,
    Windows,
    MacOs,
    Other,
}

impl Os {
    pub const fn current() -> Os {
        if cfg!(target_os = "linux") {
            Os::Linux
        } else if cfg!(target_os = "windows") {
            Os::Windows
        } else if cfg!(target_os = "macos") {
            Os::MacOs
        } else {
            Os::Other
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn current_os_matches_the_build_target() {
        #[cfg(target_os = "linux")]
        assert_eq!(Os::current(), Os::Linux);
        #[cfg(target_os = "windows")]
        assert_eq!(Os::current(), Os::Windows);
        #[cfg(target_os = "macos")]
        assert_eq!(Os::current(), Os::MacOs);
    }
}
