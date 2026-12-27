use std::collections::HashSet;
use std::fmt;
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

use zip::write::SimpleFileOptions;
use zip::result::ZipError;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

const MAX_ENTRIES: usize = 200;
const MAX_FILE_BYTES: u64 = 5 * 1024 * 1024;
const MAX_TOTAL_BYTES: u64 = 20 * 1024 * 1024;
const SYMLINK_MODE: u32 = 0o120000;
const FILE_TYPE_MASK: u32 = 0o170000;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ArchiveError {
    Io(String),
    Zip(String),
    UnsafePath(String),
    Symlink(String),
    Encrypted(String),
    Duplicate(String),
    TooManyEntries,
    TooLarge,
    MissingManifest,
}

impl fmt::Display for ArchiveError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ArchiveError::Io(message) => write!(f, "file error: {message}"),
            ArchiveError::Zip(message) => write!(f, "not a valid plugin archive: {message}"),
            ArchiveError::UnsafePath(path) => write!(f, "archive entry `{path}` would escape the plugin folder"),
            ArchiveError::Symlink(path) => write!(f, "archive entry `{path}` is a symbolic link"),
            ArchiveError::Encrypted(path) => write!(f, "archive entry `{path}` is encrypted"),
            ArchiveError::Duplicate(path) => write!(f, "archive contains `{path}` more than once"),
            ArchiveError::TooManyEntries => write!(f, "archive has more than {MAX_ENTRIES} entries"),
            ArchiveError::TooLarge => write!(f, "archive is larger than the allowed size"),
            ArchiveError::MissingManifest => write!(f, "archive does not contain a plugin.toml"),
        }
    }
}

impl std::error::Error for ArchiveError {}

impl From<io::Error> for ArchiveError {
    fn from(err: io::Error) -> Self {
        ArchiveError::Io(err.to_string())
    }
}

impl From<zip::result::ZipError> for ArchiveError {
    fn from(err: zip::result::ZipError) -> Self {
        ArchiveError::Zip(err.to_string())
    }
}

fn entry_label(entry: &zip::read::ZipFile<'_, File>) -> String {
    String::from_utf8_lossy(entry.name_raw()).into_owned()
}

fn common_top_folder(names: &[PathBuf]) -> Option<PathBuf> {
    let first = names.first()?.components().next()?;
    let all_share = names.iter().all(|name| {
        let mut parts = name.components();
        parts.next() == Some(first) && parts.next().is_some()
    });
    all_share.then(|| PathBuf::from(first.as_os_str()))
}

pub fn extract(archive: &Path, dest: &Path) -> Result<(), ArchiveError> {
    let mut zip = ZipArchive::new(File::open(archive)?)?;
    if zip.len() > MAX_ENTRIES {
        return Err(ArchiveError::TooManyEntries);
    }
    let mut names = Vec::with_capacity(zip.len());
    let mut seen = HashSet::new();
    let mut declared_total: u64 = 0;
    for index in 0..zip.len() {
        let entry = match zip.by_index(index) {
            Ok(entry) => entry,
            Err(ZipError::UnsupportedArchive(reason)) if reason.to_lowercase().contains("password") => {
                let label = format!("#{index}");
                return Err(ArchiveError::Encrypted(label));
            }
            Err(err) => return Err(err.into()),
        };
        if entry.encrypted() {
            return Err(ArchiveError::Encrypted(entry_label(&entry)));
        }
        let raw_name = entry.name_raw();
        if raw_name.first().is_some_and(|byte| matches!(byte, b'/' | b'\\')) || raw_name.contains(&b'\\') {
            return Err(ArchiveError::UnsafePath(entry_label(&entry)));
        }
        let name = entry
            .enclosed_name()
            .ok_or_else(|| ArchiveError::UnsafePath(entry_label(&entry)))?;
        if entry.unix_mode().is_some_and(|mode| mode & FILE_TYPE_MASK == SYMLINK_MODE) {
            return Err(ArchiveError::Symlink(entry_label(&entry)));
        }
        if !seen.insert(name.clone()) {
            return Err(ArchiveError::Duplicate(name.to_string_lossy().into_owned()));
        }
        if entry.size() > MAX_FILE_BYTES {
            return Err(ArchiveError::TooLarge);
        }
        declared_total = declared_total.saturating_add(entry.size());
        names.push(name);
    }
    if declared_total > MAX_TOTAL_BYTES {
        return Err(ArchiveError::TooLarge);
    }
    let strip = if names.iter().any(|name| name == Path::new("plugin.toml")) {
        None
    } else {
        common_top_folder(&names)
    };

    fs::create_dir_all(dest)?;
    let mut written_total: u64 = 0;
    for (index, name) in names.into_iter().enumerate() {
        let mut entry = zip.by_index(index)?;
        let relative = match &strip {
            Some(prefix) => name.strip_prefix(prefix).map(Path::to_path_buf).unwrap_or(name),
            None => name,
        };
        if relative.as_os_str().is_empty() {
            continue;
        }
        let target = dest.join(&relative);
        if entry.is_dir() {
            fs::create_dir_all(&target)?;
            continue;
        }
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent)?;
        }
        let mut limited = (&mut entry).take(MAX_FILE_BYTES + 1);
        let mut out = File::create(&target)?;
        let copied = io::copy(&mut limited, &mut out)?;
        out.flush()?;
        written_total += copied;
        if copied > MAX_FILE_BYTES || written_total > MAX_TOTAL_BYTES {
            return Err(ArchiveError::TooLarge);
        }
        let executable = entry.unix_mode().is_some_and(|mode| mode & 0o111 != 0);
        monkeyshell_platform::fs_private::set_mode(&target, if executable { 0o755 } else { 0o644 })?;
    }
    if !dest.join("plugin.toml").is_file() {
        return Err(ArchiveError::MissingManifest);
    }
    Ok(())
}

