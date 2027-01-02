use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};
use std::process::Command;

use monkeyshell_ui::{tr, tr_args};
use serde::Deserialize;

pub(crate) const EXIT_OK: i32 = 0;
pub(crate) const EXIT_FAILED: i32 = 1;

const LATEST_URL: &str = "https://api.github.com/repos/SimioDev/monkeyshell/releases/latest";
const DOWNLOAD_PREFIX: &str = "https://github.com/SimioDev/monkeyshell/releases/download/";

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct UpdateOptions {
    pub(crate) check: bool,
    pub(crate) yes: bool,
}

#[derive(Debug, Deserialize)]
struct RawAsset {
    name: String,
    browser_download_url: String,
}

#[derive(Debug, Deserialize)]
struct RawRelease {
    tag_name: String,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    #[serde(default)]
    assets: Vec<RawAsset>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Release {
    pub(crate) tag: String,
    pub(crate) version: (u64, u64, u64),
    pub(crate) tarball_url: String,
    pub(crate) checksum_url: String,
}

pub(crate) trait Backend {
    fn get_text(&self, url: &str) -> Result<String, String>;
    fn download(&self, url: &str, dest: &Path) -> Result<(), String>;
    fn run(&self, program: &str, args: &[&str], cwd: &Path) -> Result<(), String>;
}

pub(crate) struct SystemBackend;

impl Backend for SystemBackend {
    fn get_text(&self, url: &str) -> Result<String, String> {
        let output = Command::new("curl")
            .args(["--fail", "--silent", "--show-error", "--location", "--max-time", "30"])
            .args(["--header", "Accept: application/vnd.github+json"])
            .arg(url)
            .output()
            .map_err(|err| tr_args("update.cli.no_tool", &[("tool", "curl"), ("error", &err.to_string())]))?;
        if !output.status.success() {
            return Err(String::from_utf8_lossy(&output.stderr).trim().to_string());
        }
        String::from_utf8(output.stdout).map_err(|err| err.to_string())
    }

    fn download(&self, url: &str, dest: &Path) -> Result<(), String> {
        let output = Command::new("curl")
            .args(["--fail", "--silent", "--show-error", "--location", "--max-time", "300", "--output"])
            .arg(dest)
            .arg(url)
            .output()
            .map_err(|err| tr_args("update.cli.no_tool", &[("tool", "curl"), ("error", &err.to_string())]))?;
        if output.status.success() { Ok(()) } else { Err(String::from_utf8_lossy(&output.stderr).trim().to_string()) }
    }

    fn run(&self, program: &str, args: &[&str], cwd: &Path) -> Result<(), String> {
        let status = Command::new(program)
            .args(args)
            .current_dir(cwd)
            .status()
            .map_err(|err| tr_args("update.cli.no_tool", &[("tool", program), ("error", &err.to_string())]))?;
        if status.success() { Ok(()) } else { Err(format!("{program}: {status}")) }
    }
}

pub(crate) fn parse_version(text: &str) -> Option<(u64, u64, u64)> {
    let trimmed = text.trim().trim_start_matches('v');
    let mut parts = trimmed.split('.');
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next()?.parse().ok()?;
    let patch = parts.next()?.parse().ok()?;
    if parts.next().is_some() {
        return None;
    }
    Some((major, minor, patch))
}

pub(crate) fn parse_release(json: &str) -> Result<Release, String> {
    let raw: RawRelease = serde_json::from_str(json).map_err(|err| err.to_string())?;
    if raw.draft || raw.prerelease {
        return Err(tr("update.cli.no_stable_release").to_string());
    }
    let version = parse_version(&raw.tag_name).ok_or_else(|| tr_args("update.cli.bad_tag", &[("tag", &raw.tag_name)]))?;
    let tarball_name = format!("monkeyshell-{}-x86_64-linux.tar.gz", raw.tag_name);
    let checksum_name = format!("{tarball_name}.sha256");
    let find = |name: &str| {
        raw.assets
            .iter()
            .find(|asset| asset.name == name && asset.browser_download_url.starts_with(DOWNLOAD_PREFIX))
            .map(|asset| asset.browser_download_url.clone())
            .ok_or_else(|| tr_args("update.cli.asset_missing", &[("name", name)]))
    };
    Ok(Release { tag: raw.tag_name.clone(), version, tarball_url: find(&tarball_name)?, checksum_url: find(&checksum_name)? })
}

pub(crate) fn is_system_install(exe: &Path) -> bool {
    exe.starts_with("/usr") || exe.starts_with("/opt")
}

fn is_yes(answer: &str) -> bool {
    matches!(answer.trim().to_lowercase().as_str(), "y" | "yes" | "s" | "si" | "sí" | "oui" | "j" | "ja" | "sim")
}

pub(crate) struct Io<'a> {
    pub(crate) input: &'a mut dyn BufRead,
    pub(crate) out: &'a mut dyn Write,
    pub(crate) err: &'a mut dyn Write,
}

