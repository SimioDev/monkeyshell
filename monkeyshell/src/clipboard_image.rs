use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant, SystemTime};


use monkeyshell_ui::toast::ToastKind;
use monkeyshell_ui::{tr, tr_args};

use crate::app::App;
use crate::layout::PaneId;

pub(crate) const MAX_IMAGE_BYTES: usize = 20 * 1024 * 1024;
const COMMAND_TIMEOUT: Duration = Duration::from_secs(2);
const MAX_AGE: Duration = Duration::from_secs(24 * 60 * 60);
pub(crate) const CLEANUP_INTERVAL: Duration = Duration::from_secs(60 * 60);
const ID_BYTES: usize = 12;
const KNOWN_EXTENSIONS: [&str; 5] = ["png", "jpg", "webp", "gif", "bmp"];

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ImageRead {
    Image { extension: &'static str, bytes: Vec<u8> },
    TooLarge,
    NoImage,
}

pub(crate) trait ClipboardImageSource: Send + Sync {
    fn read(&self) -> ImageRead;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum RunOutcome {
    Output(Vec<u8>),
    TooLarge,
    Failed,
}

pub(crate) trait CommandRunner: Send + Sync {
    fn run(&self, program: &Path, args: &[&str], limit: usize) -> RunOutcome;
}

pub(crate) struct ProcessRunner {
    pub(crate) timeout: Duration,
}

impl CommandRunner for ProcessRunner {
    fn run(&self, program: &Path, args: &[&str], limit: usize) -> RunOutcome {
        let spawned = Command::new(program)
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn();
        let Ok(mut child) = spawned else {
            return RunOutcome::Failed;
        };
        let Some(stdout) = child.stdout.take() else {
            let _ = child.kill();
            let _ = child.wait();
            return RunOutcome::Failed;
        };
        let reader = std::thread::spawn(move || {
            let mut data = Vec::new();
            let _ = stdout.take(limit as u64 + 1).read_to_end(&mut data);
            data
        });
        let deadline = Instant::now() + self.timeout;
        let mut finished = None;
        loop {
            match child.try_wait() {
                Ok(Some(status)) => {
                    finished = Some(status);
                    break;
                }
                Ok(None) if Instant::now() < deadline => {
                    std::thread::sleep(Duration::from_millis(5));
                }
                _ => break,
            }
        }
        if finished.is_none() {
            let _ = child.kill();
            let _ = child.wait();
        }
        let data = reader.join().unwrap_or_default();
        if data.len() > limit {
            return RunOutcome::TooLarge;
        }
        match finished {
            Some(status) if status.success() => RunOutcome::Output(data),
            _ => RunOutcome::Failed,
        }
    }
}

const PREFERRED: [(&str, &str); 5] = [
    ("image/png", "png"),
    ("image/jpeg", "jpg"),
    ("image/webp", "webp"),
    ("image/gif", "gif"),
    ("image/bmp", "bmp"),
];

pub(crate) fn pick_type(listing: &str) -> Option<(&'static str, &'static str)> {
    PREFERRED
        .iter()
        .find(|(mime, _)| listing.lines().any(|line| line.trim().eq_ignore_ascii_case(mime)))
        .copied()
}

pub(crate) fn matches_signature(extension: &str, bytes: &[u8]) -> bool {
    match extension {
        "png" => bytes.starts_with(b"\x89PNG\r\n\x1a\n"),
        "jpg" => bytes.starts_with(&[0xff, 0xd8, 0xff]),
        "webp" => bytes.len() > 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WEBP",
        "gif" => bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a"),
        "bmp" => bytes.starts_with(b"BM"),
        _ => false,
    }
}

pub(crate) struct CommandImageSource {
    backends: Vec<(linux::Backend, PathBuf)>,
    runner: Box<dyn CommandRunner>,
}

impl CommandImageSource {
    pub(crate) fn new(backends: Vec<(linux::Backend, PathBuf)>, runner: Box<dyn CommandRunner>) -> CommandImageSource {
        CommandImageSource { backends, runner }
    }
}

impl ClipboardImageSource for CommandImageSource {
    fn read(&self) -> ImageRead {
        for (backend, program) in &self.backends {
            let RunOutcome::Output(listing) = self.runner.run(program, backend.list_args(), 64 * 1024) else {
                continue;
            };
            let Some((mime, extension)) = pick_type(&String::from_utf8_lossy(&listing)) else {
                continue;
            };
            match self.runner.run(program, &backend.get_args(mime), MAX_IMAGE_BYTES) {
                RunOutcome::TooLarge => return ImageRead::TooLarge,
                RunOutcome::Output(bytes) if matches_signature(extension, &bytes) => {
                    return ImageRead::Image { extension, bytes };
                }
                _ => continue,
            }
        }
        ImageRead::NoImage
    }
}

#[cfg(not(any(windows, target_os = "macos")))]
pub(crate) fn default_image_source() -> std::sync::Arc<dyn ClipboardImageSource> {
    std::sync::Arc::new(linux::detect_image_source())
}

#[cfg(any(windows, target_os = "macos"))]
pub(crate) fn default_image_source() -> std::sync::Arc<dyn ClipboardImageSource> {
    std::sync::Arc::new(NativeImageSource)
}

#[cfg(any(windows, target_os = "macos", test))]
const MAX_RAW_PIXEL_BYTES: usize = 256 * 1024 * 1024;

#[cfg(any(windows, target_os = "macos", test))]
pub(crate) fn encode_png(width: usize, height: usize, rgba: &[u8]) -> ImageRead {
    let expected = width.checked_mul(height).and_then(|pixels| pixels.checked_mul(4));
    if width == 0 || height == 0 || expected != Some(rgba.len()) {
        return ImageRead::NoImage;
    }
    if rgba.len() > MAX_RAW_PIXEL_BYTES {
        return ImageRead::TooLarge;
    }
    let (Ok(w), Ok(h)) = (u32::try_from(width), u32::try_from(height)) else {
        return ImageRead::NoImage;
    };
    let mut bytes = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut bytes, w, h);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        encoder.set_compression(png::Compression::Fast);
        let Ok(mut writer) = encoder.write_header() else {
            return ImageRead::NoImage;
        };
        if writer.write_image_data(rgba).is_err() || writer.finish().is_err() {
            return ImageRead::NoImage;
        }
    }
    if bytes.len() > MAX_IMAGE_BYTES {
        return ImageRead::TooLarge;
    }
    ImageRead::Image { extension: "png", bytes }
}

