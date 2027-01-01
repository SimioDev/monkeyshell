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

#[cfg(any(windows, test))]
const TOAST_TITLE_VAR: &str = "MONKEYSHELL_TOAST_TITLE";
#[cfg(any(windows, test))]
const TOAST_BODY_VAR: &str = "MONKEYSHELL_TOAST_BODY";
#[cfg(any(windows, target_os = "macos", test))]
const TOAST_FIELD_LIMIT: usize = 512;

#[cfg(any(windows, test))]
const TOAST_SCRIPT: &str = "$ErrorActionPreference = 'Stop'; \
[Windows.UI.Notifications.ToastNotificationManager, Windows.UI.Notifications, ContentType = WindowsRuntime] | Out-Null; \
[Windows.Data.Xml.Dom.XmlDocument, Windows.Data.Xml.Dom.XmlDocument, ContentType = WindowsRuntime] | Out-Null; \
$title = [System.Security.SecurityElement]::Escape($env:MONKEYSHELL_TOAST_TITLE); \
$body = [System.Security.SecurityElement]::Escape($env:MONKEYSHELL_TOAST_BODY); \
$xml = New-Object Windows.Data.Xml.Dom.XmlDocument; \
$xml.LoadXml(\"<toast><visual><binding template='ToastGeneric'><text>$title</text><text>$body</text></binding></visual></toast>\"); \
$toast = New-Object Windows.UI.Notifications.ToastNotification $xml; \
$app = '{1AC14E77-02E7-4E5D-B744-2EB1AE5198B7}\\WindowsPowerShell\\v1.0\\powershell.exe'; \
[Windows.UI.Notifications.ToastNotificationManager]::CreateToastNotifier($app).Show($toast)";

#[cfg(any(windows, test))]
fn toast_field(text: &str) -> String {
    text.chars().filter(|c| *c != '\0').take(TOAST_FIELD_LIMIT).collect()
}

#[cfg(any(windows, test))]
fn toast_command(program: &str, title: &str, body: &str) -> std::process::Command {
    let mut command = std::process::Command::new(program);
    command
        .args(["-NoProfile", "-NonInteractive", "-WindowStyle", "Hidden", "-Command", TOAST_SCRIPT])
        .env(TOAST_TITLE_VAR, toast_field(title))
        .env(TOAST_BODY_VAR, toast_field(body))
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    command
}

#[cfg(windows)]
pub fn notify(title: &str, body: &str) -> Result<(), PlatformError> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let mut command = toast_command("powershell.exe", title, body);
    command.creation_flags(CREATE_NO_WINDOW);
    let mut child = command.spawn()?;
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}

#[cfg(any(target_os = "macos", test))]
const MAC_TITLE_VAR: &str = "MONKEYSHELL_NOTIFY_TITLE";
#[cfg(any(target_os = "macos", test))]
const MAC_BODY_VAR: &str = "MONKEYSHELL_NOTIFY_BODY";
#[cfg(any(target_os = "macos", test))]
const MAC_SCRIPT: &str = "display notification (system attribute \"MONKEYSHELL_NOTIFY_BODY\") with title (system attribute \"MONKEYSHELL_NOTIFY_TITLE\")";

#[cfg(any(target_os = "macos", test))]
fn mac_field(text: &str) -> String {
    text.chars().filter(|c| *c != '\0').take(TOAST_FIELD_LIMIT).collect()
}

#[cfg(any(target_os = "macos", test))]
fn mac_command(title: &str, body: &str) -> std::process::Command {
    let mut command = std::process::Command::new("osascript");
    command
        .arg("-e")
        .arg(MAC_SCRIPT)
        .env(MAC_TITLE_VAR, mac_field(title))
        .env(MAC_BODY_VAR, mac_field(body))
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    command
}

#[cfg(target_os = "macos")]
pub fn notify(title: &str, body: &str) -> Result<(), PlatformError> {
    let mut child = mac_command(title, body).spawn()?;
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}