fn fail(io: &mut Io, message: &str) -> i32 {
    let _ = writeln!(io.err, "monkeyshell: {message}");
    EXIT_FAILED
}

pub(crate) fn run(options: UpdateOptions) -> i32 {
    let stdin = std::io::stdin();
    let mut input = stdin.lock();
    let stdout = std::io::stdout();
    let stderr = std::io::stderr();
    let mut io = Io { input: &mut input, out: &mut stdout.lock(), err: &mut stderr.lock() };
    let exe = std::env::current_exe().unwrap_or_default();
    execute(&options, &SystemBackend, env!("CARGO_PKG_VERSION"), &exe, &scratch_dir(), &mut io)
}

fn scratch_dir() -> PathBuf {
    std::env::temp_dir().join(format!("monkeyshell-update-{}", std::process::id()))
}

pub(crate) fn execute(
    options: &UpdateOptions,
    backend: &dyn Backend,
    current: &str,
    exe: &Path,
    scratch: &Path,
    io: &mut Io,
) -> i32 {
    let Some(current_version) = parse_version(current) else {
        return fail(io, &tr_args("update.cli.bad_tag", &[("tag", current)]));
    };
    let release = match backend.get_text(LATEST_URL).and_then(|body| parse_release(&body)) {
        Ok(release) => release,
        Err(message) => return fail(io, &tr_args("update.cli.check_failed", &[("error", &message)])),
    };
    if release.version <= current_version {
        let _ = writeln!(io.out, "{}", tr_args("update.cli.up_to_date", &[("version", current)]));
        return EXIT_OK;
    }
    let _ = writeln!(io.out, "{}", tr_args("update.cli.available", &[("latest", &release.tag), ("current", current)]));
    if options.check {
        let _ = writeln!(io.out, "{}", tr("update.cli.run_update"));
        return EXIT_OK;
    }
    if !cfg!(target_os = "linux") {
        let _ = writeln!(io.out, "{}", tr_args("update.cli.other_system", &[("url", crate::update_notice::RELEASES_PAGE)]));
        return EXIT_FAILED;
    }
    if is_system_install(exe) {
        let _ = writeln!(io.out, "{}", tr_args("update.cli.system_install", &[("path", &exe.display().to_string())]));
        return EXIT_FAILED;
    }
    if !options.yes {
        let _ = write!(io.out, "{}", tr_args("update.cli.confirm_prompt", &[("latest", &release.tag)]));
        let _ = io.out.flush();
        let mut answer = String::new();
        if !(io.input.read_line(&mut answer).is_ok() && is_yes(&answer)) {
            let _ = writeln!(io.out, "{}", tr("update.cli.cancelled"));
            return EXIT_FAILED;
        }
    }
    let result = apply(&release, backend, scratch, io);
    let _ = std::fs::remove_dir_all(scratch);
    match result {
        Ok(()) => {
            let _ = writeln!(io.out, "{}", tr_args("update.cli.done", &[("latest", &release.tag)]));
            EXIT_OK
        }
        Err(message) => fail(io, &tr_args("update.cli.failed", &[("error", &message)])),
    }
}

