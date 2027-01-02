export const GUIDES = ['configuration', 'keybindings', 'plugins', 'panes', 'claude', 'ssh', 'mcp'] as const;
export type Guide = (typeof GUIDES)[number];

export type CfgRow = { k: string; type: string; def: string; next?: boolean };
export type CfgSection = { id: string; head: string; next?: boolean; rows: CfgRow[] };

export const CONFIG: CfgSection[] = [
  {
    id: 'root',
    head: '(top level)',
    rows: [
      { k: 'font_family', type: 'string', def: '"JetBrainsMono Nerd Font Mono"' },
      { k: 'font_size', type: 'float', def: '13.0' },
      { k: 'active_profile', type: 'string', def: 'unset' },
    ],
  },
  {
    id: 'colors',
    head: '[colors]',
    rows: [
      { k: 'background', type: 'hex', def: '"#282c34"' },
      { k: 'foreground', type: 'hex', def: '"#ffffff"' },
      { k: 'background_opacity', type: 'float', def: '1.0' },
      { k: 'selection_background', type: 'hex', def: 'unset' },
      { k: 'divider_color', type: 'hex', def: '"#3a3a3a"' },
      { k: 'focus_border_color', type: 'hex', def: '"#5e9eff"' },
      { k: 'palette', type: 'list of 16 hex', def: 'built-in palette' },
      { k: 'bold_is_bright', type: 'bool', def: 'false' },
      { k: 'allow_bold', type: 'bool', def: 'true' },
      { k: 'inactive_pane_dim', type: 'float', def: '0.0' },
      { k: 'title_active_color', type: 'hex', def: 'unset' },
      { k: 'title_inactive_color', type: 'hex', def: 'unset' },
      { k: 'title_broadcast_color', type: 'hex', def: 'unset' },
    ],
  },
  {
    id: 'cursor',
    head: '[cursor]',
    rows: [
      { k: 'shape', type: 'string', def: '"block"' },
      { k: 'blink', type: 'bool', def: 'false' },
      { k: 'blink_interval_ms', type: 'integer', def: '530' },
      { k: 'color', type: 'hex', def: 'unset' },
      { k: 'unfocused', type: 'string', def: '"hollow"' },
    ],
  },
  {
    id: 'terminal',
    head: '[terminal]',
    rows: [
      { k: 'shell', type: 'string', def: '""' },
      { k: 'login_shell', type: 'bool', def: 'false' },
      { k: 'command', type: 'string', def: '""' },
      { k: 'working_directory', type: 'string', def: '""' },
      { k: 'scrollback_lines', type: 'integer', def: '10000' },
      { k: 'scroll_on_output', type: 'bool', def: 'false' },
      { k: 'scroll_on_keystroke', type: 'bool', def: 'true' },
      { k: 'exit_action', type: 'string', def: '"close"' },
      { k: 'bell', type: 'string or list', def: '["visual"]' },
      { k: 'copy_on_selection', type: 'bool', def: 'true' },
      { k: 'smart_copy', type: 'bool', def: 'false' },
      { k: 'disable_mouse_paste', type: 'bool', def: 'false' },
      { k: 'word_chars', type: 'string', def: '"-,./?%&#:_=+@~"' },
      { k: 'confirm_close_running', type: 'bool', def: 'true' },
      { k: 'focus', type: 'string', def: '"click"' },
      { k: 'ime', type: 'bool', def: 'true' },
      { k: 'paste_images', type: 'string', def: '"path"' },
      { k: 'scrollbar', type: 'string', def: '"auto"' },
    ],
  },
  {
    id: 'features',
    head: '[features]',
    rows: [
      { k: 'agent_status_indicator', type: 'bool', def: 'true' },
      { k: 'external_input_flash', type: 'bool', def: 'true' },
      { k: 'bell_flash', type: 'bool', def: 'true' },
      { k: 'agent_notifications', type: 'bool', def: 'true' },
      { k: 'agent_notify_done', type: 'bool', def: 'true' },
      { k: 'agent_notify_blocked', type: 'bool', def: 'true' },
      { k: 'agent_notify_error', type: 'bool', def: 'true' },
      { k: 'clickable_urls', type: 'bool', def: 'true' },
      { k: 'control_socket', type: 'bool', def: 'true' },
      { k: 'pane_titlebar', type: 'bool', def: 'true' },
      { k: 'pane_branch', type: 'bool', def: 'true' },
      { k: 'long_command_notifications', type: 'bool', def: 'true' },
      { k: 'long_command_seconds', type: 'integer', def: '15' },
      { k: 'config_hot_reload', type: 'bool', def: 'true' },
    ],
  },
  {
    id: 'claude',
    head: '[assistant]',
    rows: [
      { k: 'provider', type: 'string', def: '"auto"' },
      { k: 'acknowledge_tool_access', type: 'bool', def: 'false' },
      { k: 'model', type: 'string', def: 'unset' },
      { k: 'show_usage', type: 'bool', def: 'true' },
      { k: 'enabled', type: 'bool', def: 'false' },
      { k: 'reply_language', type: 'string', def: 'unset' },
      { k: 'confirm_before_send', type: 'bool', def: 'true' },
    ],
  },
  {
    id: 'font',
    head: '[font]',
    rows: [{ k: 'ligatures', type: 'bool', def: 'false' }],
  },
  {
    id: 'agents',
    head: '[agents]',
    rows: [
      { k: 'detect', type: 'bool', def: 'true' },
      { k: 'heuristics', type: 'bool', def: 'true' },
      { k: 'heuristics_output', type: 'bool', def: 'true' },
      { k: 'launcher', type: 'string', def: '"claude"' },
    ],
  },
  {
    id: 'agents_known',
    head: '[[agents.known]]',
    rows: [
      { k: 'approve_keys', type: 'string', def: '""' },
      { k: 'deny_keys', type: 'string', def: '""' },
      { k: 'confirm_keys', type: 'bool', def: 'true' },
    ],
  },
  {
    id: 'ssh_hosts',
    head: '[[ssh.hosts]]',
    rows: [
      { k: 'name', type: 'string', def: 'the host' },
      { k: 'host', type: 'string', def: 'required' },
      { k: 'user', type: 'string', def: 'unset' },
      { k: 'port', type: 'integer', def: 'unset' },
      { k: 'jump', type: 'string', def: 'unset' },
      { k: 'identity_file', type: 'string', def: 'unset' },
      { k: 'extra_args', type: 'list of strings', def: '[]' },
      { k: 'notes', type: 'string', def: '""' },
    ],
  },
  {
    id: 'completion',
    head: '[completion]',
    rows: [
      { k: 'mode', type: 'string', def: '"on-demand"' },
      { k: 'max_results', type: 'integer', def: '12' },
    ],
  },
  {
    id: 'completion_sources',
    head: '[completion.sources]',
    rows: [
      { k: 'git', type: 'bool', def: 'true' },
      { k: 'npm', type: 'bool', def: 'true' },
      { k: 'make', type: 'bool', def: 'true' },
      { k: 'cargo', type: 'bool', def: 'true' },
      { k: 'ssh', type: 'bool', def: 'true' },
      { k: 'kube', type: 'bool', def: 'true' },
      { k: 'paths', type: 'bool', def: 'true' },
    ],
  },
  {
    id: 'mcp',
    head: '[mcp]',
    next: true,
    rows: [
      { k: 'enabled', type: 'bool', def: 'true', next: true },
      { k: 'allow_remember', type: 'bool', def: 'true', next: true },
    ],
  },
  {
    id: 'session',
    head: '[session]',
    rows: [
      { k: 'restore', type: 'string', def: '"off"' },
      { k: 'keep_running', type: 'bool', def: 'false' },
    ],
  },
  {
    id: 'updates',
    head: '[updates]',
    rows: [{ k: 'check', type: 'bool', def: 'true' }],
  },
  {
    id: 'interface',
    head: '[ui]',
    rows: [
      { k: 'accent', type: 'hex', def: 'unset' },
      { k: 'show_toolbar_icons', type: 'bool', def: 'true' },
      { k: 'toasts', type: 'bool', def: 'true' },
      { k: 'language', type: 'string', def: '"auto"' },
    ],
  },
];