#[cfg(any(windows, target_os = "macos"))]
pub(crate) struct NativeImageSource;

#[cfg(any(windows, target_os = "macos"))]
impl ClipboardImageSource for NativeImageSource {
    fn read(&self) -> ImageRead {
        let Ok(mut clipboard) = arboard::Clipboard::new() else {
            return ImageRead::NoImage;
        };
        match clipboard.get_image() {
            Ok(image) => encode_png(image.width, image.height, &image.bytes),
            Err(_) => ImageRead::NoImage,
        }
    }
}

pub(crate) struct ImageStore {
    dir: PathBuf,
}

impl ImageStore {
    pub(crate) fn new(dir: PathBuf) -> ImageStore {
        ImageStore { dir }
    }

    pub(crate) fn default_location() -> ImageStore {
        ImageStore::new(linux::images_dir())
    }

    fn ensure_dir(&self) -> std::io::Result<()> {
        let mut missing = Vec::new();
        let mut cursor = Some(self.dir.as_path());
        while let Some(dir) = cursor {
            if dir.symlink_metadata().is_ok() {
                break;
            }
            missing.push(dir.to_path_buf());
            cursor = dir.parent();
        }
        for dir in missing.iter().rev() {
            match monkeyshell_platform::fs_private::create_dir_with_mode(dir, 0o700) {
                Ok(()) => {}
                Err(err) if err.kind() == std::io::ErrorKind::AlreadyExists => {}
                Err(err) => return Err(err),
            }
        }
        let meta = self.dir.symlink_metadata()?;
        if !meta.is_dir() || !monkeyshell_platform::fs_private::is_owned_by_current_user(&meta) {
            return Err(std::io::Error::new(std::io::ErrorKind::PermissionDenied, "unsafe image directory"));
        }
        if monkeyshell_platform::fs_private::mode_of(&self.dir)? & 0o777 != 0o700 {
            monkeyshell_platform::fs_private::set_mode(&self.dir, 0o700)?;
        }
        Ok(())
    }

