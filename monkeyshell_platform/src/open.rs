use std::ffi::OsStr;
use std::path::Path;
use std::process::Command;

use crate::PlatformError;

pub fn open_url(url: &str) -> Result<(), PlatformError> {
    open_target(OsStr::new(url))
}

pub fn open_path(path: &Path) -> Result<(), PlatformError> {
    open_target(path.as_os_str())
}

fn open_target(target: &OsStr) -> Result<(), PlatformError> {
    let mut command = opener_command(target)?;
    command.spawn()?;
    Ok(())
}

#[cfg(target_os = "linux")]
fn opener_command(url: &OsStr) -> Result<Command, PlatformError> {
    let mut command = Command::new("xdg-open");
    command.arg(url);
    Ok(command)
}

#[cfg(target_os = "macos")]
fn opener_command(url: &OsStr) -> Result<Command, PlatformError> {
    let mut command = Command::new("open");
    command.arg(url);
    Ok(command)
}

#[cfg(target_os = "windows")]
fn opener_command(url: &OsStr) -> Result<Command, PlatformError> {
    let mut command = Command::new("rundll32");
    command.arg("url.dll,FileProtocolHandler").arg(url);
    Ok(command)
}

#[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
fn opener_command(_url: &OsStr) -> Result<Command, PlatformError> {
    Err(PlatformError::Unsupported("open url"))
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;

    #[test]
    fn linux_opens_urls_through_xdg_open_with_the_url_as_one_argument() {
        let command = opener_command(OsStr::new("https://example.com/?a=1&b=2")).unwrap();
        assert_eq!(command.get_program(), "xdg-open");
        let args: Vec<_> = command.get_args().collect();
        assert_eq!(args, ["https://example.com/?a=1&b=2"]);
    }
}