export type KeyRow = { id: string; configKey?: string; combos: string[][]; next?: boolean };

const C = 'Ctrl';
const S = 'Shift';

export const BINDABLE: KeyRow[] = [
  { id: 'split_vertical', configKey: 'split_vertical', combos: [[C, S, 'E']] },
  { id: 'split_horizontal', configKey: 'split_horizontal', combos: [[C, S, 'O']] },
  { id: 'close_pane', configKey: 'close_pane', combos: [[C, S, 'W']] },
  { id: 'toggle_zoom', configKey: 'toggle_zoom', combos: [[C, S, 'X']] },
  { id: 'new_tab', configKey: 'new_tab', combos: [[C, S, 'T']] },
  { id: 'next_tab', configKey: 'next_tab', combos: [[C, 'PageDown']] },
  { id: 'prev_tab', configKey: 'prev_tab', combos: [[C, 'PageUp']] },
  { id: 'move_tab_left', configKey: 'move_tab_left', combos: [[C, S, 'PageUp']] },
  { id: 'move_tab_right', configKey: 'move_tab_right', combos: [[C, S, 'PageDown']] },
  { id: 'rename_tab', configKey: 'rename_tab', combos: [[C, S, 'R']] },
  { id: 'toggle_broadcast', configKey: 'toggle_broadcast', combos: [[C, S, 'G']] },
  { id: 'toggle_broadcast_group_member', configKey: 'toggle_broadcast_group_member', combos: [[C, S, 'B']] },
  { id: 'zoom_in', configKey: 'zoom_in', combos: [[C, '=']] },
  { id: 'zoom_out', configKey: 'zoom_out', combos: [[C, '-']] },
  { id: 'zoom_reset', configKey: 'zoom_reset', combos: [[C, '0']] },
  { id: 'copy_selection', configKey: 'copy_selection', combos: [[C, S, 'C']] },
  { id: 'paste_clipboard', configKey: 'paste_clipboard', combos: [[C, S, 'V']] },
  { id: 'select_all', configKey: 'select_all', combos: [[C, S, 'A']] },
  { id: 'clear_scrollback', configKey: 'clear_scrollback', combos: [[C, S, 'K']] },
  { id: 'open_search', configKey: 'open_search', combos: [[C, S, 'F']] },
  { id: 'open_palette', configKey: 'open_palette', combos: [[C, S, 'Space']] },
  { id: 'open_preferences', configKey: 'open_preferences', combos: [[C, S, 'P']] },
  { id: 'ask_claude', configKey: 'ask_claude', combos: [[C, S, 'Y']] },
  { id: 'show_changes', configKey: 'show_changes', combos: [[C, S, 'J']] },
  { id: 'show_agents', configKey: 'show_agents', combos: [[C, S, 'D']] },
  { id: 'next_attention', configKey: 'next_attention', combos: [[C, S, 'H']] },
  { id: 'toggle_fullscreen', configKey: 'toggle_fullscreen', combos: [['F11']] },
  { id: 'complete_env', configKey: 'complete_env', combos: [[C, S, 'I']] },
  { id: 'prev_prompt', configKey: 'prev_prompt', combos: [[C, S, 'Z']] },
  { id: 'next_prompt', configKey: 'next_prompt', combos: [[C, S, 'N']] },
  { id: 'copy_last_output', configKey: 'copy_last_output', combos: [[C, S, 'L']] },
  { id: 'select_last_output', configKey: 'select_last_output', combos: [[C, S, 'S']] },
];

