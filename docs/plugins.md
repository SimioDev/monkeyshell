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
- `permissions`: every input and output an action uses must be declared: `read_selection`, `read_last_block`, `read_screen`, `write_clipboard`, `paste_to_pane`.
- `shortcut` (optional): a keyboard shortcut that runs the action, such as `ctrl+shift+m`. It must include ctrl and shift, plus one letter or digit, `f1` to `f12`, `pageup`, `pagedown`, `home`, `end`, `space` or `insert`. See below.

## Shortcuts

A shortcut only works while its plugin is enabled and confirmed, so a freshly imported plugin never gets one until you press "Trust and enable". It also does nothing while a dialog, the palette or the context menu is open; the key then goes to that window. If the action needs input that is missing, for example a selection, you get the same explanation as from the menu and the key is not sent to the terminal. A key that matches no enabled plugin shortcut reaches the terminal as usual.

MonkeyShell's own shortcuts always win: every binding in Preferences, Keybindings, and the fixed ones (Ctrl+Shift+Arrows resize panes). Between plugins, the first by plugin id keeps a contested shortcut and the other action runs without one. An invalid or conflicting shortcut never stops the plugin from installing. The action simply has no shortcut, and Preferences, Plugins says why next to it, for example "shortcut ignored: used by New tab". Working shortcuts are shown next to the action in the context menu and in the command palette.

## Sharing

In Preferences, Plugins, press Export on a plugin to get a `.mcplugin` file (a zip of the folder). To install one, press Import and give its path, or drop the file on the MonkeyShell window.

Importing never runs anything. MonkeyShell lists what the plugin asks for and the commands it can run, and nothing is enabled until you press "Trust and enable". If a plugin's files change afterwards, it is disabled until you review it again.

## Security

Plugins run with your own user permissions. The permission list is what the plugin declares and what you consent to, not a sandbox. Read the scripts of a plugin you did not write before enabling it.

Archives are extracted defensively: paths that escape the plugin folder, symbolic links, more than 200 entries, files over 5 MB or more than 20 MB in total are rejected.

## Examples

See `examples/plugins/`.
