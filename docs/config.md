# Configuration: live reload, `config check` and image paste

The file is `~/.config/monkeyshell/monkeyshell.toml` (or the path in `MONKEYSHELL_CONFIG`). The reference of every key is in the README and on the website; this page covers three behaviours around the file.

## Live reload

`[features] config_hot_reload` (default `true`, switch in Preferences, Features) makes a running MonkeyShell notice edits to the file and apply them without restarting.

How it works:

- Once a second the file's modification time, size and inode are compared with the last state the app has seen. A change must be seen on two consecutive checks before the file is read, so an editor that is halfway through writing is not loaded.
- Editors that save by writing a temporary file and renaming it over the original (vim, VSCode, most others) are detected because the inode changes. A file that disappears for an instant is not a change; the running settings stay as they are until a file is there again.
- Writes made by MonkeyShell itself (closing Preferences, "always" on an agent key offer, the language switch) are recorded when they happen and never trigger a reload, so there is no reload loop. A reload never writes the file.
- The file is loaded with the same tolerant loader as at startup. If the whole file is rejected (invalid TOML, a bad core color, a wrong type in `font_size`, `font_family` or `[features]`) the running settings are kept as they were, an in-window notice names the reason and, when it is known, the line, and the text is also printed on standard error. The file is not overwritten and no `.broken` copy is made on a reload. If you then change something in Preferences, the broken text is first copied to `monkeyshell.toml.broken` and only then replaced by the running settings.
- With `config_hot_reload = false` edits are ignored. Turning it back on in the file works: a file that enables it is applied.
- A successful reload shows a short "Configuration reloaded" notice (turn in-window notices off in Preferences, Features, to silence it).

### What is applied live

| Section | Live |
| --- | --- |
| `font_family`, `font_size` | Yes. Cell size is measured again and every pane is resized. A per-pane zoom is reset. |
| `[colors]` | Yes: background, foreground, opacity, selection, divider, focus border, palette, `bold_is_bright`, `allow_bold`, `inactive_pane_dim`, title colors. |
| `[cursor]` | Yes: shape, blinking and interval, color, unfocused style. |
| `[font] ligatures` | Yes. |
| `[keybindings]` | Yes. |
| `[ui]` | Yes: language, accent, toolbar icons, in-window notices. |
| `[updates]` | Yes: `check` (the once-a-day look for a newer release) is read again at every check. |
| `[features]` | Yes for every switch except `control_socket`, which is read once at startup. |
| `[terminal]` | Live: `scrollback_lines` (existing panes; lowering it drops the oldest lines beyond the new limit), `word_chars`, `bell`, `copy_on_selection`, `smart_copy`, `disable_mouse_paste`, `confirm_close_running`, `focus`, `ime`, `paste_images`, `scrollbar`. |
| `[assistant]`, `[agents]` | Yes. |
| `active_profile` | The name is updated. The profile files are not applied again: the values written in the main file win. |

### What needs new panes or a restart

- New panes only: `[terminal] shell`, `login_shell`, `command`, `working_directory` and `exit_action` are read when a pane starts.
- Restart: `[features] control_socket`, the window options given on the command line, and anything not listed above.

## `monkeyshell config check [PATH]`

Validates a config file without opening a window and without touching the running instance (it only reads). With no path it checks the active file (`MONKEYSHELL_CONFIG` or the default); a missing default file is reported as "no config file yet" and exits 0, a missing explicit path is an error.

Each problem is printed as `FILE:LINE: error|warning: message` in the interface language, with the key path when there is one:

- errors: invalid TOML, a wrong type in a strict key, an invalid core color (`colors.background`, `colors.foreground`, `colors.selection_background`, `colors.divider_color`, `colors.focus_border_color`), an unreadable file. These are the problems that make MonkeyShell discard the whole file.
- warnings: unknown keys (reported with their full path, for example `terminal.scrollbak`), unknown action names or unparsable combinations in `[keybindings]`, an invalid optional color (`cursor.color`, `ui.accent`, title colors).

A last line summarises the counts. Exit codes: `0` nothing found, `1` warnings only, `2` at least one error. Wrongly typed values in the tolerant tables (for example `[terminal]`) fall back to their default without a message; the check does not report them.

## Pasting images into agents

Ctrl+Shift+V (and Paste in the context menu) pastes text as before. When the clipboard has no text but has an image, the image is saved and the path is typed instead, so an agent CLI running in the pane (Claude Code, Codex, OpenCode) can read the file.

- Where: `$XDG_RUNTIME_DIR/monkeyshell/images/<random id>.png`, the directory `0700` and the file `0600`, created with an exclusive open. Without `XDG_RUNTIME_DIR` the directory is `monkeyshell-<uid>` under the temporary folder; a directory that is a symlink or owned by someone else is refused.
- The path is wrapped in single quotes with the same quoting as dropped files, followed by a space, and goes through the hardened bracketed paste. It is never executed.
- Limit: 20 MiB. A bigger image is not saved and a notice says so.
- Formats: `image/png` is preferred. If only another common type is offered (JPEG, WebP, GIF, BMP) the bytes are saved untouched with the matching extension (`.jpg`, `.webp`, `.gif`, `.bmp`), because MonkeyShell has no image decoder. The first bytes are checked against the advertised type.
- Cleanup: files older than 24 hours are removed at startup and every hour. Only files with a name of this form are touched.
- `[terminal] scrollbar = "auto"` (default), `"always"` or `"never"`: the pane scrollbar; an unknown value means `auto`. Applied live; selector in Preferences, Terminal.
- `[terminal] paste_images = "path"` (default) or `"off"`; selector in Preferences, Terminal.

How the clipboard is read: text goes through `arboard` as before. `arboard` is built without its image support (that would add the `image` crate), so images are read by running `wl-paste` (Wayland, from `wl-clipboard`) or `xclip` (X11) without a shell, only when installed, with a 2 second timeout and in a separate thread, so the interface never waits for it. Without either tool, pasting an image does nothing. The reading is behind the `ClipboardImageSource` trait in `monkeyshell/src/clipboard_image.rs`.
