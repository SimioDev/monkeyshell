use std::fs::OpenOptions;
use std::io;
use std::path::Path;

#[cfg(unix)]
pub fn with_mode(options: &mut OpenOptions, mode: u32) -> &mut OpenOptions {
    use std::os::unix::fs::OpenOptionsExt;
    options.mode(mode)
}

#[cfg(not(unix))]
pub fn with_mode(options: &mut OpenOptions, _mode: u32) -> &mut OpenOptions {
    options
}

#[cfg(unix)]
pub fn no_follow(options: &mut OpenOptions) -> &mut OpenOptions {
    use std::os::unix::fs::OpenOptionsExt;
    options.custom_flags(libc::O_NOFOLLOW)
}

#[cfg(not(unix))]
pub fn no_follow(options: &mut OpenOptions) -> &mut OpenOptions {
    options
}

#[cfg(unix)]
pub fn set_mode(path: &Path, mode: u32) -> io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode))
}

#[cfg(not(unix))]
pub fn set_mode(_path: &Path, _mode: u32) -> io::Result<()> {
    Ok(())
}

#[cfg(unix)]
pub fn mode_of(path: &Path) -> io::Result<u32> {
    use std::os::unix::fs::PermissionsExt;
    Ok(std::fs::metadata(path)?.permissions().mode() & 0o7777)
}

#[cfg(not(unix))]
pub fn mode_of(path: &Path) -> io::Result<u32> {
    std::fs::metadata(path)?;
    Ok(0)
}

#[cfg(unix)]
pub fn create_dir_with_mode(path: &Path, mode: u32) -> io::Result<()> {
    use std::os::unix::fs::DirBuilderExt;
    std::fs::DirBuilder::new().mode(mode).create(path)
}

#[cfg(not(unix))]
pub fn create_dir_with_mode(path: &Path, _mode: u32) -> io::Result<()> {
    std::fs::create_dir(path)
}

#[cfg(unix)]
pub fn is_executable(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    path.metadata().is_ok_and(|meta| meta.is_file() && meta.permissions().mode() & 0o111 != 0)
}

#[cfg(not(unix))]
pub fn is_executable(path: &Path) -> bool {
    path.metadata().is_ok_and(|meta| meta.is_file())
}

#[cfg(unix)]
pub fn is_owned_by_current_user(meta: &std::fs::Metadata) -> bool {
    use std::os::unix::fs::MetadataExt;
    meta.uid() == crate::ipc::current_uid()
}

#[cfg(not(unix))]
pub fn is_owned_by_current_user(_meta: &std::fs::Metadata) -> bool {
    true
}

#[cfg(unix)]
pub fn user_tag() -> String {
    crate::ipc::current_uid().to_string()
}

#[cfg(not(unix))]
pub fn user_tag() -> String {
    std::env::var("USERNAME").unwrap_or_else(|_| "user".to_string())
}

#[cfg(unix)]
pub fn file_id(meta: &std::fs::Metadata) -> u64 {
    use std::os::unix::fs::MetadataExt;
    meta.ino()
}

#[cfg(not(unix))]
pub fn file_id(_meta: &std::fs::Metadata) -> u64 {
    0
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn with_mode_creates_files_with_the_requested_permissions() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("secret");
        let mut options = OpenOptions::new();
        with_mode(&mut options, 0o600).write(true).create_new(true).open(&path).unwrap().write_all(b"x").unwrap();
        assert_eq!(mode_of(&path).unwrap() & 0o777, 0o600);
    }

    #[test]
    fn set_mode_and_create_dir_with_mode_apply_permissions() {
        let dir = tempfile::tempdir().unwrap();
        let sub = dir.path().join("sub");
        create_dir_with_mode(&sub, 0o700).unwrap();
        assert_eq!(mode_of(&sub).unwrap() & 0o777, 0o700);
        set_mode(&sub, 0o750).unwrap();
        assert_eq!(mode_of(&sub).unwrap() & 0o777, 0o750);
    }

    #[test]
    fn is_executable_requires_a_regular_file_with_an_execute_bit() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("tool");
        std::fs::write(&path, b"#!/bin/sh\n").unwrap();
        assert!(!is_executable(&path));
        set_mode(&path, 0o755).unwrap();
        assert!(is_executable(&path));
        assert!(!is_executable(dir.path()));
        assert!(!is_executable(&dir.path().join("missing")));
    }

    #[test]
    fn files_we_create_are_owned_by_the_current_user() {
        let dir = tempfile::tempdir().unwrap();
        assert!(is_owned_by_current_user(&std::fs::metadata(dir.path()).unwrap()));
        assert!(!user_tag().is_empty());
    }

    #[test]
    fn no_follow_refuses_a_symlink_target() {
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("target");
        std::fs::write(&target, b"x").unwrap();
        let link = dir.path().join("link");
        std::os::unix::fs::symlink(&target, &link).unwrap();
        let mut options = OpenOptions::new();
        assert!(no_follow(&mut options).write(true).open(&link).is_err());
    }
}
