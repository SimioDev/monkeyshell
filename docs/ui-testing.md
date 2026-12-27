# UI testing harness

MonkeyShell can be opened, driven and photographed by a script, without
showing anything on the real desktop.

Pieces:

- `MONKEYSHELL_UI_CONTROL=1` turns on the `ui_*` operations of the control
  socket (see `docs/2026-11-22-monkeyshell-control-socket-protocol.md`).
- `tools/headless.py` starts a throwaway Wayland compositor with a virtual
  monitor (`gnome-shell --headless` on this machine; `weston`, `cage` and
  `sway` are tried if installed). It has its own `WAYLAND_DISPLAY` socket and
  its own D-Bus session, so no window ever appears on the real screen or takes
  focus. Only the processes it started are signalled.
- `tools/msui.py` launches an instance, connects to its socket and exposes
  `state()`, `action(name)`, `key(...)`, `click/drag/wheel(...)`,
  `resize(w, h)`, `screenshot(path)`, `sync()`, `type_text(...)`,
  `read_pane(...)`, `zombies()` and `kill()`. Standard library only.
- `tools/soak.py` is a seeded random tester that checks invariants after every
  step.
- `tools/latency.py` measures key to echo and key to presented frame, output
  throughput and idle CPU of a private instance (see `docs/perf/2026-12-latency.md`).

## Quick start

```sh
cargo build
python3 tools/msui.py --screenshot /tmp/first.png   # open headless, dump state, take a PNG
python3 tools/soak.py --seed 1-5 --steps 300         # 5 seeds x 300 random steps
python3 tools/soak.py --seed 3 --steps 60 --screenshots --out /tmp/soak-3
```

From Python:

```python
import sys; sys.path.insert(0, "tools")
from msui import MonkeyShell

with MonkeyShell(headless=True, size=(1000, 700)) as ms:
    ms.action("split_vertical")
    ms.type_text("echo hello\n")
    ms.sync()
    ms.screenshot("/tmp/split.png")
    print([p["rect"] for p in ms.state()["tabs"][0]["panes"]])
```

`MonkeyShell(...)` refuses to open a window on the real desktop: pass
`headless=True` (own compositor) or an explicit `display=`. Other options:
`args=` (extra command line options, for example `["--geometry", "100x30"]`; the harness always adds `--new-instance` so a test never forwards to a running MonkeyShell of the user), `binary=` (default `target/debug/monkeyshell`), `use_installed=True`
(`~/.local/bin/monkeyshell`), `config_text=` (TOML written to a private
`MONKEYSHELL_CONFIG`), `software_gpu=True` (sets `VK_ICD_FILENAMES` to
lavapipe, `/usr/share/vulkan/icd.d/lvp_icd.json`, for machines without a GPU).

`python3 tools/headless.py probe` lists which compositors and software Vulkan
drivers are available.

## Soak tester

Options: `--seed N|A-B|a,b,c`, `--steps`, `--size WxH` (initial window),
`--variant` (`default`, `notitlebar`, `noscrollback`, `hold`, `restart`,
`dim`, `palette`, `smallfont`, `bigfont`), `--screenshots` (PNG after every
relevant step), `--out DIR`, `--allow inv1,inv2` (ignore known open bugs),
`--rss-limit-mib`, `--verbose`.

The random step menu: split, close pane, new/close tab (menu, middle click,
confirmation dialog), next/previous/move tab, zoom, window resize, pane resize
and focus by keyboard, pane swap, divider drag, pane-title drag, tab and pane
rename, palette / search / preferences / git changes / agents overlays, typing
commands, `yes | head -n 100000`, `cat` of a large file, broadcast, context
menu, tab bar clicks, scrolling, mouse selection, large pastes, font zoom,
full-screen programs, shell exit.

Invariants checked after each step (`tools/soak.py` docstring has the same
list): `alive`, `responsive`, `bounds`, `tiling`, `grid`, `focus`, `modal`,
`drags`, `zombies`, and at the end `resources` (RSS growth, thread and fd
growth relative to the warm-up).

On failure it saves `<seed>-<variant>-<WxH>-FAIL.png` and
`...-fail.json` (every concrete socket operation sent). Reproduce with the
same flags, or replay exactly and shrink it:

