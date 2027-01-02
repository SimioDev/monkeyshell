# Restoring the session

MonkeyShell can bring back the arrangement you had when you last used it: the tabs, how each one is split, and the folder of every pane. By default it does not keep processes alive: every restored pane starts a new shell in its folder, and what was running and what was on screen is gone. The option `keep_running` (below) changes that on Linux and macOS.

## Turning it on

```toml
[session]
restore = "off"    # "off" (default), "ask" or "on"
```

The same choice is in Preferences, Terminal, Session.

- `off`: nothing is saved and nothing is restored.
- `ask`: at startup a notice reads "Restore previous session (N tabs, M panes)" with the buttons Restore and Start clean. It stays until you answer. Start clean deletes the saved file. While the question is open nothing is saved, so the previous session cannot be overwritten by mistake. The notice is a toast, so `[ui] toasts = false` turns `ask` into `off`.
- `on`: the session is restored at startup without asking. A warning appears only if some folders no longer exist.

An unknown value means `off`.

## Keeping programs running

```toml
[session]
restore = "on"
keep_running = true   # default false; also in Preferences, Terminal, Session
```

With `keep_running` on (and `restore` set to `ask` or `on`), every new pane runs its shell inside a small background process, `monkeyshell host`, that owns the real pseudoterminal and keeps a copy of the screen. Closing the window detaches from those processes instead of ending them, and the next window reconnects each pane to its own shell: the same programs, the same environment, and the screen and scrollback redrawn as they were (colors, wide characters, the cursor and the input modes of full screen programs included). A build or an ssh connection keeps going while no window is open.

- Closing a pane, typing `exit` or ending the program still ends it, and then the background process ends too.
- A pane whose background process is gone (the machine restarted, you ran `monkeyshell session stop-hosts`) opens a fresh shell in its folder, as without the option.
- Each background process serves one window at a time, listens on a socket with mode 0600 inside your runtime directory and refuses any other user. A process nobody reconnects to for 7 days ends itself and its shell.
- Only panes created while the option was on are kept. Panes that run a command (`-e`, a profile with `command`, `ssh`) are kept too; after the window comes back they behave like any other pane, so when the command ends the pane follows your `exit_action` setting instead of the one the command was started with. The shell that restarts after an exit is a normal pane and is not kept.
- Not kept yet: the colors of the palette if you change theme while detached, and Windows (the option does nothing there).

```sh
monkeyshell session hosts        # background sessions that are running
monkeyshell session stop-hosts   # end all of them (do it with no window open)
```

## What is saved

The file is `$XDG_STATE_HOME/monkeyshell/session.json` (`~/.local/state/monkeyshell/session.json` when the variable is not set; `%LOCALAPPDATA%\monkeyshell` on Windows). On Unix it is created with mode 0600, written to a temporary file and renamed so a crash never leaves a half written file, and it is never larger than 256 KiB, 32 tabs, 24 panes per tab and 96 panes in total (a window above those limits saves the tabs that fit).

Saved:

- the tabs, in order, with their name and whether you renamed it;
- the tree of splits of each tab with the proportion of every division;
- the folder of every pane (from OSC 7 when the shell sends it, otherwise read from the shell process on Linux);
- the focused pane of each tab, the active tab and which pane is zoomed;
- which panes are in the broadcast group;
- as a suggestion only, the last command of a pane when the shell sends OSC 133 marks.

Never saved: what was on screen or in the scrollback, environment variables, the clipboard, passwords, the running command's output, and the processes themselves. The suggested command is not run and is not typed: it is shown in the title of the pane (`folder - last: command`) until you type something there. A command that looks like it carries a secret (it contains `password`, `token`, `secret`, `bearer`, `authorization`, `api_key`, `--key`, `_key=` or a URL with credentials) is dropped instead of saved. This is a best effort filter, not a guarantee: if you do not want any command remembered, keep `restore = "off"` or run `monkeyshell session clear`.

## When it is saved

- When the last window closes in an orderly way (the close button, the quit action, `exit` in the last pane does not count because there is nothing left to save).
- Every 10 seconds when the arrangement changed since the last save, from a separate thread, so a crash or a power cut costs at most 10 seconds and typing is never slowed down.

Only the primary instance saves. A second window started with `--new-instance` while another one is running never writes the file.

## When it is restored

Only when all of these hold: `restore` is `ask` or `on`, this process is the first instance (a later launch hands its request to the running window and opens a tab as usual), and the launch has no arguments that say what to run or where (`-e`, `-c`, `--working-directory`, `-l`, `-T`, `-p`, `--hold`, `--new-tab`, `monkeyshell ssh HOST`). Window options such as `-m`, `-f` and `--geometry` do not count.

A folder that no longer exists falls back to your home folder with a warning. A saved session that is damaged, too large, from a newer MonkeyShell, empty or beyond the limits is ignored with a warning, the file is kept next to the original as `session.json.broken`, and you start with one clean tab. Proportions that are not numbers or not positive are repaired, empty splits are dropped, and out of range indexes fall back to the first pane; none of this can crash the terminal.

## Commands

```sh
monkeyshell session show          # tabs, panes and folders of the saved session
monkeyshell session show --json   # the normalised file
monkeyshell session clear         # delete it
```

Neither opens a window nor touches a running instance. `show` exits with 1 when there is no usable session. The command palette also has "Forget saved session".

## File format

```json
{
  "version": 1,
  "active_tab": 0,
  "tabs": [
    {
      "tab": {
        "name": "api",
        "custom_name": true,
        "root": {
          "kind": "split",
          "orientation": "vertical",
          "children": [
            { "ratio": 1.0, "node": { "kind": "leaf", "cwd": "/home/me/api" } },
            { "ratio": 1.0, "node": { "kind": "leaf", "cwd": "/home/me/api/logs" } }
          ]
        }
      },
      "focused": 0,
      "leaves": [ { "group": false, "hint": "cargo test" }, { "group": false } ]
    }
  ]
}
```

`tab` has the same shape as a saved layout (`docs/config.md`), so both share the code that rebuilds a tab. `leaves` follows the order of the panes in the tree. A `version` higher than the one the program knows is never guessed: the file is set aside and ignored.