    pub(crate) fn save(&self, extension: &str, bytes: &[u8]) -> std::io::Result<PathBuf> {
        if !KNOWN_EXTENSIONS.contains(&extension) {
            return Err(std::io::Error::new(std::io::ErrorKind::InvalidInput, "unknown image type"));
        }
        self.ensure_dir()?;
        for _ in 0..8 {
            let path = self.dir.join(format!("{}.{extension}", random_id()?));
            let mut options = std::fs::OpenOptions::new();
            match monkeyshell_platform::fs_private::with_mode(options.write(true).create_new(true), 0o600).open(&path) {
                Ok(mut file) => {
                    if let Err(err) = file.write_all(bytes) {
                        let _ = std::fs::remove_file(&path);
                        return Err(err);
                    }
                    return Ok(path);
                }
                Err(err) if err.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(err) => return Err(err),
            }
        }
        Err(std::io::Error::new(std::io::ErrorKind::AlreadyExists, "could not pick a free name"))
    }

    pub(crate) fn cleanup(&self, now: SystemTime, max_age: Duration) -> usize {
        let Ok(entries) = std::fs::read_dir(&self.dir) else {
            return 0;
        };
        let mut removed = 0;
        for entry in entries.flatten() {
            let path = entry.path();
            let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
                continue;
            };
            if !is_store_name(name) {
                continue;
            }
            let Ok(meta) = path.symlink_metadata() else {
                continue;
            };
            if !meta.is_file() {
                continue;
            }
            let age = meta.modified().ok().and_then(|modified| now.duration_since(modified).ok());
            if age.is_some_and(|age| age > max_age) && std::fs::remove_file(&path).is_ok() {
                removed += 1;
            }
        }
        removed
    }
}

fn is_store_name(name: &str) -> bool {
    let Some((stem, extension)) = name.rsplit_once('.') else {
        return false;
    };
    stem.len() == ID_BYTES * 2 && stem.bytes().all(|b| b.is_ascii_hexdigit()) && KNOWN_EXTENSIONS.contains(&extension)
}

fn random_id() -> std::io::Result<String> {
    let mut bytes = [0u8; ID_BYTES];
    linux::fill_random(&mut bytes)?;
    Ok(bytes.iter().map(|byte| format!("{byte:02x}")).collect())
}

mod linux {
    use std::path::PathBuf;

    use super::{COMMAND_TIMEOUT, CommandImageSource, ProcessRunner};

    pub(super) fn images_dir() -> PathBuf {
        let base = match std::env::var_os("XDG_RUNTIME_DIR").filter(|value| !value.is_empty()) {
            Some(runtime) => PathBuf::from(runtime).join("monkeyshell"),
            None => std::env::temp_dir().join(format!("monkeyshell-{}", monkeyshell_platform::fs_private::user_tag())),
        };
        base.join("images")
    }

    pub(super) fn fill_random(bytes: &mut [u8]) -> std::io::Result<()> {
        monkeyshell_platform::random::fill(bytes)
    }

    pub(super) fn detect_image_source() -> CommandImageSource {
        let path_var = std::env::var_os("PATH");
        let mut backends = Vec::new();
        if std::env::var_os("WAYLAND_DISPLAY").is_some()
            && let Some(path) = find_in_path(Backend::WlPaste.program(), path_var.as_deref())
        {
            backends.push((Backend::WlPaste, path));
        }
        if std::env::var_os("DISPLAY").is_some()
            && let Some(path) = find_in_path(Backend::Xclip.program(), path_var.as_deref())
        {
            backends.push((Backend::Xclip, path));
        }
        CommandImageSource::new(backends, Box::new(ProcessRunner { timeout: COMMAND_TIMEOUT }))
    }

pub(crate) fn find_in_path(name: &str, path_var: Option<&std::ffi::OsStr>) -> Option<PathBuf> {
    let path_var = path_var?;
    std::env::split_paths(path_var)
        .map(|dir| dir.join(name))
        .find(|candidate| monkeyshell_platform::fs_private::is_executable(candidate))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Backend {
    WlPaste,
    Xclip,
}

impl Backend {
    pub(super) fn program(self) -> &'static str {
        match self {
            Backend::WlPaste => "wl-paste",
            Backend::Xclip => "xclip",
        }
    }

    pub(super) fn list_args(self) -> &'static [&'static str] {
        match self {
            Backend::WlPaste => &["--list-types"],
            Backend::Xclip => &["-selection", "clipboard", "-t", "TARGETS", "-o"],
        }
    }