fn collect_files(dir: &Path, base: &Path, out: &mut Vec<PathBuf>) -> Result<(), ArchiveError> {
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let file_type = entry.file_type()?;
        if file_type.is_symlink() {
            continue;
        }
        let path = entry.path();
        if file_type.is_dir() {
            collect_files(&path, base, out)?;
        } else if let Ok(relative) = path.strip_prefix(base) {
            out.push(relative.to_path_buf());
        }
    }
    Ok(())
}

pub fn list_plugin_files(dir: &Path) -> Result<Vec<PathBuf>, ArchiveError> {
    let mut files = Vec::new();
    collect_files(dir, dir, &mut files)?;
    files.sort();
    Ok(files)
}

pub fn pack(plugin_dir: &Path, out: &Path) -> Result<(), ArchiveError> {
    let files = list_plugin_files(plugin_dir)?;
    let mut writer = ZipWriter::new(File::create(out)?);
    for relative in files {
        let source = plugin_dir.join(&relative);
        fs::metadata(&source)?;
        let executable = monkeyshell_platform::fs_private::is_executable(&source);
        let options = SimpleFileOptions::default()
            .compression_method(CompressionMethod::Deflated)
            .unix_permissions(if executable { 0o755 } else { 0o644 });
        writer.start_file(relative.to_string_lossy().replace('\\', "/"), options)?;
        let mut contents = Vec::new();
        File::open(&source)?.read_to_end(&mut contents)?;
        writer.write_all(&contents)?;
    }
    writer.finish()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(unix)]
    use std::os::unix::fs::PermissionsExt;
    use tempfile::tempdir;

    fn make_zip(path: &Path, entries: &[(&str, &[u8], u32)]) {
        let mut writer = ZipWriter::new(File::create(path).unwrap());
        for (name, data, mode) in entries {
            let options = SimpleFileOptions::default().unix_permissions(*mode);
            writer.start_file(*name, options).unwrap();
            writer.write_all(data).unwrap();
        }
        writer.finish().unwrap();
    }


    struct RawEntry<'a> {
        local_name: &'a [u8],
        central_name: &'a [u8],
        data: &'a [u8],
        mode: u32,
        flags: u16,
    }

    fn raw<'a>(name: &'a [u8], data: &'a [u8], mode: u32) -> RawEntry<'a> {
        RawEntry { local_name: name, central_name: name, data, mode, flags: 0 }
    }

    fn crc32(data: &[u8]) -> u32 {
        let mut crc = !0u32;
        for byte in data {
            crc ^= u32::from(*byte);
            for _ in 0..8 {
                crc = if crc & 1 == 1 { (crc >> 1) ^ 0xEDB8_8320 } else { crc >> 1 };
            }
        }
        !crc
    }

    fn write_raw_zip(path: &Path, entries: &[RawEntry<'_>]) {
        let mut body: Vec<u8> = Vec::new();
        let mut central: Vec<u8> = Vec::new();
        for entry in entries {
            let offset = body.len() as u32;
            let crc = crc32(entry.data);
            let size = entry.data.len() as u32;
            body.extend_from_slice(&0x0403_4b50u32.to_le_bytes());
            body.extend_from_slice(&20u16.to_le_bytes());
            body.extend_from_slice(&entry.flags.to_le_bytes());
            body.extend_from_slice(&0u16.to_le_bytes());
            body.extend_from_slice(&0u16.to_le_bytes());
            body.extend_from_slice(&0x21u16.to_le_bytes());
            body.extend_from_slice(&crc.to_le_bytes());
            body.extend_from_slice(&size.to_le_bytes());
            body.extend_from_slice(&size.to_le_bytes());
            body.extend_from_slice(&(entry.local_name.len() as u16).to_le_bytes());
            body.extend_from_slice(&0u16.to_le_bytes());
            body.extend_from_slice(entry.local_name);
            body.extend_from_slice(entry.data);

            central.extend_from_slice(&0x0201_4b50u32.to_le_bytes());
            central.extend_from_slice(&((3u16 << 8) | 20).to_le_bytes());
            central.extend_from_slice(&20u16.to_le_bytes());
            central.extend_from_slice(&entry.flags.to_le_bytes());
            central.extend_from_slice(&0u16.to_le_bytes());
            central.extend_from_slice(&0u16.to_le_bytes());
            central.extend_from_slice(&0x21u16.to_le_bytes());
            central.extend_from_slice(&crc.to_le_bytes());
            central.extend_from_slice(&size.to_le_bytes());
            central.extend_from_slice(&size.to_le_bytes());
            central.extend_from_slice(&(entry.central_name.len() as u16).to_le_bytes());
            central.extend_from_slice(&0u16.to_le_bytes());
            central.extend_from_slice(&0u16.to_le_bytes());
            central.extend_from_slice(&0u16.to_le_bytes());
            central.extend_from_slice(&0u16.to_le_bytes());
            central.extend_from_slice(&(entry.mode << 16).to_le_bytes());
            central.extend_from_slice(&offset.to_le_bytes());
            central.extend_from_slice(entry.central_name);
        }
        let central_offset = body.len() as u32;
        let central_size = central.len() as u32;
        body.extend_from_slice(&central);
        body.extend_from_slice(&0x0605_4b50u32.to_le_bytes());
        body.extend_from_slice(&0u16.to_le_bytes());
        body.extend_from_slice(&0u16.to_le_bytes());
        body.extend_from_slice(&(entries.len() as u16).to_le_bytes());
        body.extend_from_slice(&(entries.len() as u16).to_le_bytes());
        body.extend_from_slice(&central_size.to_le_bytes());
        body.extend_from_slice(&central_offset.to_le_bytes());
        body.extend_from_slice(&0u16.to_le_bytes());
        fs::write(path, body).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn pack_then_extract_round_trips_files_and_the_executable_bit() {
        let tmp = tempdir().unwrap();
        let src = tmp.path().join("src");
        fs::create_dir_all(src.join("lib")).unwrap();
        fs::write(src.join("plugin.toml"), "id = \"a\"").unwrap();
        fs::write(src.join("run.sh"), "#!/bin/sh\necho hi\n").unwrap();
        fs::set_permissions(src.join("run.sh"), fs::Permissions::from_mode(0o755)).unwrap();
        fs::write(src.join("lib/data.txt"), "data").unwrap();

        let archive = tmp.path().join("a.mcplugin");
        pack(&src, &archive).unwrap();
        let out = tmp.path().join("out");
        extract(&archive, &out).unwrap();

        assert_eq!(fs::read_to_string(out.join("plugin.toml")).unwrap(), "id = \"a\"");
        assert_eq!(fs::read_to_string(out.join("lib/data.txt")).unwrap(), "data");
        let mode = fs::metadata(out.join("run.sh")).unwrap().permissions().mode();
        assert_eq!(mode & 0o111, 0o111, "scripts must stay executable");
        let plain = fs::metadata(out.join("plugin.toml")).unwrap().permissions().mode();
        assert_eq!(plain & 0o111, 0);
    }

    #[test]
    fn a_single_top_level_folder_is_stripped() {
        let tmp = tempdir().unwrap();
        let archive = tmp.path().join("a.zip");
        make_zip(&archive, &[("my-plugin/plugin.toml", b"x", 0o644), ("my-plugin/run.sh", b"y", 0o755)]);
        let out = tmp.path().join("out");
        extract(&archive, &out).unwrap();
        assert!(out.join("plugin.toml").is_file());
        assert!(out.join("run.sh").is_file());
    }

    #[cfg(unix)]
    #[test]
    fn entries_that_escape_the_destination_are_rejected_and_write_nothing_outside() {
        let tmp = tempdir().unwrap();
        let archive = tmp.path().join("evil.zip");
        make_zip(&archive, &[("plugin.toml", b"x", 0o644), ("../escaped.txt", b"pwn", 0o644)]);
        let out = tmp.path().join("out");
        assert!(matches!(extract(&archive, &out), Err(ArchiveError::UnsafePath(_))));
        assert!(!tmp.path().join("escaped.txt").exists());

        let absolute = tmp.path().join("abs.zip");
        write_raw_zip(&absolute, &[raw(b"plugin.toml", b"x", 0o644), raw(b"/tmp/absolute-escape", b"pwn", 0o644)]);
        assert!(matches!(extract(&absolute, &tmp.path().join("out2")), Err(ArchiveError::UnsafePath(_))));

        let dotted = tmp.path().join("dotted.zip");
        write_raw_zip(&dotted, &[raw(b"plugin.toml", b"x", 0o644), raw(b"a/../../up.txt", b"pwn", 0o644)]);
        assert!(matches!(extract(&dotted, &tmp.path().join("out3")), Err(ArchiveError::UnsafePath(_))));
        assert!(!tmp.path().join("up.txt").exists());
    }

    #[cfg(unix)]
    #[test]
    fn symbolic_links_are_rejected() {
        let tmp = tempdir().unwrap();
        let archive = tmp.path().join("link.zip");
        let mut writer = ZipWriter::new(File::create(&archive).unwrap());
        writer.start_file("plugin.toml", SimpleFileOptions::default()).unwrap();
        writer.write_all(b"x").unwrap();
        writer.add_symlink("evil", "/etc/passwd", SimpleFileOptions::default()).unwrap();
        writer.finish().unwrap();
        assert!(matches!(extract(&archive, &tmp.path().join("out")), Err(ArchiveError::Symlink(_))));
    }

    #[test]
    fn an_archive_without_a_manifest_is_rejected() {
        let tmp = tempdir().unwrap();
        let archive = tmp.path().join("nomanifest.zip");
        make_zip(&archive, &[("run.sh", b"x", 0o755)]);
        assert_eq!(extract(&archive, &tmp.path().join("out")), Err(ArchiveError::MissingManifest));
    }

    #[test]
    fn size_and_entry_limits_are_enforced() {
        let tmp = tempdir().unwrap();
        let big = tmp.path().join("big.zip");
        let payload = vec![0u8; (MAX_FILE_BYTES + 1) as usize];
        make_zip(&big, &[("plugin.toml", b"x", 0o644), ("blob", &payload, 0o644)]);
        assert_eq!(extract(&big, &tmp.path().join("o1")), Err(ArchiveError::TooLarge));

        let many = tmp.path().join("many.zip");
        let names: Vec<String> = (0..=MAX_ENTRIES).map(|i| format!("f{i}")).collect();
        let entries: Vec<(&str, &[u8], u32)> = names.iter().map(|n| (n.as_str(), &b"x"[..], 0o644)).collect();
        make_zip(&many, &entries);
        assert_eq!(extract(&many, &tmp.path().join("o2")), Err(ArchiveError::TooManyEntries));
    }

    #[test]
    fn garbage_that_is_not_a_zip_is_a_readable_error_not_a_panic() {
        let tmp = tempdir().unwrap();
        let junk = tmp.path().join("junk.mcplugin");
        fs::write(&junk, b"this is not a zip").unwrap();
        assert!(matches!(extract(&junk, &tmp.path().join("out")), Err(ArchiveError::Zip(_))));
        assert!(matches!(
            extract(&tmp.path().join("missing.zip"), &tmp.path().join("out")),
            Err(ArchiveError::Io(_))
        ));
    }

    #[cfg(unix)]
    #[test]
    fn setuid_setgid_and_sticky_bits_are_never_preserved() {
        let tmp = tempdir().unwrap();
        let archive = tmp.path().join("suid.zip");
        write_raw_zip(
            &archive,
            &[
                raw(b"plugin.toml", b"x", 0o104644),
                raw(b"run.sh", b"y", 0o106755),
                raw(b"tool", b"z", 0o103777),
            ],
        );
        let out = tmp.path().join("out");
        extract(&archive, &out).unwrap();
        for (name, expected) in [("plugin.toml", 0o644), ("run.sh", 0o755), ("tool", 0o755)] {
            let mode = fs::metadata(out.join(name)).unwrap().permissions().mode() & 0o7777;
            assert_eq!(mode, expected, "{name}");
        }
    }

    #[test]
    fn encrypted_entries_are_rejected_without_panicking() {
        let tmp = tempdir().unwrap();
        let archive = tmp.path().join("enc.zip");
        let mut encrypted = raw(b"secret.txt", b"0123456789ab", 0o644);
        encrypted.flags = 1;
        write_raw_zip(&archive, &[raw(b"plugin.toml", b"x", 0o644), encrypted]);
        assert!(matches!(extract(&archive, &tmp.path().join("out")), Err(ArchiveError::Encrypted(_))));

        let aes = tmp.path().join("aes.zip");
        let mut entry = raw(b"plugin.toml", b"\x01\x00\x00\x00", 0o644);
        entry.flags = 1;
        write_raw_zip(&aes, &[entry]);
        assert!(extract(&aes, &tmp.path().join("out2")).is_err());
    }

    #[test]
    fn a_local_header_name_that_differs_from_the_central_directory_is_never_trusted() {
        let tmp = tempdir().unwrap();
        let archive = tmp.path().join("mismatch.zip");
        let mut sneaky = raw(b"harmless.txt", b"pwn", 0o644);
        sneaky.local_name = b"../escape.t";
        write_raw_zip(&archive, &[raw(b"plugin.toml", b"x", 0o644), sneaky]);
        let out = tmp.path().join("out");
        let result = extract(&archive, &out);
        assert!(!tmp.path().join("escape.t").exists());
        assert!(!out.join("escape.t").exists());
        if result.is_ok() {
            assert!(out.join("harmless.txt").is_file());
        }
    }

    #[test]
    fn duplicate_entries_are_rejected() {
        let tmp = tempdir().unwrap();
        let archive = tmp.path().join("dup.zip");
        write_raw_zip(
            &archive,
            &[raw(b"plugin.toml", b"x", 0o644), raw(b"run.sh", b"a", 0o755), raw(b"./run.sh", b"b", 0o755)],
        );
        assert!(matches!(extract(&archive, &tmp.path().join("out")), Err(ArchiveError::Duplicate(_))));
    }

    #[test]
    fn unusual_and_unicode_names_extract_inside_the_destination() {
        let tmp = tempdir().unwrap();
        let archive = tmp.path().join("names.zip");
        let names: [&[u8]; 4] =
            ["plugin.toml", "docs/ünï-cödé 猿.txt", "with space/a b.txt", "emoji-🐒.sh"].map(str::as_bytes);
        let entries: Vec<RawEntry<'_>> = names.iter().map(|n| raw(n, b"x", 0o644)).collect();
        write_raw_zip(&archive, &entries);
        let out = tmp.path().join("out");
        extract(&archive, &out).unwrap();
        assert!(out.join("docs/ünï-cödé 猿.txt").is_file());
        assert!(out.join("with space/a b.txt").is_file());
        assert!(out.join("emoji-🐒.sh").is_file());

        let invalid = tmp.path().join("invalid.zip");
        write_raw_zip(&invalid, &[raw(b"plugin.toml", b"x", 0o644), raw(b"bad\xff\xfename", b"y", 0o644)]);
        let _ = extract(&invalid, &tmp.path().join("out2"));
        let backslash = tmp.path().join("backslash.zip");
        write_raw_zip(&backslash, &[raw(b"plugin.toml", b"x", 0o644), raw(b"..\\evil.txt", b"y", 0o644)]);
        let _ = extract(&backslash, &tmp.path().join("out3"));
        assert!(!tmp.path().join("evil.txt").exists());
        assert!(!tmp.path().join("out3").join("..").join("evil.txt").exists());
    }
}