export const FIXED: KeyRow[] = [
  { id: 'focus', combos: [['Alt', 'Arrows']] },
  { id: 'resize', combos: [[C, S, 'Arrows']] },
  { id: 'swap', combos: [['Alt', S, 'Arrows']] },
  { id: 'tab_n', combos: [['Alt', '1'], ['Alt', '9']] },
  { id: 'scroll_page', combos: [[S, 'PageUp'], [S, 'PageDown']] },
  { id: 'scroll_ends', combos: [[S, 'Home'], [S, 'End']] },
  { id: 'wheel_zoom', combos: [[C, 'Wheel']] },
  { id: 'open_url', combos: [[C, 'Click']] },
  { id: 'plugin', combos: [[C, S, 'letter / digit / F1-F12 …']] },
];

export const CODE: Record<string, { lang: string; title: string; code: string }> = {
  'config-full': {
    lang: 'toml',
    title: '~/.config/monkeyshell/monkeyshell.toml',
    code: `font_family = "JetBrainsMono Nerd Font Mono"
font_size = 13.0

[colors]
background = "#282c34"
foreground = "#ffffff"
background_opacity = 1.0
selection_background = "#3e4451"
divider_color = "#3a3a3a"
focus_border_color = "#5e9eff"
palette = [
  "#1d1f21", "#cc6666", "#b5bd68", "#f0c674", "#81a2be", "#b294bb", "#8abeb7", "#c5c8c6",
  "#666666", "#d54e53", "#b9ca4a", "#e7c547", "#7aa6da", "#c397d8", "#70c0b1", "#eaeaea",
]
bold_is_bright = false
allow_bold = true
inactive_pane_dim = 0.0
title_active_color = "#3a5a8c"
title_inactive_color = "#20242c"
title_broadcast_color = "#9c4a1a"

[cursor]
shape = "block"
blink = false
blink_interval_ms = 530
color = "#ffcc00"
unfocused = "hollow"

[terminal]
shell = ""
login_shell = false
command = ""
working_directory = ""
scrollback_lines = 10000
scroll_on_output = false
scroll_on_keystroke = true
exit_action = "close"
bell = ["visual"]
copy_on_selection = true
smart_copy = false
disable_mouse_paste = false
word_chars = "-,./?%&#:_=+@~"
confirm_close_running = true
focus = "click"
ime = true

[features]
agent_status_indicator = true
external_input_flash = true
bell_flash = true
agent_notifications = true
clickable_urls = true
control_socket = true
pane_titlebar = true
pane_branch = true
long_command_notifications = true
long_command_seconds = 15

[assistant]
enabled = true
model = "haiku"
show_usage = true

[keybindings]
split_vertical = "ctrl+shift+e"
open_palette = "ctrl+shift+space"
`,
  },
  'config-minimal': {
    lang: 'toml',
    title: 'monkeyshell.toml',
    code: `font_size = 14.0

[terminal]
scrollback_lines = 50000
exit_action = "hold"
bell = ["visual", "urgent"]
`,
  },
  'keys-rebind': {
    lang: 'toml',
    title: 'monkeyshell.toml',
    code: `[keybindings]
new_tab = "ctrl+shift+i"
toggle_zoom = "ctrl+shift+m"
`,
  },
  'plugin-toml': {
    lang: 'toml',
    title: 'my-plugin/plugin.toml',
    code: `id = "my-plugin"
name = "My plugin"
version = "1.0.0"
author = "you"
description = "Copy the selection in upper case"
permissions = ["read_selection", "write_clipboard"]

[[actions]]
id = "shout"
label = "Copy in upper case"
command = ["./run.sh"]
input = "selection"
output = "clipboard"
shortcut = "ctrl+shift+u"
`,
  },
  'plugin-run': {
    lang: 'bash',
    title: 'my-plugin/run.sh',
    code: `#!/bin/sh
tr '[:lower:]' '[:upper:]'
`,
  },
  'plugin-cli': {
    lang: 'bash',
    title: 'shell',
    code: `monkeyshell plugin validate ./my-plugin
monkeyshell plugin install ./my-plugin.mcplugin
monkeyshell plugin install ./my-plugin --yes
monkeyshell plugin list
monkeyshell plugin remove my-plugin
`,
  },
  'plugin-layout': {
    lang: 'text',
    title: 'my-plugin/',
    code: `my-plugin/
  plugin.toml
  run.sh
`,
  },
  'install-release': {
    lang: 'bash',
    title: 'shell',
    code: `tar xzf monkeyshell-*-x86_64-linux.tar.gz
cd monkeyshell-*-x86_64-linux
./install.sh
`,
  },
  'claude-model': {
    lang: 'toml',
    title: 'monkeyshell.toml',
    code: `[assistant]
provider = "claude"
model = "haiku"
show_usage = false
`,
  },
  'claude-args': {
    lang: 'bash',
    title: 'what runs',
    code: `claude -p "<prompt>" --output-format stream-json --verbose --include-partial-messages \\
  --tools "" --strict-mcp-config --no-session-persistence \\
  --disable-slash-commands --setting-sources "" [--model <model>]
`,
  },
  'claude-bin': {
    lang: 'bash',
    title: 'shell',
    code: `MONKEYSHELL_CLAUDE_BIN=/path/to/claude monkeyshell
`,
  },
  'mcp-claude': {
    lang: 'bash',
    title: 'shell',
    code: `claude mcp add monkeyshell -- monkeyshell mcp
`,
  },
  'mcp-codex': {
    lang: 'toml',
    title: '~/.codex/config.toml',
    code: `[mcp_servers.monkeyshell]
command = "monkeyshell"
args = ["mcp"]
tool_timeout_sec = 180
`,
  },
  'mcp-opencode': {
    lang: 'json',
    title: 'opencode.json',
    code: `{
  "mcp": {
    "servers": {
      "monkeyshell": {
        "type": "local",
        "command": ["monkeyshell", "mcp"],
        "timeout": { "execution": 180000 }
      }
    }
  }
}
`,
  },
  'mcp-config': {
    lang: 'toml',
    title: 'monkeyshell.toml',
    code: `[mcp]
enabled = true
allow_remember = true
`,
  },
  'config-path': {
    lang: 'bash',
    title: 'shell',
    code: `MONKEYSHELL_CONFIG=/path/to/other.toml monkeyshell
`,
  },
};