```sh
python3 tools/soak.py --replay soak-out/seed4-default-800x600-fail.json
python3 tools/soak.py --replay soak-out/seed4-default-800x600-fail.json --minimize
```

`--minimize` delta-debugs the action list (at most ~30 replays) and writes
`...-fail-min.json`.

## Capture recipe

`docs/design/capture/capture.py` takes the overlay screenshots used by the
redesign: it builds its own fake `claude` and a demo git repository in a temp
dir, opens a headless instance and saves one PNG per state.

```sh
BIN=$PWD/target/debug/monkeyshell OUT=/tmp/caps python3 docs/design/capture/capture.py 1280 800 ctx,palette,prefs
```

States: `ctx,rename,palette,search,changes,agents,claude,closeconfirm,prefs,agentsrun`
(default all). `NX`, `NAVY0` and `NAVDY` place the Preferences navigation
clicks (the window position and the nav pitch change between releases and
sizes). Frames are about 3 MB, quantize them before committing. The latest
set is in `docs/design/after-step3/`, the starting point in `docs/design/before/`.

`docs/design/capture/capture7.py WIDTH HEIGHT [dark,owner,one,eight]` photographs the chrome (tab bar, pane titles, hover states, context menus) with several tabs, agent states and the owner's red theme; the output of the last run is in `docs/design/after-step7/`.

`docs/design/capture/capture6.py WIDTH HEIGHT [prefs,prefs-search,changes,agents]` photographs every Preferences page (moving between pages with Ctrl+Tab), the Changes view over a demo repository with staged, unstaged, untracked and deleted files and the Agents view with simulated states (OSC 7501). `LANGUAGE_CODE=en|es` makes `capture.py` and `capture7.py` run with `[ui] language` set, and `docs/design/capture/capture_i18n_switch.py WIDTH HEIGHT` changes the language from Preferences with the window open and photographs before and after; the set of the language work is in `docs/design/i18n/` (`en/`, `es/`, `switch/`). See `docs/i18n.md`.

## Scrollbar

`ui_state` reports per pane `scrollbar` (`mode`, `history`, `offset`, `visible`, `alpha`, `hover`, `dragging`, `track`, `thumb` and `zone` rectangles, `marks`). `ui_mouse` `wheel` over a pane scrolls it; `drag` from the thumb centre moves the offset; a `click` in the zone below the thumb jumps one page and `double_click` near the bottom of the track returns to offset 0. Captures of the three states are in `docs/design/after-scrollbar/`.

## Environment completion

`ui_state` reports `completion` (`mode`, `open` and, while the list is open, `pane_id`, `selected`, `typed` and `candidates` with `label`, `kind`, `detail`, `delete` and `insert`, the exact text the shell would receive) and, per pane, `prompt_marks` and `editing_line` (the text between the prompt mark and the cursor, `null` away from the prompt). The `complete_env` action opens the list; `ui_key` with `down`, `enter`, `tab` and `escape` drives it. The shell of the test must send OSC 133 marks: with `zsh`, point `ZDOTDIR` at a directory whose `.zshrc` sources `shell-integration/zsh-integration.zsh`. Use a private `XDG_RUNTIME_DIR` for the whole run so the instance, its control socket and the compositor never touch the live ones.

## Limits

- Screenshots come from the frame MonkeyShell presents to the compositor, so
  they show exactly what MonkeyShell drew (no window decorations).
- Synthetic input goes through the application's own event handlers, not the
  compositor, so it does not test the compositor's keyboard/pointer protocol
  (focus handling, key repeat, IME, real clipboard).
- Headless GNOME Shell renders with the machine's GPU through EGL; the
  application itself uses wgpu/Vulkan on the same adapter.

`ui_state` reports `toasts` (`title`, `body`, `actions` and the `rect` in pixels) and `session` (`restore`, `owner`, `pending_restore` with `tabs` and `panes` while the question of `restore = "ask"` is open, and the `path` of the session file). To test restoring, start every instance with `--new-instance` and a private `XDG_RUNTIME_DIR` and `XDG_STATE_HOME`, build the tabs, `ui_quit`, and start another instance with the same `XDG_STATE_HOME` and `[session] restore = "on"` in its config.