#[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
pub fn notify(_title: &str, _body: &str) -> Result<(), PlatformError> {
    Err(PlatformError::Unsupported("desktop notifications"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_macos_command_carries_the_text_in_the_environment_never_in_the_script() {
        let command = mac_command("Build \"done\" & -x", "line two \\ \" do shell script \"calc\"");
        let args: Vec<_> = command.get_args().map(|arg| arg.to_string_lossy().into_owned()).collect();
        assert_eq!(args, vec!["-e".to_string(), MAC_SCRIPT.to_string()]);
        assert!(!MAC_SCRIPT.contains("calc") && !MAC_SCRIPT.contains("Build"));
        let envs: Vec<_> = command
            .get_envs()
            .map(|(key, value)| (key.to_string_lossy().into_owned(), value.map(|v| v.to_string_lossy().into_owned())))
            .collect();
        assert!(envs.contains(&(MAC_TITLE_VAR.to_string(), Some("Build \"done\" & -x".to_string()))));
        assert!(envs.iter().any(|(key, value)| key == MAC_BODY_VAR && value.as_deref().is_some_and(|v| v.contains("calc"))));
    }

    #[test]
    fn macos_fields_drop_nul_bytes_and_are_limited() {
        assert_eq!(mac_field("a\0b"), "ab");
        assert_eq!(mac_field(&"x".repeat(TOAST_FIELD_LIMIT + 50)).chars().count(), TOAST_FIELD_LIMIT);
    }

    #[test]
    fn the_toast_command_carries_the_text_in_the_environment_never_in_the_script() {
        let command = toast_command("powershell.exe", "Build <done> & 'ok'", "line \"two\" $(calc)");
        let args: Vec<_> = command.get_args().map(|arg| arg.to_string_lossy().into_owned()).collect();
        assert!(args.iter().all(|arg| !arg.contains("calc") && !arg.contains("Build")));
        assert_eq!(args.last().map(String::as_str), Some(TOAST_SCRIPT));
        let envs: Vec<_> = command
            .get_envs()
            .map(|(key, value)| (key.to_string_lossy().into_owned(), value.map(|v| v.to_string_lossy().into_owned())))
            .collect();
        assert!(envs.contains(&(TOAST_TITLE_VAR.to_string(), Some("Build <done> & 'ok'".to_string()))));
        assert!(envs.contains(&(TOAST_BODY_VAR.to_string(), Some("line \"two\" $(calc)".to_string()))));
    }

    #[test]
    fn toast_text_drops_nul_bytes_and_is_bounded() {
        assert_eq!(toast_field("a\0b"), "ab");
        assert_eq!(toast_field(&"x".repeat(5000)).chars().count(), TOAST_FIELD_LIMIT);
        assert_eq!(toast_field("ñ日本😀"), "ñ日本😀");
    }

    #[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
    #[test]
    fn notifications_report_unsupported_on_other_platforms() {
        assert!(matches!(notify("t", "b"), Err(PlatformError::Unsupported(_))));
    }

    #[cfg(windows)]
    #[test]
    fn the_toast_script_is_valid_powershell() {
        let check = "$errors = $null; [System.Management.Automation.Language.Parser]::ParseInput($env:TOAST_SCRIPT_UNDER_TEST, [ref]$null, [ref]$errors) | Out-Null; \
                     if ($errors.Count -gt 0) { $errors | ForEach-Object { Write-Output $_.Message }; exit 1 }; exit 0";
        let output = std::process::Command::new("powershell.exe")
            .args(["-NoProfile", "-NonInteractive", "-Command", check])
            .env("TOAST_SCRIPT_UNDER_TEST", TOAST_SCRIPT)
            .output()
            .expect("powershell.exe must be launchable");
        assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stdout));
    }

    #[cfg(windows)]
    #[test]
    fn notifying_launches_powershell_without_blocking() {
        assert!(notify("MonkeyShell test", "toast body").is_ok());
        let mut command = toast_command("powershell.exe", "MonkeyShell test", "toast body ñ 日本");
        let status = command.status().expect("powershell.exe must be launchable");
        eprintln!("toast run exit status: {status}");
    }
}