fn apply(release: &Release, backend: &dyn Backend, scratch: &Path, io: &mut Io) -> Result<(), String> {
    let _ = std::fs::remove_dir_all(scratch);
    std::fs::create_dir_all(scratch).map_err(|err| err.to_string())?;
    let tarball = format!("monkeyshell-{}-x86_64-linux.tar.gz", release.tag);
    let checksum = format!("{tarball}.sha256");
    let _ = writeln!(io.out, "{}", tr_args("update.cli.downloading", &[("tag", &release.tag)]));
    backend.download(&release.tarball_url, &scratch.join(&tarball))?;
    backend.download(&release.checksum_url, &scratch.join(&checksum))?;
    let _ = writeln!(io.out, "{}", tr("update.cli.verifying"));
    backend.run("sha256sum", &["--check", "--strict", &checksum], scratch).map_err(|_| tr("update.cli.checksum_mismatch").to_string())?;
    backend.run("tar", &["-xzf", &tarball], scratch)?;
    let folder = scratch.join(format!("monkeyshell-{}-x86_64-linux", release.tag));
    let _ = writeln!(io.out, "{}", tr("update.cli.installing"));
    backend.run("./install.sh", &[], &folder)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    const RELEASE: &str = r#"{
        "tag_name": "v0.8.0", "draft": false, "prerelease": false,
        "assets": [
            {"name": "monkeyshell-v0.8.0-x86_64-linux.tar.gz", "browser_download_url": "https://github.com/SimioDev/monkeyshell/releases/download/v0.8.0/monkeyshell-v0.8.0-x86_64-linux.tar.gz"},
            {"name": "monkeyshell-v0.8.0-x86_64-linux.tar.gz.sha256", "browser_download_url": "https://github.com/SimioDev/monkeyshell/releases/download/v0.8.0/monkeyshell-v0.8.0-x86_64-linux.tar.gz.sha256"}
        ]
    }"#;

    struct Fake {
        body: Result<String, String>,
        checksum_ok: bool,
        calls: RefCell<Vec<String>>,
    }

    impl Fake {
        fn new(body: Result<String, String>) -> Fake {
            Fake { body, checksum_ok: true, calls: RefCell::new(Vec::new()) }
        }
    }

    impl Backend for Fake {
        fn get_text(&self, _url: &str) -> Result<String, String> {
            self.body.clone()
        }

        fn download(&self, url: &str, _dest: &Path) -> Result<(), String> {
            self.calls.borrow_mut().push(format!("download {url}"));
            Ok(())
        }

        fn run(&self, program: &str, args: &[&str], _cwd: &Path) -> Result<(), String> {
            self.calls.borrow_mut().push(format!("run {program} {}", args.join(" ")));
            if program == "sha256sum" && !self.checksum_ok { Err("FAILED".into()) } else { Ok(()) }
        }
    }

    struct Outcome {
        code: i32,
        out: String,
        err: String,
    }

    fn drive(options: UpdateOptions, backend: &Fake, current: &str, exe: &str, answer: &str) -> Outcome {
        let mut input = std::io::Cursor::new(answer.as_bytes().to_vec());
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let scratch = monkeyshell_platform::dirs::short_temp_dir().join(format!("ms update test {}", std::process::id()));
        let code = {
            let mut io = Io { input: &mut input, out: &mut out, err: &mut err };
            execute(&options, backend, current, Path::new(exe), &scratch, &mut io)
        };
        Outcome { code, out: String::from_utf8(out).unwrap(), err: String::from_utf8(err).unwrap() }
    }

    fn opts(check: bool, yes: bool) -> UpdateOptions {
        UpdateOptions { check, yes }
    }

    #[test]
    fn versions_parse_with_or_without_the_v_and_reject_anything_else() {
        assert_eq!(parse_version("v0.7.1"), Some((0, 7, 1)));
        assert_eq!(parse_version("1.10.0"), Some((1, 10, 0)));
        assert_eq!(parse_version("v0.8.0-rc1"), None);
        assert_eq!(parse_version("0.8"), None);
        assert_eq!(parse_version("0.8.0.1"), None);
        assert_eq!(parse_version(""), None);
    }

    #[test]
    fn versions_compare_numerically_not_as_text() {
        assert!(parse_version("0.10.0") > parse_version("0.9.9"));
    }

    #[test]
    fn a_release_needs_its_tarball_and_checksum_from_the_official_repository() {
        let release = parse_release(RELEASE).unwrap();
        assert_eq!(release.version, (0, 8, 0));
        assert!(release.tarball_url.ends_with("x86_64-linux.tar.gz"));
        assert!(release.checksum_url.ends_with(".sha256"));
        let foreign = RELEASE.replace("github.com/SimioDev", "evil.example/SimioDev");
        assert!(parse_release(&foreign).is_err());
        let no_checksum = RELEASE.replace(".tar.gz.sha256\"", ".tar.gz.sig\"");
        assert!(parse_release(&no_checksum).is_err());
    }

    #[test]
    fn drafts_prereleases_and_odd_tags_are_not_offered() {
        assert!(parse_release(&RELEASE.replace("\"prerelease\": false", "\"prerelease\": true")).is_err());
        assert!(parse_release(&RELEASE.replace("\"draft\": false", "\"draft\": true")).is_err());
        assert!(parse_release(&RELEASE.replace("v0.8.0\",", "nightly\",")).is_err());
        assert!(parse_release("not json").is_err());
    }

    #[cfg(unix)]
    #[test]
    fn system_paths_are_recognized_as_package_installs() {
        assert!(is_system_install(Path::new("/usr/bin/monkeyshell")));
        assert!(!is_system_install(Path::new("/home/u/.local/bin/monkeyshell")));
    }

    #[test]
    fn already_current_does_nothing() {
        let fake = Fake::new(Ok(RELEASE.into()));
        let outcome = drive(opts(false, true), &fake, "0.8.0", "/home/u/.local/bin/monkeyshell", "");
        assert_eq!(outcome.code, EXIT_OK);
        assert!(fake.calls.borrow().is_empty());
    }

    #[test]
    fn check_reports_without_downloading() {
        let fake = Fake::new(Ok(RELEASE.into()));
        let outcome = drive(opts(true, false), &fake, "0.7.1", "/home/u/.local/bin/monkeyshell", "");
        assert_eq!(outcome.code, EXIT_OK);
        assert!(outcome.out.contains("v0.8.0"));
        assert!(fake.calls.borrow().is_empty());
    }

    #[cfg(unix)]
    #[test]
    fn a_package_install_is_never_overwritten() {
        let fake = Fake::new(Ok(RELEASE.into()));
        let outcome = drive(opts(false, true), &fake, "0.7.1", "/usr/bin/monkeyshell", "");
        assert_eq!(outcome.code, EXIT_FAILED);
        assert!(fake.calls.borrow().is_empty());
    }

    #[test]
    fn declining_the_prompt_downloads_nothing() {
        let fake = Fake::new(Ok(RELEASE.into()));
        let outcome = drive(opts(false, false), &fake, "0.7.1", "/home/u/.local/bin/monkeyshell", "n\n");
        assert_eq!(outcome.code, EXIT_FAILED);
        assert!(fake.calls.borrow().is_empty());
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn confirming_downloads_verifies_extracts_and_installs_in_that_order() {
        let fake = Fake::new(Ok(RELEASE.into()));
        let outcome = drive(opts(false, false), &fake, "0.7.1", "/home/u/.local/bin/monkeyshell", "s\n");
        assert_eq!(outcome.code, EXIT_OK, "{}", outcome.err);
        let calls = fake.calls.borrow();
        assert_eq!(calls.len(), 5);
        assert!(calls[0].starts_with("download ") && calls[0].ends_with("x86_64-linux.tar.gz"));
        assert!(calls[1].ends_with(".sha256"));
        assert_eq!(calls[2], "run sha256sum --check --strict monkeyshell-v0.8.0-x86_64-linux.tar.gz.sha256");
        assert_eq!(calls[3], "run tar -xzf monkeyshell-v0.8.0-x86_64-linux.tar.gz");
        assert_eq!(calls[4], "run ./install.sh ");
    }

    #[cfg(not(target_os = "linux"))]
    #[test]
    fn other_systems_are_sent_to_the_release_page_and_nothing_is_downloaded() {
        let fake = Fake::new(Ok(RELEASE.into()));
        let outcome = drive(opts(false, true), &fake, "0.7.1", "/home/u/bin/monkeyshell", "");
        assert_eq!(outcome.code, EXIT_FAILED);
        assert!(outcome.out.contains("github.com/SimioDev/monkeyshell/releases"));
        assert!(fake.calls.borrow().is_empty());
    }

    #[test]
    fn a_bad_checksum_stops_before_extracting() {
        let mut fake = Fake::new(Ok(RELEASE.into()));
        fake.checksum_ok = false;
        let outcome = drive(opts(false, true), &fake, "0.7.1", "/home/u/.local/bin/monkeyshell", "");
        assert_eq!(outcome.code, EXIT_FAILED);
        assert!(!fake.calls.borrow().iter().any(|call| call.starts_with("run tar") || call.starts_with("run ./install.sh")));
    }

    #[test]
    fn a_network_failure_is_reported_not_a_panic() {
        let fake = Fake::new(Err("offline".into()));
        let outcome = drive(opts(true, false), &fake, "0.7.1", "/home/u/.local/bin/monkeyshell", "");
        assert_eq!(outcome.code, EXIT_FAILED);
        assert!(outcome.err.contains("offline"));
    }
}