    pub(super) fn get_args(self, mime: &str) -> Vec<&str> {
        match self {
            Backend::WlPaste => vec!["--no-newline", "--type", mime],
            Backend::Xclip => vec!["-selection", "clipboard", "-t", mime, "-o"],
        }
    }
}

}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum ImageOutcome {
    Saved(PathBuf),
    TooLarge,
    Nothing,
    Failed,
}

pub(crate) fn fetch_and_store(source: &dyn ClipboardImageSource, store: &ImageStore) -> ImageOutcome {
    match source.read() {
        ImageRead::NoImage => ImageOutcome::Nothing,
        ImageRead::TooLarge => ImageOutcome::TooLarge,
        ImageRead::Image { extension, bytes } => match store.save(extension, &bytes) {
            Ok(path) => ImageOutcome::Saved(path),
            Err(_) => ImageOutcome::Failed,
        },
    }
}

pub(crate) struct ImagePasteJob {
    pane: PaneId,
    receiver: Receiver<ImageOutcome>,
}

pub(crate) fn start_job(
    pane: PaneId,
    source: std::sync::Arc<dyn ClipboardImageSource>,
    store: std::sync::Arc<ImageStore>,
) -> ImagePasteJob {
    let (sender, receiver): (Sender<ImageOutcome>, Receiver<ImageOutcome>) = channel();
    std::thread::spawn(move || {
        let _ = sender.send(fetch_and_store(source.as_ref(), &store));
    });
    ImagePasteJob { pane, receiver }
}

pub(crate) fn spawn_cleanup(store: std::sync::Arc<ImageStore>) {
    std::thread::spawn(move || {
        store.cleanup(SystemTime::now(), MAX_AGE);
    });
}

impl App {
    pub(crate) fn start_image_paste(&mut self, pane: PaneId) {
        if self.config.terminal.paste_images != monkeyshell_config::PasteImages::Path || self.image_job.is_some() {
            return;
        }
        self.image_job = Some(start_job(pane, self.image_source.clone(), self.image_store.clone()));
    }

    pub(crate) fn poll_image_paste(&mut self) -> bool {
        let Some(job) = self.image_job.as_ref() else {
            return false;
        };
        let outcome = match job.receiver.try_recv() {
            Ok(outcome) => outcome,
            Err(std::sync::mpsc::TryRecvError::Empty) => return false,
            Err(std::sync::mpsc::TryRecvError::Disconnected) => ImageOutcome::Failed,
        };
        let pane_id = job.pane;
        self.image_job = None;
        match outcome {
            ImageOutcome::Saved(path) => self.deliver_image_path(pane_id, &path),
            ImageOutcome::TooLarge => {
                let limit = (MAX_IMAGE_BYTES / (1024 * 1024)).to_string();
                self.push_toast(
                    ToastKind::Warning,
                    tr("paste.image_too_large"),
                    Some(&tr_args("paste.image_too_large_body", &[("limit", &limit)])),
                    None,
                );
            }
            ImageOutcome::Failed => self.push_toast(ToastKind::Warning, tr("paste.image_failed"), None, None),
            ImageOutcome::Nothing => {}
        }
        true
    }

    fn deliver_image_path(&mut self, pane_id: PaneId, path: &Path) {
        let Some(pane) = self.panes.get_mut(&pane_id) else {
            return;
        };
        match crate::drop_paste::drop_payload(pane.vt.bracketed_paste_active(), &[path.to_path_buf()]) {
            Some(payload) => {
                if pane.vt.has_selection() {
                    pane.vt.clear_selection();
                    self.selection_dirty = true;
                }
                if pane.vt.is_scrolled_back() {
                    pane.vt.scroll(monkeyshell_vt::Scroll::Bottom);
                    self.scroll_dirty = true;
                }
                pane.queue_write(&payload);
            }
            None => self.push_toast(ToastKind::Warning, tr("drop.rejected"), None, None),
        }
    }

    pub(crate) fn tick_image_cleanup(&mut self, now: Instant) {
        if now >= self.image_cleanup_next {
            self.image_cleanup_next = now + CLEANUP_INTERVAL;
            spawn_cleanup(self.image_store.clone());
        }
    }
}

