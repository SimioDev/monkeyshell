# Changelog

All notable changes to MonkeyShell are listed here. The project follows semantic versioning while it is below 1.0: minor versions may change behavior.

## Unreleased

- Added: interface language, English and Spanish. Preferences > Global has a Language / Idioma selector (Automatic (system), English, Español) that changes every menu, dialog, overlay, tooltip, notice and desktop notification at once and is saved as `[ui] language = "auto" | "en" | "es"` (nothing is written while it is `auto`; an unknown value counts as `auto`). `auto` reads `LC_ALL`, `LC_MESSAGES`, `LANGUAGE` and `LANG` in that order. The catalog lives in `monkeyshell_ui/locales/{en,es}.txt`; tests check that both languages have the same keys and placeholders and that every key used in the code exists. Config keys, shortcut names, logs and `--help` are not translated. See `docs/i18n.md`.
- Changed: the tab bar is 36 px with rounded tabs. The active tab merges with the pane and has an accent line, inactive tabs have their own fill and dimmer text so they no longer blend into the bar, hovering lights a tab up, long titles end with an ellipsis instead of overlapping (also at 800 px with many tabs), the status dot is a round dot, the close button is faint on inactive tabs and highlights on hover, tabs are at most 220 px wide and the "+" button sits right after the last one. The pane title bars are 24 px, flat, with a git branch chip with its icon, a close button that appears on hover or focus and an accent underline on the focused pane instead of a filled block.
- Added: icon buttons at the right of the tab bar for Agents (with a counter of agents that need you), Changes, Ask Claude and Preferences, with tooltips that show their shortcuts. `[ui] show_toolbar_icons = false` hides them.
- Changed: the context menus have a shadow, rounded corners, an icon per entry, the shortcut as a key hint, separators between groups and a hover row, are kept inside the window (flipping at the edges) and never go under the tab bar; the tab menu opens right below the bar at the edge of its tab. "Toggle Broadcast Group Membership" is now "Broadcast Group Member".
- Changed: the close confirmation is a centered dialog with a danger button named after the action (Close pane, Close tab, Close tabs, Quit), the name of the running command, Cancel focused by default and the existing "Don't ask again" checkbox. Enter now activates the focused button, which is Cancel, instead of closing.
- Changed: renaming a tab happens in place over the tab with a small hint under the bar, renaming a pane opens a popover under its title bar, search is a pill inside the focused pane showing "2 of 3" with previous/next buttons (no match turns it red), and the command palette is a spotlight at the top center with grouped rows (Panes, Tabs, Terminal, Claude, Plugins, App), icons, the matched letters highlighted, shortcuts as key caps and an empty state.
- Changed: Ask Claude is a floating panel on the right that no longer covers the tab bar, with a header (model and a status chip: Thinking with the elapsed time, Done, Failed), the compose box with suggestions, a waiting skeleton, streamed markdown (paragraphs, bold, inline code, bullet and numbered lists, links as underlined text, code blocks with Copy and Insert) and a footer with time, cost and context use. Insert types the block into the focused pane without pressing Enter, drops control characters and respects bracketed paste; without bracketed paste a multi-line block is joined into one line so it cannot run.
- Added: in-window notices (toasts) at the bottom right while the window has focus, for finished or blocked agents, long commands and config problems, at most three at a time, closed automatically (errors stay until dismissed) and paused while hovered. With the window unfocused the desktop notifications are used as before. `[ui] toasts = false` turns them off.
- Changed: dialogs, Ask Claude, search, the command palette and Preferences share one visual theme. Surfaces, the three text levels, the accent and the status colors are derived from the terminal theme with WCAG AA contrast enforced, text is no longer painted pure white everywhere, controls have visible edges, and windows get a border, a shadow and consistent radii. The UI font is Ubuntu Sans (Regular, Medium and SemiBold, embedded, +1.4 MB in the binary; Ubuntu Font Licence 1.0, see THIRD_PARTY.md). The theme is reapplied when you change colors or the palette.
- Added: optional `[ui]` table with `accent` (hex; unset = automatic, falling back to ANSI blue when the focus border color is a saturated red too close to the danger color) and `show_toolbar_icons` (reserved for the tab bar icon buttons of a later release). Nothing is written to the file while both are at their defaults.
- Fixed: the Agents view no longer shows a missing-glyph box for the status dots and the git branch; Changes, the Agents view and notices take their colors from the theme, so they stay readable on light themes.
- Fixed: About shows the repository instead of "not published yet".

## 0.5.1 - 2026-12-18

- Fixed: moving between panes with Alt+arrows (and Alt+Shift+arrows to swap) now goes to the pane that is really adjacent on that side, instead of the one whose center was closest. With one pane on top and two below, Alt+Left from the bottom right pane now reaches the bottom left pane in one press.

## 0.5.0 - 2026-12-18

