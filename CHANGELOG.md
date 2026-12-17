# Changelog

All notable changes to MonkeyShell are listed here. The project follows semantic versioning while it is below 1.0: minor versions may change behavior.

## Unreleased

- Security: plugin archive import moved to `zip` 9.9 (fixes RUSTSEC-2026-0367, 0368, 0369, 0429, 0545 and 0548) and `serde_json` 1.0.157 (RUSTSEC-2026-0649, 0650, 0659). Import now also rejects encrypted entries, duplicate names, absolute and backslash paths, and never keeps setuid, setgid or sticky bits.
- Dependencies: `toml` 1.x, `base64` 0.23, `sha2` 0.11, `pollster` 1.0, `ab_glyph` 0.2.33, and replacements for yanked `serde`, `pin-project-lite` and `owned_ttf_parser` releases. Config, layout and plugin state files keep their format; floats such as `background_opacity` are now written in shortest form (`0.85`), and the old long form still loads.
- CI: `actions/checkout` v7 and `softprops/action-gh-release` v3.
- Known advisories RUSTSEC-2026-0253 (`lru`, via `glyphon`) and RUSTSEC-2026-0192 (`ttf-parser`, unmaintained) have no fix yet and are documented in `SECURITY.md`.
- Agents overview (`Ctrl+Shift+D`, `show_agents`, also in the command palette and Preferences, Keybindings): every pane of every tab with its state (dot plus text), folder and git branch, ordered blocked, error, working, done, idle. Up/Down and Enter or click jump to the pane, Esc closes. It updates live while open.
- Tabs show a colored dot with the most urgent agent status of their panes (blocked, error, working, done) and reserve room for it. Respects `features.agent_status_indicator`.
- Pane titles show the git branch of the pane's folder (`features.pane_branch`, default on, checkbox in Preferences, Features). Detached HEAD shows the short hash and agent worktrees are marked. The lookup is read-only, hardened, cached for a few seconds and runs off the render thread. A long title is shortened before the branch is.
- Jump to the previous or next prompt (`Ctrl+Shift+Z` / `Ctrl+Shift+N`) and copy or select the output of the last finished command (`Ctrl+Shift+L` / `Ctrl+Shift+S`). They need OSC 133 from the shell and do nothing without it.
- Desktop notification when a command that ran longer than `features.long_command_seconds` (default 15, clamped to 3 to 3600) finishes while the window is unfocused or the pane is not the focused one. New `features.long_command_notifications` flag, both controls in Preferences, Features.
- Plugin actions can declare a `shortcut`. It only works for enabled, confirmed plugins, never overrides an application shortcut, is ignored while a dialog is open, and is shown in the menu, the palette and Preferences, Plugins, where conflicts and invalid shortcuts are reported.
- Pane titles are centered in their bar.
- Git changes view, opened from the command palette or its shortcut.
- Ask Claude runs the CLI without tools, MCP servers, slash commands, session files or user settings, so terminal text cannot trigger tool use and a question costs a fraction of before.
- Ask Claude streams the answer and its header shows the model, elapsed time, input and output tokens, cost in USD and context window use.
- New `[claude]` config section (`model`, `show_usage`) with matching controls in Preferences, Features.

## 0.3.0

- Pane title bar on every split pane: terminal or folder title, agent status dot, close button, double-click to rename, drag onto another pane to swap.
- Resize panes with Ctrl+Shift+Arrows or by dragging a divider; swap neighbours with Alt+Shift+Arrows.
- Command palette on Ctrl+Shift+Space: every action and every enabled plugin action, fuzzy filtered.
- Fix: egui overlays no longer panic in debug builds when a frame is skipped.

## 0.2.0

- The project is now called MonkeyShell (formerly MonkeyCode): crates, binary, config directory (`~/.config/monkeyshell`), environment variables (`MONKEYSHELL_*`), desktop entry and repository.
- `install.sh` migrates an existing configuration and removes the old install.

## 0.1.0

- First public release: tabs and splits, mouse and touch input, clipboard and PRIMARY selection, links, scrollback search, live preferences, Claude panel, plugins with import and export, control socket.
