use crate::PlatformError;

#[cfg(target_os = "linux")]
pub fn notify(title: &str, body: &str) -> Result<(), PlatformError> {
    std::process::Command::new("notify-send")
        .arg("-a")
        .arg("MonkeyShell")
        .arg("--")
        .arg(title)
        .arg(body)
        .spawn()?;
    Ok(())
}

#[cfg(not(target_os = "linux"))]
pub fn notify(_title: &str, _body: &str) -> Result<(), PlatformError> {
    Err(PlatformError::Unsupported("desktop notifications"))
}

#[cfg(all(test, not(target_os = "linux")))]
mod tests {
    use super::*;

    #[test]
    fn notifications_report_unsupported_outside_linux() {
        assert!(matches!(notify("t", "b"), Err(PlatformError::Unsupported(_))));
    }
}
