<p align="center">
  <img src="assets/logo.png" alt="MonkeyShell logo" width="180">
</p>

<h1 align="center">MonkeyShell</h1>

<p align="center">
  <a href="https://github.com/SimioDev/monkeyshell/actions/workflows/ci.yml"><img src="https://github.com/SimioDev/monkeyshell/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
  <a href="https://github.com/SimioDev/monkeyshell/releases/latest"><img src="https://img.shields.io/github/v/release/SimioDev/monkeyshell" alt="Latest release"></a>
  <a href="LICENSE-MIT"><img src="https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue" alt="License"></a>
  <a href="https://simiodev.github.io/monkeyshell/"><img src="https://img.shields.io/badge/website-simiodev.github.io%2Fmonkeyshell-3cf47e" alt="Website"></a>
</p>

GPU-accelerated terminal emulator for Linux, Windows and macOS, built in Rust on top of `alacritty_terminal`, `wgpu` and `glyphon`. Linux is the stable platform; Windows and macOS are Experimental: each release has unsigned downloads that automated tests open on real machines and nobody has used day to day yet (see [docs/platforms.md](docs/platforms.md)).

<p align="center">
  <img src="assets/screenshots/panes.png" alt="Three split panes: a git log, an inline image drawn with the Kitty graphics protocol and a test run, each with its agent status dot in the title bar" width="900">
</p>

<p align="center">
  <img src="assets/screenshots/agents.png" alt="The agents view listing every pane by state: needs you, done, idle" width="445">
  <img src="assets/screenshots/preferences.png" alt="Preferences with a settings search and ten pages" width="445">
</p>

## Quick start

