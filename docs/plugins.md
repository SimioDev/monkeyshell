# Writing and sharing plugins

A plugin adds actions to MonkeyShell's right-click menu. An action is a command that receives some terminal text on its standard input and puts its output somewhere.

## Layout

```
my-plugin/
  plugin.toml
  run.sh
```

## plugin.toml

```toml
id = "my-plugin"
name = "My plugin"
version = "1.0.0"
author = "you"
description = "What it does"
permissions = ["read_selection", "write_clipboard"]

[[actions]]
id = "go"
label = "Do the thing"
command = ["./run.sh"]
input = "selection"
output = "clipboard"
shortcut = "ctrl+shift+m"
```

- `id`: 1 to 40 characters, lowercase letters, digits and dashes.
- `command`: the program and its arguments, no shell. A path with a slash must stay inside the plugin folder; a plain name such as `python3` is looked up in `PATH`. The command runs with the plugin folder as its working directory.
- `input`: `none`, `selection`, `last_block` (the last finished command and its output) or `screen` (the visible text). It arrives on standard input. The environment variable `MONKEYSHELL_INPUT_KIND` says which one it was.
- `output`: `panel` (shown in a panel), `clipboard`, `paste` (typed into the pane, without a final newline) or `none`. A failing command is always shown in the panel.
- `timeout_secs` (optional, 1 to 300, default 30): how long one run may last before MonkeyShell kills it and its whole process group.
- `permissions`: every input and output an action uses must be declared: `read_selection`, `read_last_block`, `read_screen`, `write_clipboard`, `paste_to_pane`.
- `shortcut` (optional): a keyboard shortcut that runs the action, such as `ctrl+shift+m`. It must include ctrl and shift, plus one letter or digit, `f1` to `f12`, `pageup`, `pagedown`, `home`, `end`, `space` or `insert`. See below.

## Shortcuts

A shortcut only works while its plugin is enabled and confirmed, so a freshly imported plugin never gets one until you press "Trust and enable". It also does nothing while a dialog, the palette or the context menu is open; the key then goes to that window. If the action needs input that is missing, for example a selection, you get the same explanation as from the menu and the key is not sent to the terminal. A key that matches no enabled plugin shortcut reaches the terminal as usual.

MonkeyShell's own shortcuts always win: every binding in Preferences, Keybindings, and the fixed ones (Ctrl+Shift+Arrows resize panes). Between plugins, the first by plugin id keeps a contested shortcut and the other action runs without one. An invalid or conflicting shortcut never stops the plugin from installing. The action simply has no shortcut, and Preferences, Plugins says why next to it, for example "shortcut ignored: used by New tab". Working shortcuts are shown next to the action in the context menu and in the command palette.

## Command line

These work without opening a window and without touching a running MonkeyShell (the running one sees the change the next time it lists plugins):

```
monkeyshell plugin validate <folder|file.mcplugin>
monkeyshell plugin install <folder|file.mcplugin> [--yes]
monkeyshell plugin list
monkeyshell plugin remove <id|name>
```

`validate` checks the manifest, the archive limits and that every command with a path exists inside the plugin, and installs nothing. `install` extracts the plugin with the same hardened extraction as Preferences, prints the author, the permissions in your language, the commands it can run and the warning that it runs with your user permissions, then asks `Trust and enable? [y/N]` (`s` and `si` also count). Anything but yes, including end of input, removes it again. `--yes` skips the question for scripts. `list` prints one tab-separated line per plugin: id, name, version, state (`enabled`, `disabled` or `unconfirmed`) and the permission ids. Exit codes: 0 done, 1 refused or failed (invalid plugin, already installed, answer no, not found), 2 wrong usage.

## Sharing

In Preferences, Plugins, press Export on a plugin to get a `.mcplugin` file (a zip of the folder). To install one, press Import and give its path, or run `monkeyshell plugin install <file>`. Dropping a file on the window works only under X11: on Wayland winit 0.30 never delivers the drop event.

Importing never runs anything. MonkeyShell lists what the plugin asks for and the commands it can run, and nothing is enabled until you press "Trust and enable". If a plugin's files change afterwards, it is disabled until you review it again.

## Security

**A plugin is trusted code. There is no sandbox.** It runs with your own user permissions: the permission list is what the plugin declares and what you consent to, it does not stop the plugin from reading `~/.ssh`, opening a network connection or running `curl`. Read the scripts of a plugin you did not write before enabling it.

What MonkeyShell does limit on every run:

- Clean environment: the plugin gets only `PATH`, `HOME`, `LANG`, `LC_*`, `TERM`, `USER`, `XDG_CONFIG_HOME`, `XDG_DATA_HOME`, `XDG_CACHE_HOME`, `XDG_STATE_HOME`, plus `MONKEYSHELL_INPUT_KIND` and `MONKEYSHELL_PLUGIN_ID`. Tokens and keys in MonkeyShell's environment (`GITHUB_TOKEN`, `ANTHROPIC_API_KEY`, `SSH_AUTH_SOCK`, ...) are not passed, and neither are `XDG_RUNTIME_DIR` or `MONKEYSHELL_UI_CONTROL`, so the location of the control socket is not handed over. A plugin that needs an API key in its environment cannot get one yet.
- Time: `timeout_secs` (default 30, at most 300). When it expires MonkeyShell sends SIGKILL to the whole process group, so children and grandchildren that stayed in the group die too.
- Output: at most 1 MiB. Past that the run is killed and reported as failed; the partial text stays visible in the panel and is never copied or pasted.
- Archives are extracted defensively: paths that escape the plugin folder, symbolic links, more than 200 entries, files over 5 MB or more than 20 MB in total are rejected.
- Importing never runs anything and a changed plugin is disabled until you review it again.

What it does NOT limit, so you can decide with the facts:

- **The control socket.** MonkeyShell's control socket checks only that the caller has your user id. A plugin runs with that id, so it can still find `$XDG_RUNTIME_DIR/monkeyshell/control-<pid>.sock` by itself (the parent process id is `getppid()`; the runtime directory is derived from your user id) and read or type into any pane. Removing the variables only stops the casual route. A per-plugin channel as a descriptor handed to the plugin, which would answer only for the declared permissions, is designed but not built yet.
- **Memory.** No limit is applied. `RLIMIT_AS` was considered and left out because it caps address space, not memory in use, and breaks runtimes that reserve a lot of address space (Node, Go, the JVM), including the agent CLIs plugins call.
- **Files and network.** Nothing stops a plugin from reading or writing files you can, or from reaching the network.
- **Fork escapes.** A process that leaves the process group (`setsid`) survives a timeout kill.

"Trust and enable" means exactly that: you trust the author as much as a program you run in your terminal.

## Official plugins

`examples/plugins/` has four that work with today's API:

- `explain-error`: sends the last finished command and its output to the agent CLI you have (`claude`, `codex`, `llm` or `ollama`) and shows the explanation in a panel. Sends nothing, and says so, if none is installed.
- `redact-secrets`: copies the selection or the last output with cloud and git tokens, JWTs, private keys and URL passwords masked.
- `agent-cost`: tokens from the local Claude Code logs per model and project, and a cost estimate if you give it your own prices.
- `prompt-pack`: eight prompts for coding agents typed into the pane without Enter.

Each has a README with what it reads and what is not verified. Their checks run with `python3 -m unittest discover -s examples/plugin-tests` and as part of `cargo test -p monkeyshell_plugin`.

## Examples

See `examples/plugins/`.