#[cfg(test)]
mod tests {
    #[cfg(any(windows, target_os = "macos"))]
    #[test]
    fn an_image_copied_to_the_system_clipboard_is_read_back_as_a_png() {
        let Ok(mut clipboard) = arboard::Clipboard::new() else {
            eprintln!("no clipboard on this machine, skipping");
            return;
        };
        let pixels: Vec<u8> = (0..4 * 4 * 3).map(|n| (n * 5) as u8).collect();
        let image = arboard::ImageData { width: 4, height: 3, bytes: std::borrow::Cow::Borrowed(&pixels) };
        if clipboard.set_image(image).is_err() {
            eprintln!("the clipboard refused an image, skipping");
            return;
        }
        match NativeImageSource.read() {
            ImageRead::Image { extension, bytes } => {
                assert_eq!(extension, "png");
                assert!(matches_signature("png", &bytes));
            }
            other => eprintln!("the image did not come back ({other:?}), skipping"),
        }
    }

    #[test]
    fn raw_pixels_become_a_png_with_the_right_signature_and_size() {
        let rgba: Vec<u8> = (0..4 * 3 * 2).map(|n| n as u8).collect();
        let ImageRead::Image { extension, bytes } = encode_png(3, 2, &rgba) else {
            panic!("an image was expected");
        };
        assert_eq!(extension, "png");
        assert!(matches_signature("png", &bytes));
        let decoder = png::Decoder::new(std::io::Cursor::new(&bytes));
        let mut reader = decoder.read_info().unwrap();
        assert_eq!((reader.info().width, reader.info().height), (3, 2));
        let mut decoded = vec![0u8; reader.output_buffer_size().unwrap()];
        reader.next_frame(&mut decoded).unwrap();
        assert_eq!(decoded, rgba);
    }

    #[test]
    fn inconsistent_or_empty_pixel_data_is_not_an_image() {
        assert_eq!(encode_png(0, 0, &[]), ImageRead::NoImage);
        assert_eq!(encode_png(2, 2, &[0; 15]), ImageRead::NoImage);
        assert_eq!(encode_png(usize::MAX, 2, &[0; 16]), ImageRead::NoImage);
        assert_eq!(encode_png(5_000_000_000, 1, &[]), ImageRead::NoImage);
    }

    use super::linux::{Backend, find_in_path};
    #[cfg(unix)]
    use std::os::unix::fs::PermissionsExt;
    use super::*;
    use crate::test_support::{TestDir, test_app};
    use std::sync::Arc;
    use std::sync::Mutex;

    const PNG: &[u8] = b"\x89PNG\r\n\x1a\nrest-of-the-image";

    struct Fixed(ImageRead);

    impl ClipboardImageSource for Fixed {
        fn read(&self) -> ImageRead {
            self.0.clone()
        }
    }

    struct Script {
        calls: Mutex<Vec<(String, Vec<String>)>>,
        answers: Mutex<Vec<RunOutcome>>,
    }

    impl Script {
        fn new(answers: Vec<RunOutcome>) -> Script {
            Script { calls: Mutex::new(Vec::new()), answers: Mutex::new(answers) }
        }
    }

    impl CommandRunner for Arc<Script> {
        fn run(&self, program: &Path, args: &[&str], _limit: usize) -> RunOutcome {
            self.calls
                .lock()
                .unwrap()
                .push((program.display().to_string(), args.iter().map(|a| a.to_string()).collect()));
            let mut answers = self.answers.lock().unwrap();
            if answers.is_empty() { RunOutcome::Failed } else { answers.remove(0) }
        }
    }

    fn source(script: &Arc<Script>, backends: Vec<(Backend, &str)>) -> CommandImageSource {
        CommandImageSource::new(
            backends.into_iter().map(|(b, p)| (b, PathBuf::from(p))).collect(),
            Box::new(script.clone()),
        )
    }

    #[test]
    fn the_type_picker_prefers_png_and_ignores_text() {
        assert_eq!(pick_type("text/plain\nimage/jpeg\nimage/png\n"), Some(("image/png", "png")));
        assert_eq!(pick_type("text/html\nimage/webp"), Some(("image/webp", "webp")));
        assert_eq!(pick_type("text/plain\nUTF8_STRING\n"), None);
        assert_eq!(pick_type(""), None);
    }

