#![cfg(unix)]
mod common;

use common::{read_until, sh_pty_in};

#[test]
fn spawn_in_dir_starts_the_shell_in_the_given_directory() {
    let dir = monkeyshell_platform::dirs::short_temp_dir();
    let canonical = std::fs::canonicalize(&dir).unwrap_or_else(|_| dir.clone());
    let marker = format!("monkeyshell-cwd-marker-{}", canonical.display());
    let mut pty = sh_pty_in(24, 80, Some(dir.as_path()));
    pty.write(b"echo monkeyshell-cwd-marker-$(pwd)\n").unwrap();
    let out = read_until(&mut pty, &marker);
    assert!(
        out.contains(&marker),
        "expected shell cwd to be {canonical:?}, got output: {out}"
    );
}

#[test]
fn spawn_in_dir_with_none_behaves_like_plain_spawn() {
    let mut pty = sh_pty_in(24, 80, None);
    pty.write(b"echo monkeyshell-none-cwd-ok-$((1+1))\n").unwrap();
    let out = read_until(&mut pty, "monkeyshell-none-cwd-ok-2");
    assert!(out.contains("monkeyshell-none-cwd-ok-2"));
}

#[test]
fn spawn_in_dir_with_a_missing_directory_falls_back_without_crashing() {
    let bogus = std::path::PathBuf::from("/this/path/does/not/exist/monkeyshell-test");
    let mut pty = sh_pty_in(24, 80, Some(bogus.as_path()));
    pty.write(b"echo monkeyshell-fallback-ok-$((1+1))\n").unwrap();
    let out = read_until(&mut pty, "monkeyshell-fallback-ok-2");
    assert!(out.contains("monkeyshell-fallback-ok-2"));
}
