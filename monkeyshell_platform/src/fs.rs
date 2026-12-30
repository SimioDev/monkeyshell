use std::fs::Metadata;
use std::path::Path;

const FNV_OFFSET: u64 = 0xcbf29ce484222325;
const FNV_PRIME: u64 = 0x100000001b3;
#[cfg(not(unix))]
const HASH_LIMIT: u64 = 4 * 1024 * 1024;

pub fn fnv1a(bytes: &[u8]) -> u64 {
    bytes.iter().fold(FNV_OFFSET, |hash, byte| (hash ^ u64::from(*byte)).wrapping_mul(FNV_PRIME))
}

#[cfg(unix)]
pub fn file_identity(_path: &Path, meta: &Metadata) -> u64 {
    use std::os::unix::fs::MetadataExt;
    meta.ino()
}

#[cfg(not(unix))]
pub fn file_identity(path: &Path, meta: &Metadata) -> u64 {
    let index = file_index(path).unwrap_or(0).rotate_left(17);
    if meta.len() > HASH_LIMIT {
        return index;
    }
    std::fs::read(path).map(|bytes| fnv1a(&bytes)).unwrap_or(0) ^ index
}

#[cfg(windows)]
fn file_index(path: &Path) -> Option<u64> {
    use std::mem::MaybeUninit;
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::Storage::FileSystem::{BY_HANDLE_FILE_INFORMATION, GetFileInformationByHandle};

    let file = std::fs::File::open(path).ok()?;
    let mut info = MaybeUninit::<BY_HANDLE_FILE_INFORMATION>::zeroed();
    let ok = unsafe { GetFileInformationByHandle(file.as_raw_handle(), info.as_mut_ptr()) };
    if ok == 0 {
        return None;
    }
    let info = unsafe { info.assume_init() };
    let index = (u64::from(info.nFileIndexHigh) << 32) | u64::from(info.nFileIndexLow);
    Some(index ^ u64::from(info.dwVolumeSerialNumber).rotate_left(40))
}

#[cfg(all(not(unix), not(windows)))]
fn file_index(_path: &Path) -> Option<u64> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fnv1a_matches_the_reference_vectors() {
        assert_eq!(fnv1a(b""), 0xcbf29ce484222325);
        assert_eq!(fnv1a(b"a"), 0xaf63dc4c8601ec8c);
        assert_eq!(fnv1a(b"foobar"), 0x85944171f73967e8);
    }

    #[test]
    fn replacing_a_file_with_same_size_content_changes_its_identity() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        std::fs::write(&path, "aaaa").unwrap();
        let before = file_identity(&path, &std::fs::metadata(&path).unwrap());
        let staged = dir.path().join("config.toml.new");
        std::fs::write(&staged, "bbbb").unwrap();
        std::fs::rename(&staged, &path).unwrap();
        let after = file_identity(&path, &std::fs::metadata(&path).unwrap());
        assert_ne!(before, after);
    }

    #[test]
    fn replacing_a_file_with_identical_content_changes_its_identity() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        std::fs::write(&path, "same").unwrap();
        let before = file_identity(&path, &std::fs::metadata(&path).unwrap());
        let staged = dir.path().join("config.toml.new");
        std::fs::write(&staged, "same").unwrap();
        std::fs::rename(&staged, &path).unwrap();
        let after = file_identity(&path, &std::fs::metadata(&path).unwrap());
        assert_ne!(before, after);
    }

    #[test]
    fn an_untouched_file_keeps_its_identity() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        std::fs::write(&path, "same").unwrap();
        let meta = std::fs::metadata(&path).unwrap();
        assert_eq!(file_identity(&path, &meta), file_identity(&path, &meta));
    }
}