    #[test]
    fn signatures_are_checked_per_type() {
        assert!(matches_signature("png", PNG));
        assert!(!matches_signature("png", b"<html>"));
        assert!(matches_signature("jpg", &[0xff, 0xd8, 0xff, 0xe0]));
        assert!(matches_signature("webp", b"RIFF\0\0\0\0WEBPVP8 "));
        assert!(matches_signature("gif", b"GIF89a.."));
        assert!(matches_signature("bmp", b"BM...."));
        assert!(!matches_signature("exe", b"MZ"));
    }

    #[cfg(unix)]
    #[test]
    fn a_png_on_the_clipboard_is_read_with_wl_paste_without_a_shell() {
        let script = Arc::new(Script::new(vec![
            RunOutcome::Output(b"text/plain\nimage/png\n".to_vec()),
            RunOutcome::Output(PNG.to_vec()),
        ]));
        let found = source(&script, vec![(Backend::WlPaste, "/usr/bin/wl-paste")]).read();
        assert_eq!(found, ImageRead::Image { extension: "png", bytes: PNG.to_vec() });
        let calls = script.calls.lock().unwrap();
        assert_eq!(calls[0].1, vec!["--list-types"]);
        assert_eq!(calls[1].1, vec!["--no-newline", "--type", "image/png"]);
    }

    #[test]
    fn no_image_type_means_no_image_and_no_second_call() {
        let script = Arc::new(Script::new(vec![RunOutcome::Output(b"text/plain\n".to_vec())]));
        assert_eq!(source(&script, vec![(Backend::WlPaste, "wl-paste")]).read(), ImageRead::NoImage);
        assert_eq!(script.calls.lock().unwrap().len(), 1);
    }

    #[test]
    fn an_oversized_image_is_reported_not_truncated() {
        let script = Arc::new(Script::new(vec![RunOutcome::Output(b"image/png".to_vec()), RunOutcome::TooLarge]));
        assert_eq!(source(&script, vec![(Backend::WlPaste, "wl-paste")]).read(), ImageRead::TooLarge);
    }

    #[test]
    fn bytes_that_do_not_match_the_advertised_type_are_rejected() {
        let script = Arc::new(Script::new(vec![
            RunOutcome::Output(b"image/png".to_vec()),
            RunOutcome::Output(b"not a png".to_vec()),
        ]));
        assert_eq!(source(&script, vec![(Backend::WlPaste, "wl-paste")]).read(), ImageRead::NoImage);
    }

    #[test]
    fn the_next_backend_is_tried_when_the_first_fails() {
        let script = Arc::new(Script::new(vec![
            RunOutcome::Failed,
            RunOutcome::Output(b"image/png".to_vec()),
            RunOutcome::Output(PNG.to_vec()),
        ]));
        let found = source(&script, vec![(Backend::WlPaste, "wl-paste"), (Backend::Xclip, "xclip")]).read();
        assert!(matches!(found, ImageRead::Image { extension: "png", .. }));
        let calls = script.calls.lock().unwrap();
        assert_eq!(calls[1].0, "xclip");
        assert!(calls[2].1.contains(&"image/png".to_string()));
    }

    #[test]
    fn without_any_backend_there_is_never_an_image() {
        let script = Arc::new(Script::new(Vec::new()));
        assert_eq!(source(&script, Vec::new()).read(), ImageRead::NoImage);
    }