- Fixed/Changed: Ask Claude no longer offers to run commands; the last command is optional context when you type a question. The prompt now tells Claude it has no tools or internet, a typed question comes first with the last command as secondary context, and the compose box has an "Include the last command and its output" checkbox (checked by default). With it unchecked and a question typed, only the question is sent; with no question and it unchecked, Send stays inactive. An empty block no longer stops you from sending a typed question.
- Added: `[terminal] confirm_close_running` (default `true`, also in Preferences > Terminal). With `false`, closing a pane, tab, the other tabs or the window with a command running no longer asks. The confirmation dialog has a "Don't ask again" checkbox that sets it to `false` when you confirm Close.
- Changed: Ask Claude opens a compose box first, with an optional question of your own and a read-only preview of exactly what will be sent (command, output, exit code, character count). Enter sends, Esc cancels, and an empty question sends the automatic explanation as before. Typing in the box never reaches the shell. New `[claude] confirm_before_send` (default `true`, also in Preferences); `false` keeps the immediate send.
- Fixed: a block with no command and no output (just the prompt) is no longer sent to Claude; the panel shows "Nothing to explain yet: run a command first." and nothing is launched.
- With an empty `reply_language` and a question, the prompt asks for the reply in the language of the question.
- Added: MonkeyShell now answers the OSC 7501 Program Status Protocol probe (`ESC ] 7501 ; ? ST`), so programs that check for support first, such as Claude Code 2.1.295 or later, report their working, blocked and done state to the agents view, the tab dot and the control socket.
- OSC 7501 reports now support `id=` child records (up to 64 per pane), `kind` and `app`, and `clear` with or without an id. Reports that break the protocol limits are discarded whole. Working and blocked fall back to idle at the next prompt (OSC 133 A) and when the foreground job ends.
- New `[agents]` config table: `detect`, `heuristics`, `heuristics_output`, `launcher` and `[[agents.known]]` profiles merged by `id` over the built-in ones (Claude Code, Codex, Gemini CLI, Antigravity `agy`, OpenCode including `opencode-native`, Amp, Aider, Goose and Cursor CLI). `enabled = false` hides a built-in profile.
- The foreground process of each pane is recognized as an agent by process name or command line. The agents view shows the agent name in its own color, and `list_panes` reports `agent` and `agent_status_source`.
- Added: agent status heuristics for panes with a recognized agent, from window titles, OSC 9;4 progress, OSC 9 and OSC 777 notifications and output activity. An OSC 7501 report always wins, `[agents] heuristics = false` turns them all off and `heuristics_output = false` turns off only the output guess. A heuristic done is shown as "Done or waiting" and `list_panes` reports `agent_status_source: "heuristic"`. The built-in profiles ship no title glyphs because none were captured from a real session; fill `title_working`, `title_idle` and `title_blocked` per agent if you want title matching.
- Added: `monkeyshell agent-status <state> [--kind] [--app] [--msg] [--json-ok] [--tty]`, for agent hooks, with tmux passthrough, ancestor tty fallback and an always-zero exit code. Child shells now get `MONKEYSHELL=1`.
- Added: `docs/agents.md` with the agent capability matrix, hook fragments for Claude Code, Codex, Gemini CLI, Antigravity, OpenCode and Aider (each marked with what could not be verified), and the limits of the heuristics.

## 0.4.0 - 2026-12-17

- Changed: Ask Claude is now off by default and can be enabled in Preferences or with `[claude] enabled = true`. Configs that already have a `[claude]` table without `enabled` keep it on. When off, the menu entry, palette action and shortcut are gone; when on without the Claude CLI installed, the panel says so.
- Added: `[claude] reply_language` (and a Preferences field) to force the language of the reply.
- New Appearance page in Preferences with an editable 16-color palette (`colors.palette`), live preview, a Reset palette button and the presets Default, Solarized Dark, Dracula, Gruvbox Dark and Tango. The default palette is the one used until now. Colors 16 to 255 are unchanged. An invalid hex falls back to the default of that position only, and missing or extra entries are tolerated.
- `bold_is_bright` (default off) and `allow_bold` (default on) in `[colors]`.
- New `[cursor]` section: `shape`, `blink`, `blink_interval_ms` (100 to 2000, default 530), `color` and `unfocused` (`hollow`, `none` or `same`). Defaults keep the current look. Applications still control shape and blinking through DECSCUSR while they have it set, and `CSI 0 SP q` returns to the configured values. Blinking redraws only the cursor row, only while the window is focused, stays solid while you type and costs nothing when idle.
- `inactive_pane_dim` (0.0 to 0.8, default 0.0) fades panes without focus, and never panes that receive a broadcast. Only the panes whose focus changed are redrawn.
- `title_active_color`, `title_inactive_color` and `title_broadcast_color` color the pane title bars; text color adapts for contrast.
- Profiles save and restore the palette, cursor, dimming, bold and title color settings. Older profiles load unchanged.
- New `[terminal]` config section with a Terminal page in Preferences. Shell and startup: `shell` (empty means `$SHELL`, then `/bin/sh`; a missing shell falls back and prints a warning in the pane), `login_shell` (argv0 gets a leading dash), `command` (run as `shell -c "command"`, passed as one argument with no substitution) and `working_directory` (new tabs and splits; `~` is expanded; empty inherits the focused pane's folder when the shell reports it via OSC 7).
- Scrollback: `scrollback_lines` (0 to 100000, default 10000, 0 means no history), `scroll_on_output` (default off) and `scroll_on_keystroke` (default on). Unlimited history is not offered.
- `exit_action`: `close` (default), `hold` (keeps the pane with "Process exited with code N, press Enter to close") or `restart` (relaunches the shell; three exits under 2 s in a row stop it and hold the pane).
- `bell`: `none`, `visual`, `audible` and `urgent`, as a string or a list. `features.bell_flash` still works and maps to `visual` when `bell` is absent. Audible plays the system bell sound without blocking (at most one per 250 ms), urgent flags the window only while it is unfocused.
- Copy and paste: `copy_on_selection`, `smart_copy`, `disable_mouse_paste` and `word_chars` (default `-,./?%&#:_=+@~`). Releasing a selection keeps filling both the primary selection and the clipboard by default; set `copy_on_selection = false` to use the primary selection only, as Terminator does.
- Malformed `[terminal]` values fall back per field to their defaults and never discard the rest of the config. The saved file now always includes the `[terminal]` section.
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