1. Download `monkeyshell-<version>-x86_64-linux.tar.gz` and its `.sha256` from the [latest release](https://github.com/SimioDev/monkeyshell/releases/latest), then `tar xzf` it and run `./install.sh`. No Rust and no `sudo`. Debian and Ubuntu users can use the `.deb` instead.
2. Open **MonkeyShell** from the launcher, or run `monkeyshell`.
3. MonkeyShell tells you when a new version is out (a notice with **Update** and **Skip this version**; see Updates below). Update with `monkeyshell update` (`monkeyshell update --check` only reports). A copy installed from the `.deb` is never overwritten; install the newer `.deb` instead.
4. Press `Ctrl+Shift+P` for Preferences. Everything is documented below; the first things most people look for are Ask AI (Preferences, Features), the agents view (`Ctrl+Shift+D`) and broadcast to several panes (`Ctrl+Shift+G`).

## Updates

Once a day MonkeyShell asks GitHub which release is the latest (one request that sends nothing about you or your machine) and shows a notice when yours is older. Nothing is downloaded or installed until you click **Update**.

- **Linux:** Update opens a tab that runs `monkeyshell update` (checksum verified). A copy installed from the `.deb` opens the release page instead.
- **macOS and Windows:** Update opens the release page; download the new zip and replace the old one.
- **Skip this version** hides the notice for that release only; the next release shows it again.
- The command palette (`Ctrl+Shift+P`) always has **Check for updates**, and **Update MonkeyShell to X** while one is waiting.
- Turn it off in Preferences (Notifications, *Tell me about new versions*) or with `[updates] check = false`; then no request is made at all.

## Features

- Tabs and a tree of split panes. The 36 px tab bar has rounded tabs (the active one merges with the pane and carries an accent line, inactive ones have their own fill and dimmer text, titles are cut with an ellipsis instead of overlapping), a status dot, a close button that is faint on inactive tabs and lights up on hover, a "+" right after the last tab and, at the right, icon buttons for Agents (with a counter of agents that need you), Changes, Ask Claude and Preferences whose tooltips show the shortcut (`show_toolbar_icons`). Each pane has a 24 px title bar (title with agent status dot, git branch chip, close button on hover or focus, double-click to rename, drag to move) and the focused one is marked with an accent underline. Context menus have icons, key hints, grouped separators and rounded corners with a shadow, never leave the window or sit under the bar, and the tab menu opens right under the bar. Draggable dividers, with per-pane zoom, pane zoom toggle and input broadcast groups.
- Each tab shows a dot with the most urgent agent status among its panes (blocked, error, working, done; idle shows nothing), controlled by `agent_status_indicator`.
- Agents overview (`show_agents`): one list with every pane of every tab, ordered blocked, error, working, done, idle, with state dot and text label, folder and git branch. Arrow keys and Enter or click jump to the pane (un-zooming another pane if needed); it refreshes live while open. `next_attention` (`Ctrl+Shift+H`) cycles through the agents that are blocked or in error, oldest first. A blocked agent's toast has a Jump button, and Approve and Deny buttons appear only for a profile that sets `approve_keys` and `deny_keys` in `[[agents.known]]` (empty by default, see [docs/agents.md](docs/agents.md)).
- Mouse selection, PRIMARY and CLIPBOARD paste, large-paste safe, clickable links with a right-click menu.
- Inline images with the Kitty graphics protocol (`tools/kitty_demo.py` prints a test image): RGB, RGBA and PNG, zlib, chunked transfers, cropping and placement by cells, drawn by the GPU with transparency and scrolled with the text. Files and shared memory are refused on purpose. Sixel and animation are not implemented.
- Mouse reporting (X10, 1000/1002/1003, SGR), bracketed paste, focus events, synchronized updates, OSC 52, OSC 8, OSC 133 and the kitty keyboard protocol.
- Touch input: tap, drag, long-press as right click, two-finger scroll, pinch to zoom.
- Rename, duplicate, reorder and close tabs from the mouse or the keyboard; confirmation before closing something that is still running.
- Live preferences (a sidebar of ten pages with a settings search, color swatches with hex values and a shortcut recorder), scrollback search as a pill inside the pane, a spotlight command palette, in-window notices, TOML config that degrades instead of crashing (a broken file is kept as `.broken` and you are told).
- Ask AI (a floating panel with markdown answers and Copy/Insert on code blocks): send the selection, the last finished command block or the visible screen to an agent CLI (`claude` and `opencode` are verified; `codex`, `gemini`, `antigravity` and `amp` are accepted by the config but report "provider not verified"; `[assistant.custom]` runs your own command) and read the answer in a panel, without leaving the terminal. Off by default: turn it on in Preferences or with `[assistant] enabled = true` (an old `[claude]` table still loads and is rewritten as `[assistant]`). Nothing is sent until you ask, and it needs a supported CLI installed. `provider = "auto"` uses the agent detected in the focused pane, then the first verified CLI in `PATH`. Only `claude` runs without tools; any other provider needs `acknowledge_tool_access = true` (Preferences, Features) and shows a "Can use tools" badge, because it can read your files and run commands. `MONKEYSHELL_ASK_BIN` overrides the binary of any provider and `MONKEYSHELL_CLAUDE_BIN` that of `claude`. Ask AI first opens a small compose box: type your own question (optional), expand the read-only preview to see exactly what will be sent (command, output, exit code and character count), then press Enter to send or Esc to cancel; an empty question sends the automatic explanation. Untick "Include the last command and its output" to send only your question (the prompt also tells Claude it has no tools, so it never offers to run anything); with no question and the box unticked, Send is inactive. Set `confirm_before_send = false` (or untick it in Preferences) to send immediately as before. A block with no command and no output is never sent: the panel says "Nothing to explain yet: run a command first." With an empty `reply_language`, the reply follows the language of your question. The panel header shows model, time, tokens, cost and context use; set `[assistant] model = "haiku"` (or pick it in Preferences) to choose the model, `reply_language = "Spanish"` to force the reply language, and `show_usage = false` to hide the header details. With `claude` the CLI runs without tools or MCP servers, so terminal text cannot make it execute anything; that guarantee does not exist for the other providers.
- Prompt jumping and last-output actions built on OSC 133: scroll to the previous or next prompt, copy or select the output of the last finished command without its prompt.
- Desktop notification when a long command finishes while the window or pane is not in front (`long_command_notifications`, `long_command_seconds`, default 15 s, 3 to 3600), with the command, exit status and duration. Needs the shell integration and `notify-send`.
- Git branch at the end of each pane title (`pane_branch`, on by default; detached HEAD shows the short hash, agent worktrees are marked). It is read with a hardened read-only `git` call in a background thread and cached for a few seconds, so drawing never waits for git. When the title is too long the branch is kept and the shell title is shortened first.
- Live config reload (`[features] config_hot_reload`, on by default): edits to the config file are applied to the running window within about a second (fonts, colors, cursor, shortcuts, language, features, terminal behaviour, assistant and agents). An invalid file keeps the last valid settings and shows a notice with the line. `monkeyshell config check [PATH]` validates a file without opening a window. See [docs/config.md](docs/config.md) for exactly what applies live.
- Scrollbar on every pane, drawn over the right edge (no columns are taken): drag the thumb through the whole history, click the track to jump a page (hold to keep paging), click a tick to jump to a prompt (shell integration), double-click the bottom end to return to the latest output; `[terminal] scrollbar = "auto" | "always" | "never"`. It never shows on the alternate screen and a click on it is not sent to programs that use the mouse.
- Paste an image into an agent: with an image and no text on the clipboard, `Ctrl+Shift+V` saves it under `$XDG_RUNTIME_DIR/monkeyshell/images` (private, 20 MiB at most, removed after 24 hours) and types its quoted path so Claude Code, Codex or OpenCode can read it (`[terminal] paste_images = "path" | "off"`; needs `wl-paste` or `xclip` on Linux; Windows and macOS read the clipboard directly and save a PNG).
- Environment completion (`[completion] mode = "off" | "on-demand" | "auto"`, default `on-demand`, shortcut `Ctrl+Shift+I`): a list next to the cursor with git branches, tags and remotes, package scripts, make and just targets, cargo subcommands and targets, ssh hosts, kubectl contexts, folders and files, found without a shell plugin and without running anything from the repository. It sits beside your shell's own completion: while the list is closed every key reaches the shell, and accepting writes only the missing text, quoted, never Enter. It needs OSC 133 prompt marks and acts only at the prompt. See [docs/completion.md](docs/completion.md).
- MCP server for AI agents (`monkeyshell mcp`, [docs/mcp.md](docs/mcp.md)): an agent started in a pane (Claude Code, Codex, OpenCode) can list and read its own pane, open a command in a new tab, leave you a notice or ask you a question. Running a command or reading another pane always opens a dialog with the full command and Allow once / Allow for this session / Deny (Esc denies); grants live in memory and end when the pane closes. `[mcp] enabled` and `allow_remember`, switches in Preferences, Features. It is a control over agents that obey injected instructions, not a boundary against malicious local code: any process of your user can still open the control socket.
- Session restore (`[session] restore = "off" | "ask" | "on"`, default `off`): reopens tabs, splits and the folder of each pane at startup. With `keep_running = true` (Linux and macOS) the shells themselves survive closing the window and come back with their screen. See [docs/session.md](docs/session.md).

## Why MonkeyShell

Measured on the maintainer's own machine (Ubuntu 26.04, GNOME 50.1, 8-core, 32GB RAM), 2026-11-22 — not vendor-claimed numbers. 3 trials each where the app spawns a fresh process per launch; see `docs/2026-11-22-monkeyshell-benchmark-vs-competitors.md` for raw data and methodology.

| | MonkeyShell | Ghostty | Terminator |
|---|---|---|---|
| Cold startup to idle | **~0.3-0.4s** | ~1.26s | ~2.8s |
| Idle RSS (first window) | **~112 MB** | ~149 MB | ~130 MB |
| Idle CPU (1s sample) | **~0-1%** | ~0-1% | **~13-17%** |
| Threads | 9 | 19 | 10 |
| Toolkit | none (wgpu + winit directly) | GTK4 + libadwaita | GTK3 + Python3 + PyGObject |

MonkeyShell starts faster and uses less idle memory than both, and — unlike Terminator — doesn't burn CPU while sitting idle. No GTK/toolkit dependency for the main window is the biggest reason why: it talks to wgpu and winit directly instead of carrying a full desktop toolkit on top of its own renderer.

Beyond raw performance: MonkeyShell is being built as the first open, Linux-native terminal with first-class support for AI coding agents running inside it — OSC 7501 agent-status reporting (the protocol Claude Code already emits, originated by Ghostty's own creator's new terminal "Rex"), OSC 133 shell-integration blocks, and a local control socket for external tooling to read/drive panes programmatically. See `docs/superpowers/plans/2026-11-22-monkeyshell-m2-agent-native.md`.

## Build & run

```sh
cargo build --release -p monkeyshell
./target/release/monkeyshell
```

During development, `cargo run -p monkeyshell` is fine too — the workspace's own crates stay unoptimized for fast incremental builds, while GPU/shaping dependencies always build at full optimization (see `Cargo.toml`).

## Requirements

Linux with a Wayland session (GNOME is the tested target), a Vulkan-capable GPU driver, Rust stable, and a Nerd Font (`JetBrainsMono Nerd Font Mono` is the default; change `font_family` in the config).

## Install

From a release (no Rust needed): download `monkeyshell-<version>-x86_64-linux.tar.gz` from the [Releases page](https://github.com/SimioDev/monkeyshell/releases), check it against the `.sha256` file, then:

```sh
tar xzf monkeyshell-*-x86_64-linux.tar.gz
cd monkeyshell-*-x86_64-linux
./install.sh
```

From source:

```sh
git clone https://github.com/SimioDev/monkeyshell.git
cd monkeyshell
./install.sh
```

`install.sh` installs the binary to `~/.local/bin`, the icons and a desktop entry. Inside a release it installs the bundled binary; in a clone it builds in release mode first (several minutes). Run `monkeyshell update` to update to the latest release, or run `install.sh` again from a newer tarball.

### Packages

Debian and Ubuntu: releases after v0.6.0 also carry `monkeyshell_<version>_amd64.deb` and its `.sha256` (the job that builds it may fail without blocking the tarball, so check the release assets). Install it with `sudo apt install ./monkeyshell_<version>_amd64.deb`. It registers MonkeyShell as a low-priority `x-terminal-emulator` alternative and never makes it the default by itself.

Arch Linux: the `monkeyshell-bin` package is ready in `packaging/aur/`, pending publication on the AUR (it needs the owner's AUR account). Once published: `yay -S monkeyshell-bin`. Until then, `makepkg -si` inside `packaging/aur/` builds it.

How both are built and maintained: [docs/packaging.md](docs/packaging.md).

The desktop entry has the actions New Window (`--new-instance`) and New Tab (`--new-tab`) that GNOME shows in the dock menu, the category Terminal Emulator and the terminal arguments of `xdg-terminal-exec` (`-e`, `--title=`, `--working-directory=`). It has no `%U` on purpose: a terminal does not open files, and file arguments would be rejected by the parser.

## Command line and default terminal

```sh
monkeyshell [OPTIONS] [-e COMMAND [ARGS...]]
monkeyshell [OPTIONS] -- COMMAND [ARGS...]
```

| Option | Effect |
|---|---|
| `-e`, `-x`, `--execute COMMAND [ARGS...]` | Run the command without a shell. Everything after `-e` belongs to the command. If the first word has spaces or shell characters (`-e 'echo hi; sleep 1'`) it is a command string that runs through `$SHELL -c`, as Terminator does, and the words after it are read as options of MonkeyShell (`-e 'echo hi' --working-directory /tmp`). |
| `-c`, `--shell-command STRING` | Run `STRING` with `$SHELL -c`. Not combinable with `-e`. |
| `--hold` | Keep the pane open when the command ends (the default for `-e` is to close it). |
| `--working-directory DIR`, `--cwd DIR` | Start in `DIR`. A path that is not a directory prints a warning and uses the usual directory. |
| `-l`, `--layout NAME` | Open the saved layout `NAME` (ignored, with a warning, together with a command). |
| `-p`, `--profile NAME` | Use the profile `NAME`. A profile other than the running one starts a new instance. |
| `-T`, `--title TEXT` | Name of the new tab. |
| `--new-tab` | Open a tab in the running instance (the default). |
| `--new-instance`, `--no-single-instance` | Start a separate process with its own window. |
| `--list-profiles`, `--list-layouts` | Print the names, one per line, and exit. |
| `-m`, `--maximize` | Start maximized. |
| `-f`, `--fullscreen` | Start in full screen. |
| `-b`, `--borderless` | Start without window decorations. On GNOME/Wayland the window then has no border to drag or resize. |
| `--geometry COLSxROWS[+X+Y]`, `--geometry WIDTHxHEIGHTpx` | Initial size in cells (2 to 1000 columns, 1 to 500 rows) or logical pixels. The `+X+Y` position is accepted and ignored with a warning because Wayland does not let a client place its window. `-m` and `-f` win over a size. |
| `-V`, `--version`, `-h`, `--help` | Print and exit. These stay in English. |

Exit codes: 0 success, 1 the window could not start, 2 usage error or unknown profile, 4 the request was rejected (unknown layout, command that cannot run).

### Default terminal

`./install.sh --set-default` runs `gsettings set org.gnome.desktop.default-applications.terminal exec <path>` and `exec-arg -e`, which is what `Ctrl+Alt+T` on Ubuntu and applications that read that key use. It needs no `sudo` and is never done unless you pass the option. `x-terminal-emulator` (Debian and Ubuntu alternatives) does need `sudo`, so the installer only prints the two `sudo update-alternatives` commands for you to run. Applications that use `xdg-terminal-exec` read `~/.config/xdg-terminals.list`, which the installer does not touch.

### Saved session

`monkeyshell session show [--json]` prints the tabs, panes and folders of the saved session and `monkeyshell session clear` removes it, without opening a window. See [docs/session.md](docs/session.md).

### Checking the config

`monkeyshell config check [PATH]` validates the active config file, or `PATH`, without opening a window or touching a running instance. Each problem is printed as `file:line: error|warning: message` in the interface language; unknown keys are warnings. Exit codes: 0 clean, 1 warnings only, 2 errors.

### MCP

`monkeyshell mcp` is the MCP server (stdio) that agents use to work with the terminal they run in. Register it from a MonkeyShell pane with `claude mcp add monkeyshell -- monkeyshell mcp`; Codex and OpenCode snippets, the tools, the permission dialogs, the threat model and how to uninstall are in [docs/mcp.md](docs/mcp.md).

### SSH

The command palette lists every host of `~/.ssh/config` (with `Include`) and the hosts you save in Preferences, SSH (`[[ssh.hosts]]` in the config file) as `SSH: <name>`; Enter opens a tab that runs your real `ssh`. Typing `user@host:port` adds a quick connect entry. From a shell, `monkeyshell ssh HOST` opens the tab in the running window and `monkeyshell ssh --list` prints the hosts. The pane menu has "Duplicate SSH Session" and, after a failed connection, "Reconnect SSH". The Agents view marks panes that run `ssh`, `mosh`, `docker exec -it`, `podman exec`, `kubectl exec -it` or `devcontainer` as remote sessions; the state of an agent on the other side comes only from OSC 7501 (recipe in `docs/agents.md`). Passwords and private keys are never read or stored, hosts are passed to `ssh` without a shell, and SFTP, a password manager and tunnels are out of scope. Details and security decisions: `docs/ssh.md`.

### Dropping files on a pane

Dropping files on a pane types their paths at the cursor of the pane under the pointer: each path in single quotes (an embedded `'` becomes `'\''`), separated by spaces, with no Enter, and inside bracketed paste when the program asked for it. A name with control characters (a newline, ESC) or bytes that are not UTF-8 is refused as a whole with a notice. With Preferences open a dropped file is imported as a plugin instead. Limit: the windowing library MonkeyShell uses (winit 0.30) does not implement drag and drop on Wayland, so on GNOME/Wayland the compositor never delivers the event and nothing happens; it works only when running under X11/XWayland.

### One window per user

The first `monkeyshell` becomes the primary instance and listens on `$XDG_RUNTIME_DIR/monkeyshell/main.sock` (mode 0600, directory 0700, the peer must be the same user). Later launches send their request there, print any warning and exit, and the primary opens a new tab with the requested directory, command, layout and title and asks the compositor for attention. A launch with no arguments, or with only `--working-directory`, which is how `Ctrl+Alt+T` and "Open in Terminal" start a terminal, therefore opens a tab in the window you already have; with no instance running it just starts one. If the primary does not answer within 10 seconds the launch opens its own window instead of waiting. `main.lock` (an `flock`, released by the kernel when the process dies) decides who is primary, so a stale socket after a crash cleans itself up and two simultaneous launches give one window with two tabs.

Limits worth knowing: the new tab runs with the environment of the primary instance, not of the command that launched it (`VIRTUAL_ENV` or a modified `PATH` do not travel); on GNOME/Wayland the existing window is marked as "wants attention" and shown in the notification, it is not raised, because winit 0.30 cannot hand over an activation token to a live window (real focus needs a D-Bus activation, planned for a later release); `--wait` and `--split` are not implemented yet. The window options (`-m`, `-f`, `-b`, `--geometry`) apply only to the window of a new instance, not to the tab a later launch adds to a running one. There is no `--always-on-top` and no way to move the window: GNOME offers neither to Wayland clients. `-T` also names the window while its tab is the active one and the shell has not set a title of its own.

## Configuration

Settings live in `~/.config/monkeyshell/monkeyshell.toml` and are edited from Preferences. Every key is optional and a malformed value falls back to its default without discarding the rest of the file. The `[terminal]` section:

```toml
[terminal]
shell = ""                  # empty = $SHELL, then /bin/sh
login_shell = false         # start the shell as a login shell (argv0 "-zsh")
command = ""                # empty = interactive shell; otherwise run as: shell -c "command"
working_directory = ""      # new tabs; empty = same folder as the focused pane
scrollback_lines = 10000    # 0 to 100000, 0 = no history
scroll_on_output = false
scroll_on_keystroke = true
exit_action = "close"       # close | hold | restart
bell = ["visual"]           # none | visual | audible | urgent (string or list)
copy_on_selection = true    # also fill the clipboard, not only the primary selection
smart_copy = false          # Ctrl+C copies the selection when there is one
disable_mouse_paste = false # middle-click does not paste
word_chars = "-,./?%&#:_=+@~"  # kept inside a word on double-click
confirm_close_running = true # ask before closing a pane or tab with a running command
focus = "click"             # click | sloppy: with sloppy, the pane under the pointer takes the focus when the pointer moves over it
ime = true                  # input methods and dead keys through the compositor; false uses only the keyboard text
paste_images = "path"      # "path" saves a clipboard image and types its path; "off" pastes nothing for images
scrollbar = "auto"         # auto | always | never: thin bar on the right edge of each pane
```

`focus = "sloppy"` never changes the focus while a mouse button is held (selecting, dragging a divider or a title), while a menu, dialog or overlay is open or while a pane is zoomed. With `ime = true` the text of an input method is typed when it is committed, the text being composed is shown underlined at the cursor (it reaches the program only when committed) and the candidate window is placed at the cursor. Accents and `ñ` from a Spanish keyboard behave the same with the setting on or off; if an input method ever types a character twice, set `ime = false`.

Ligatures are off by default. `[font] ligatures = true` (or the Ligatures switch in Preferences, Global) joins runs of operators such as `->`, `=>`, `!=`, `==`, `>=`, `<=`, `===`, `!==`, `::` and `//` into the ligatures of the font while every character stays in its own cell. The default font, JetBrainsMono Nerd Font Mono, has the `calt` feature they need; a font without it looks the same with the switch on. The run under the cursor, rows that contain wide characters, box drawing and runs that change color or style are drawn cell by cell, and only ASCII symbols are shaped (a run needs two adjacent symbols or `www`).

```toml
[font]
ligatures = false           # true joins ->, =>, !=, ==, >=, <=, ===, !==, :: and // into the ligatures of the font
```

The look of MonkeyShell's own menus and dialogs follows your terminal theme (surfaces, three text levels and an accent derived with WCAG contrast checks) and uses the embedded Ubuntu Sans font. The optional `[ui]` table fine-tunes it; nothing is written until you change it:

```toml
[ui]
accent = "#81a2be"          # dialogs, focus rings and selected rows; unset = automatic (the focus border color, or ANSI blue when it is a red too close to the danger color)
show_toolbar_icons = true   # icon buttons at the right of the tab bar (Agents with a counter, Changes, Ask AI, Preferences); false hides them
toasts = true               # in-window notices (agent finished, long command, config problems) while the window has focus; false keeps only desktop notifications; also a switch in Preferences, Features
language = "auto"           # auto | en | es | fr | de | pt | it: interface language; auto follows LC_ALL, LC_MESSAGES, LANGUAGE, LANG
```

### Completion

The optional `[completion]` table controls the environment completion described in [docs/completion.md](docs/completion.md); nothing is written until you change it:

```toml
[completion]
mode = "on-demand"          # off | on-demand | auto: auto opens the list after two typed characters and 250 ms of inactivity
max_results = 12            # 8 to 50

[completion.sources]
git = true                  # also npm, make, cargo, ssh, kube and paths, each true or false
```

### Session

`[session] restore = "off" | "ask" | "on"` (default `off`, also in Preferences, Terminal, Session) reopens your tabs, splits and the folder of each pane at startup. Only the arrangement returns: every pane starts a new shell, and screen contents, environment variables and the clipboard are never saved. Only the first instance restores and saves, and a launch with arguments (`-e`, `--working-directory`, `-l`, `ssh`...) never restores. `monkeyshell session show` prints what is saved and `monkeyshell session clear` deletes it. Details, limits and the file format: [docs/session.md](docs/session.md).

```toml
[session]
restore = "ask"             # off | ask | on
```

### Language

The whole interface (menus, dialogs, Ask AI, Preferences, notices and desktop notifications) is available in English, Spanish, French, German, Portuguese (Brazil) and Italian. Pick it in Preferences > Global > Language / Idioma; the change applies at once and is saved as `[ui] language`. `auto` (the default) follows the system locale: the first of `LC_ALL`, `LC_MESSAGES`, `LANGUAGE` and `LANG` that is set decides, and a value starting with `es`, `fr`, `de`, `pt` or `it` picks that language, anything else English. The French, German, Portuguese and Italian texts have not been reviewed by native speakers yet. Config keys, shortcuts, logs and `--help` stay in English. See `docs/i18n.md` for the glossary and how to add a language.

Appearance lives in `[colors]` and `[cursor]` and has its own Preferences page, Appearance. Nothing is written to the file until you change it away from the defaults, and a bad value only resets that one key (a bad hex in the palette resets only that position; extra palette entries are ignored):

```toml
[colors]
palette = [                 # 16 ANSI colors: black, red, green, yellow, blue, magenta, cyan, white, then the bright ones
  "#1d1f21", "#cc6666", "#b5bd68", "#f0c674", "#81a2be", "#b294bb", "#8abeb7", "#c5c8c6",
  "#666666", "#d54e53", "#b9ca4a", "#e7c547", "#7aa6da", "#c397d8", "#70c0b1", "#eaeaea",
]
bold_is_bright = false      # bold text in colors 0 to 7 uses colors 8 to 15
allow_bold = true           # false draws bold text with normal weight
inactive_pane_dim = 0.0     # 0.0 to 0.8, fades panes without focus (not panes receiving a broadcast)
title_active_color = "#3a5a8c"     # pane title bars; omit to keep the built-in look
title_inactive_color = "#20242c"
title_broadcast_color = "#9c4a1a"  # bars of panes receiving a broadcast

[cursor]
shape = "block"             # block | underline | beam
blink = false
blink_interval_ms = 530     # 100 to 2000
color = "#ffcc00"           # omit to invert the cell colors
unfocused = "hollow"        # hollow | none | same
```

Colors 16 to 255 (the 6x6x6 cube and the gray ramp) are fixed. Applications that set the cursor with DECSCUSR keep control of its shape and blinking until they reset it (`CSI 0 SP q`), which returns to the `[cursor]` values. Preferences offers the presets Default, Solarized Dark, Dracula, Gruvbox Dark and Tango for the palette, and profiles save and restore all of these settings.

## Plugins

Plugins add actions to the right-click menu and the command palette, optionally with their own keyboard shortcut (the app's own shortcuts always win), and are managed from Preferences, Plugins (import, enable, disable, remove and export, so they can be shared as a single `.mcplugin` file) or from the command line without opening a window:

```
monkeyshell plugin validate <folder|file.mcplugin>
monkeyshell plugin install <folder|file.mcplugin> [--yes]
monkeyshell plugin list
monkeyshell plugin remove <id|name>
```

Importing never runs anything until you review and trust it; `install` lists the permissions in your language and asks `y/N`. Four official plugins live in `examples/plugins/`: `explain-error` (explains the last failed command with `claude`, `codex`, `llm` or `ollama`, whichever you have), `redact-secrets` (copies a selection with secrets masked), `agent-cost` (tokens from the local Claude Code logs) and `prompt-pack` (prompts for coding agents).

**A plugin is trusted code, not sandboxed.** Each run gets a clean environment (no tokens or keys), a time limit that kills its process group and a 1 MiB output cap, but a plugin still runs as you: it can read your files, use the network and open the control socket. Install only plugins you have read or trust. See [docs/plugins.md](docs/plugins.md).

Coding agents (Claude Code, Codex, Gemini CLI, Antigravity, OpenCode, Aider and others) are recognized by their foreground process, report their state through OSC 7501, hooks that call `monkeyshell agent-status`, or approximate heuristics. See [docs/agents.md](docs/agents.md) for the capability matrix and the hook snippets.

## Default keybindings

| Action | Keys |
|---|---|
| Split vertical / horizontal | `Ctrl+Shift+E` / `Ctrl+Shift+O` |
| Close pane | `Ctrl+Shift+W` |
| Move focus | `Alt+Arrows` |
| Resize pane | `Ctrl+Shift+Arrows`, or drag a divider |
| Swap pane with neighbour | `Alt+Shift+Arrows`, or drag a pane title onto another pane |
| Zoom pane (maximize) | `Ctrl+Shift+X` |
| Toggle full screen | `F11` (`toggle_fullscreen`; the program gets F11 only if you rebind it) |
| Font zoom in / out / reset | `Ctrl+=` / `Ctrl+-` / `Ctrl+0` |
| New tab | `Ctrl+Shift+T` |
| Next / previous tab | `Ctrl+PageDown` / `Ctrl+PageUp` |
| Go to tab N | `Alt+1` ... `Alt+9` |
| Move tab | `Ctrl+Shift+PageUp` / `Ctrl+Shift+PageDown` |
| Rename tab | `Ctrl+Shift+R` |
| Broadcast / toggle group member | `Ctrl+Shift+G` / `Ctrl+Shift+B` |
| Copy / paste | `Ctrl+Shift+C` / `Ctrl+Shift+V` |
| Select all / clear scrollback | `Ctrl+Shift+A` / `Ctrl+Shift+K` |
| Search | `Ctrl+Shift+F` |
| Ask AI | `Ctrl+Shift+Y` |
| Git changes (branch, changed files and their diffs) | `Ctrl+Shift+J` |
| Agents overview (every pane of every tab by state) | `Ctrl+Shift+D` |
| Jump to the next agent that needs you | `Ctrl+Shift+H` |
| Previous / next prompt (needs shell integration) | `Ctrl+Shift+Z` / `Ctrl+Shift+N` |
| Copy / select last command output | `Ctrl+Shift+L` / `Ctrl+Shift+S` |
| Command palette | `Ctrl+Shift+Space` |
| Complete from the environment (`complete_env`) | `Ctrl+Shift+I` |
| Preferences | `Ctrl+Shift+P` |

All of them are rebindable in Preferences.

## Development

```sh
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
```

The renderer test suite talks to a real GPU and takes several minutes. `monkeyshell_vt/src/vendored/` is upstream code and is never edited.

## Workspace layout

See `AGENTS.md` for the crate breakdown and project conventions, `docs/2026-11-20-monkeyshell-design.md` for the full design spec, and `docs/superpowers/plans/` for the implementation plans this was built from.

## Contributing

See [CONTRIBUTING.md](CONTRIBUTING.md). Changes per version are in [CHANGELOG.md](CHANGELOG.md), security reports go through [SECURITY.md](SECURITY.md).

## License

Licensed under either of

- Apache License, Version 2.0 ([LICENSE-APACHE](LICENSE-APACHE))
- MIT license ([LICENSE-MIT](LICENSE-MIT))

at your option.

`monkeyshell_vt/src/vendored/` contains `alacritty_terminal` 0.25.1, distributed under Apache-2.0 — see `monkeyshell_vt/vendor/LICENSE` and `NOTICE`.

The Ubuntu Sans font (Regular, Medium and SemiBold, copyright Canonical Ltd) is embedded unmodified under the Ubuntu Font Licence 1.0 — see `assets/fonts/UbuntuFontLicence-1.0.txt` and [THIRD_PARTY.md](THIRD_PARTY.md).