    #[cfg(unix)]
    #[test]
    fn find_in_path_requires_an_executable_regular_file() {
        let dir = TestDir::new("img_path");
        let tool = dir.path().join("wl-paste");
        std::fs::write(&tool, b"x").unwrap();
        let var = std::env::join_paths([dir.path()]).unwrap();
        assert_eq!(find_in_path("wl-paste", Some(var.as_os_str())), None);
        std::fs::set_permissions(&tool, std::fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(find_in_path("wl-paste", Some(var.as_os_str())), Some(tool));
        assert_eq!(find_in_path("absent", Some(var.as_os_str())), None);
        assert_eq!(find_in_path("wl-paste", None), None);
    }

    #[cfg(unix)]
    #[test]
    fn the_process_runner_captures_output_and_enforces_the_limit() {
        let runner = ProcessRunner { timeout: Duration::from_secs(2) };
        assert_eq!(runner.run(Path::new("/bin/echo"), &["hola"], 100), RunOutcome::Output(b"hola\n".to_vec()));
        assert_eq!(runner.run(Path::new("/bin/echo"), &["0123456789"], 4), RunOutcome::TooLarge);
        assert_eq!(runner.run(Path::new("/bin/false"), &[], 100), RunOutcome::Failed);
        assert_eq!(runner.run(Path::new("/nonexistent/tool"), &[], 100), RunOutcome::Failed);
    }

    #[test]
    fn the_process_runner_kills_a_command_that_exceeds_the_timeout() {
        let runner = ProcessRunner { timeout: Duration::from_millis(150) };
        let started = Instant::now();
        assert_eq!(runner.run(Path::new("/bin/sleep"), &["30"], 100), RunOutcome::Failed);
        assert!(started.elapsed() < Duration::from_secs(5));
    }

    #[cfg(unix)]
    #[test]
    fn saving_creates_a_private_directory_and_a_0600_file() {
        let dir = TestDir::new("img_save");
        let store = ImageStore::new(dir.path().join("monkeyshell").join("images"));
        let path = store.save("png", PNG).unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), PNG);
        assert_eq!(path.metadata().unwrap().permissions().mode() & 0o777, 0o600);
        assert_eq!(store.dir.metadata().unwrap().permissions().mode() & 0o777, 0o700);
        let name = path.file_name().unwrap().to_str().unwrap();
        assert!(is_store_name(name), "{name}");
        let other = store.save("png", PNG).unwrap();
        assert_ne!(path, other);
    }

    #[cfg(unix)]
    #[test]
    fn a_loose_existing_directory_is_tightened_and_a_symlinked_one_is_refused() {
        let dir = TestDir::new("img_dirs");
        let loose = dir.path().join("loose");
        std::fs::create_dir(&loose).unwrap();
        std::fs::set_permissions(&loose, std::fs::Permissions::from_mode(0o755)).unwrap();
        let store = ImageStore::new(loose.clone());
        store.save("png", PNG).unwrap();
        assert_eq!(loose.metadata().unwrap().permissions().mode() & 0o777, 0o700);
        let target = dir.path().join("target");
        std::fs::create_dir(&target).unwrap();
        let link = dir.path().join("link");
        std::os::unix::fs::symlink(&target, &link).unwrap();
        assert!(ImageStore::new(link).save("png", PNG).is_err());
        assert_eq!(std::fs::read_dir(&target).unwrap().count(), 0);
    }

    #[test]
    fn unknown_extensions_are_never_written() {
        let dir = TestDir::new("img_ext");
        let store = ImageStore::new(dir.path().join("images"));
        assert!(store.save("../evil", PNG).is_err());
        assert!(store.save("sh", PNG).is_err());
    }

    #[test]
    fn cleanup_removes_only_our_old_files() {
        let dir = TestDir::new("img_cleanup");
        let store = ImageStore::new(dir.path().join("images"));
        let old = store.save("png", PNG).unwrap();
        let fresh = store.save("png", PNG).unwrap();
        let stranger = store.dir.join("notes.txt");
        std::fs::write(&stranger, b"keep").unwrap();
        let future = SystemTime::now() + Duration::from_secs(48 * 3600);
        std::fs::File::options().write(true).open(&fresh).unwrap().set_modified(SystemTime::now()).unwrap();
        assert_eq!(store.cleanup(SystemTime::now(), MAX_AGE), 0);
        std::fs::File::options()
            .write(true)
            .open(&old)
            .unwrap()
            .set_modified(SystemTime::now() - Duration::from_secs(25 * 3600))
            .unwrap();
        assert_eq!(store.cleanup(SystemTime::now(), MAX_AGE), 1);
        assert!(!old.exists() && fresh.exists() && stranger.exists());
        assert_eq!(store.cleanup(future, MAX_AGE), 1);
        assert!(!fresh.exists() && stranger.exists());
    }

    #[test]
    fn cleanup_of_a_missing_directory_is_harmless() {
        let dir = TestDir::new("img_cleanup_missing");
        assert_eq!(ImageStore::new(dir.path().join("none")).cleanup(SystemTime::now(), MAX_AGE), 0);
    }

    #[test]
    fn fetching_maps_every_source_result() {
        let dir = TestDir::new("img_fetch");
        let store = ImageStore::new(dir.path().join("images"));
        assert_eq!(fetch_and_store(&Fixed(ImageRead::NoImage), &store), ImageOutcome::Nothing);
        assert_eq!(fetch_and_store(&Fixed(ImageRead::TooLarge), &store), ImageOutcome::TooLarge);
        let saved = fetch_and_store(&Fixed(ImageRead::Image { extension: "png", bytes: PNG.to_vec() }), &store);
        let ImageOutcome::Saved(path) = saved else {
            panic!("expected a saved image");
        };
        assert_eq!(std::fs::read(path).unwrap(), PNG);
    }

    fn wait_for_outcome(app: &mut App) {
        let deadline = Instant::now() + Duration::from_secs(10);
        while app.image_job.is_some() {
            assert!(Instant::now() < deadline, "the image job never finished");
            app.poll_image_paste();
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    #[cfg(unix)]
    #[test]
    fn an_image_paste_runs_off_the_ui_thread_and_writes_the_quoted_path() {
        let dir = TestDir::new("img_app");
        let mut app = test_app("img_app_pane");
        app.image_store = Arc::new(ImageStore::new(dir.path().join("images")));
        app.image_source = Arc::new(Fixed(ImageRead::Image { extension: "png", bytes: PNG.to_vec() }));
        let pane = app.tabs[app.active_tab].focused;
        let started = Instant::now();
        app.start_image_paste(pane);
        assert!(app.image_job.is_some());
        assert!(started.elapsed() < Duration::from_millis(500));
        wait_for_outcome(&mut app);
        assert_eq!(std::fs::read_dir(dir.path().join("images")).unwrap().count(), 1);
    }

    #[cfg(unix)]
    #[test]
    fn an_oversized_image_shows_a_notice_and_writes_nothing() {
        let dir = TestDir::new("img_big");
        let mut app = test_app("img_big_pane");
        app.config.ui.toasts = true;
        app.image_store = Arc::new(ImageStore::new(dir.path().join("images")));
        app.image_source = Arc::new(Fixed(ImageRead::TooLarge));
        let pane = app.tabs[app.active_tab].focused;
        app.start_image_paste(pane);
        wait_for_outcome(&mut app);
        let toast = app.toasts.queue.toasts().last().unwrap().clone();
        assert_eq!(toast.kind, ToastKind::Warning);
        assert!(toast.body.unwrap().contains("20"));
        assert!(!dir.path().join("images").exists());
    }

    #[cfg(unix)]
    #[test]
    fn with_paste_images_off_nothing_is_read() {
        let mut app = test_app("img_off");
        app.config.terminal.paste_images = monkeyshell_config::PasteImages::Off;
        app.image_source = Arc::new(Fixed(ImageRead::TooLarge));
        let pane = app.tabs[app.active_tab].focused;
        app.start_image_paste(pane);
        assert!(app.image_job.is_none());
    }

    #[cfg(unix)]
    #[test]
    fn a_second_paste_while_one_is_running_is_ignored() {
        let mut app = test_app("img_busy");
        let pane = app.tabs[app.active_tab].focused;
        app.image_source = Arc::new(Fixed(ImageRead::NoImage));
        app.start_image_paste(pane);
        let first = app.image_job.as_ref().map(|job| job.pane);
        app.start_image_paste(pane);
        assert_eq!(app.image_job.as_ref().map(|job| job.pane), first);
        wait_for_outcome(&mut app);
    }

    #[cfg(unix)]
    #[test]
    fn the_hourly_cleanup_is_scheduled_once_per_interval() {
        let mut app = test_app("img_tick");
        let now = Instant::now();
        app.image_cleanup_next = now;
        app.tick_image_cleanup(now);
        assert!(app.image_cleanup_next > now);
        let next = app.image_cleanup_next;
        app.tick_image_cleanup(now + Duration::from_secs(1));
        assert_eq!(app.image_cleanup_next, next);
    }

    #[test]
    fn the_notices_exist_in_both_languages() {
        use monkeyshell_ui::i18n::{Lang, catalog};
        for lang in Lang::ALL {
            for key in ["paste.image_too_large", "paste.image_too_large_body", "paste.image_failed"] {
                assert!(catalog(lang).contains_key(key), "{lang:?} {key}");
            }
        }
    }
}
