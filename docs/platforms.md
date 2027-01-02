# Platforms

| Platform | Status | What you get today |
|---|---|---|
| Linux (GNOME, Wayland and X11) | Stable | Everything: release tarball, `.deb`, AUR, `monkeyshell update`. |
| Windows 10 1809+ / 11 (x86_64) | Experimental | Portable zip in each release. A ConPTY terminal, single instance, clipboard text and notifications, all tested in CI and none tried by hand yet. |
| macOS 14+ (Apple Silicon and Intel) | Experimental | `MonkeyShell.app` in a zip in each release. The whole test suite (except the renderer) passes on an Apple Silicon runner; on Intel only the packaged app is opened. None tried by hand yet. |

Experimental means: there is a download, its tests run on real GitHub runners, which also open the packaged app (`platform-builds.yml`), and nobody has used it by hand. Windows and macOS builds will always be unsigned and unnotarized; the project spends no money on signing, accounts or services.

## What works today on Windows and macOS

- The whole workspace type checks, including the tests, for `x86_64-pc-windows-msvc`, `aarch64-apple-darwin` and `x86_64-apple-darwin` (workflow `ci-platforms.yml`, which never blocks Linux CI or a release).
- Tests run on the Windows and Apple Silicon runners. On Apple Silicon this includes the tests that spawn real shells and processes (pty, single instance, control socket, foreground job and agent detection, session restore); Intel macOS only type checks. The renderer suite is not run on either platform.
- Process inspection on macOS (command name, command line, working directory, parent, process group, liveness, own memory, threads and open files) through libproc and sysctl, with no procfs.
- Config path (`%APPDATA%\monkeyshell\monkeyshell.toml` on Windows, `~/.config/monkeyshell/monkeyshell.toml` on macOS), opening links, and the file permission helpers.

## What does not work yet

- The control socket (`monkeyshell mcp`, `ui_state`, the tools that talk to a running window) on Windows. One window per user does work on Windows through a named pipe (see below), and on macOS through the Unix socket.
- On Windows: foreground job detection, agent detection and "Duplicate SSH session". On macOS these are implemented and tested in CI, but nobody has used them in a real window; only the terminal lookup of the agent status command (it follows `/dev/pts`) is unsupported there.
- On macOS: the bell sound and the notification appearing is unconfirmed by hand (it is sent through `osascript`; CI only proves the command is built safely).
- On both: the bell sound, the primary selection, and metrics in `ui_state`.
- Option as Alt on macOS (Option types the characters of your layout), bundled fonts, installers, `monkeyshell update` (it explains where to download the new zip; the window shows a notice when a new version is out and its Update button opens that page). An app opened from the Finder looks for `claude`, `git` and other helpers in the short system `PATH`; programs you run in the shell are not affected.

All of these are on the roadmap in `docs/superpowers/specs/2026-12-26-cross-platform-port.md`. Phases 0 and 1 (it compiles, a shell runs) are done in CI on both systems, and part of phase 2 on Windows.

## Windows details (phase 2)

- Clipboard text: copy and paste use the same clipboard crate as Linux (`arboard`, already a dependency, no Windows specific code). A CI test copies and reads back text with accents, CJK and emoji; when the runner has no clipboard the test says so and skips. Pasting turns every line ending into one carriage return. The primary selection is not available.
- Single instance: a named pipe `\\.\pipe\monkeyshell-<hash of your user SID>-<hash of the runtime folder>` created with a descriptor that allows only your user and refuses remote clients, an exclusive `LockFileEx` lock on `%LOCALAPPDATA%\monkeyshell\main.lock`, and the same JSON protocol as Unix. The client and the server each check that the other end runs as your user. If the primary does not answer in time the new start runs on its own. Tested in CI with real pipes, including concurrent starts, malformed and oversized requests and timeouts.
- Notifications: a toast shown by `powershell.exe` using its own application id. CI proves the script is valid and launches; nobody has confirmed the toast appears on a real desktop, and Focus Assist or disabled notifications for PowerShell hide it.

## How the code is organized

`monkeyshell_platform` holds everything that depends on the operating system: errors (`PlatformError::Unsupported`), directories, private file modes, procfs inspection, peer credential checks, the instance lock, notifications, opening URLs, random bytes and exit codes. On Linux and other Unix systems it has real implementations; on Windows and macOS each function either works, does nothing harmful, or returns `PlatformError::Unsupported`. Other crates never use `nix`, `libc` or `std::os::unix` directly, except Unix-only backends (`monkeyshell_pty/src/unix.rs`, `control_socket.rs`, `single_instance.rs`) selected with `cfg`.

Tests that assume a Unix shell, symlinks or Unix permissions carry `#[cfg(unix)]`, and those that read procfs carry `#[cfg(target_os = "linux")]`.

## Helping to test

If you have a Windows or macOS machine, you can help without writing code.

1. Download the zip for your system from the latest release and check its `.sha256`.
2. Open it (Windows: More info, Run anyway; macOS: Open Anyway in Privacy & Security, or `xattr -d com.apple.quarantine MonkeyShell.app`) and go through the checklist below.
3. Open an issue with the OS version, CPU, GPU and the full output of any failure.

The acceptance checklist (it comes from the port spec):

1. Install, start, and uninstall leaving no processes or files behind.
2. Open the default shell (`pwsh`, `powershell` or `cmd` on Windows, `zsh` on macOS); `echo ñ ü 日本 😀` renders correctly.
3. Ctrl+C interrupts `ping` or `sleep`; arrows, Tab, Home, End and Alt+b/f work in the shell.
4. On a non-English keyboard, type `@ \ { } [ ] ~ |` (AltGr on Windows, Option on macOS).
5. Copy and paste text and an image; pasting 1 MB does not freeze the window.
6. An input method editor (Japanese, Chinese, emoji picker) shows candidates next to the cursor.
7. A full-screen program (`vim`, `nvim`, `less`, `htop`) opens and closes; 24-bit colors render.
8. With two monitors at different DPI the cell size stays consistent.
9. Starting `monkeyshell` a second time opens a tab in the running window.
10. A finished long command shows a notification and a clickable link opens the browser.
11. Editing the config file reloads it live and an invalid value never breaks the window.
12. `cat` of a 100 MB file finishes without freezing; report the time.
13. Closing a window with a foreground job asks for confirmation.
14. Windows: `wsl` opens a distribution. macOS: downloading the `.dmg` from a browser needs right click, Open (or `xattr -d com.apple.quarantine`), because the binary is not notarized.

Report OS and version, GPU, CPU and the log.
