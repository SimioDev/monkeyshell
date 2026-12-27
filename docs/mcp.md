# MCP server for AI agents

`monkeyshell mcp` lets an agent that runs inside a MonkeyShell pane (Claude Code, Codex, OpenCode and any other MCP client) use the terminal as a tool: see its own pane, open a new tab with a command, ask you a question or leave you a notice. It is a thin client of the control socket of the running window. It never starts a window: with no MonkeyShell running, every tool answers with a clear error.

The server speaks the Model Context Protocol over stdio, JSON-RPC 2.0, one message per line. It is dual era:

- Modern protocol `2026-07-28` (the revision published on modelcontextprotocol.io as latest): stateless, each request carries `_meta."io.modelcontextprotocol/protocolVersion"`; `server/discover` is implemented and an unknown version gets `-32022` with the supported list. Claude Code 2.1.358 talks to MonkeyShell this way (checked by logging its first messages).
- Legacy revisions `2025-11-25`, `2025-06-18`, `2025-03-26` and `2024-11-05` through `initialize` and `notifications/initialized`: the server echoes the version when it knows it and otherwise answers with `2025-11-25`.

Also implemented: `ping`, `tools/list`, `tools/call`, `notifications/cancelled` (the pending dialog is withdrawn and no reply is sent), `-32601` for unknown methods, `-32700` for broken JSON, `-32600` for batches, non-objects and lines over 1 MiB, `-32602` for an unknown tool. Wrong arguments are tool errors (`isError: true`) with a message the model can act on. Only the `tools` capability is declared.

## Tools

| Tool | What it does | Needs your approval |
|---|---|---|
| `terminal_list_panes` | Lists panes: id, title, working directory, detected agent and state, `is_you`, `opened_by_you`. Only your own pane and the panes you opened with `terminal_run` unless `all=true`. | Only for `all=true` |
| `terminal_read` | Last N lines (default 100, at most 2000) or the last command block of a pane, capped at `max_chars` (default 20000, at most 100000), most recent text kept, `truncated` says when older text was cut. Without `pane_id` it reads your own pane. | Only for panes that are not yours |
| `terminal_run` | Runs a shell command in a new background tab (`$SHELL -c`, the tab stays open after the command ends, your active tab does not change) and returns its `pane_id`. It never types into a pane where you are working. | Always, with the full command visible |
| `terminal_notify` | Shows a notice in the window (and a desktop notification if the window is not in front). One per 1.5 seconds per pane. | No |
| `terminal_ask_user` | Shows a question with up to 8 option buttons and/or a text field and returns the answer. Timeout 5 to 600 seconds (default 120), Esc or Cancel makes the tool fail with a clear error. | It is the dialog itself |

Limits: command 4096 characters, message 500, question 1000, option 100, at most 8 options and at most 8 dialogs waiting at once (more get a `busy` error).

## What you see and what you decide

`terminal_run` and reading another pane open a modal dialog in the window: the full command (scrollable, with the working directory when given), who asks (the client name the agent sent, which the agent chooses itself, plus the pane it runs in), and the buttons **Allow once**, **Allow for this session** and **Deny**. Focus starts on Deny and Esc, a click outside the dialog or no answer within 120 seconds all deny. While a dialog is open the terminal does not receive keys.

- Every approved run shows a warning toast with the command, every read of another pane shows a toast, and every request (allowed, denied, notice, answer) is added to the activity log, which `monkeyshell` exposes through the control socket operation `activity_log` (entries have `kind`, `client`, `detail`). There is no log viewer in the window yet.
- "Allow for this session" lives in the memory of the window only, never on disk. It belongs to the requesting pane and ends when that pane closes (or when the window quits). A run grant lets that pane start further commands without a dialog (the toast and the log remain), so choose Allow once when unsure. `[mcp] allow_remember = false` removes the session button and ignores any grant.
- Panes an agent opened with `terminal_run` are readable by that same agent without a dialog (you approved the command). Another agent still has to ask.
- Output is cleaned before it leaves the window: escape sequences (CSI, OSC, DCS, APC), control characters and invisible bidirectional marks are removed, every string is size capped.

## Settings

```toml
[mcp]
enabled = true
allow_remember = true
```

Both keys are in Preferences, Features, "AI agents (MCP)". `enabled = false` makes every tool answer "MonkeyShell MCP is disabled by the user" (checked by `monkeyshell mcp` from the config file and again by the window); `monkeyshell mcp` itself still starts and still answers `initialize` and `tools/list`, so agents do not show it as broken. The window reads `enabled` live; `monkeyshell mcp` re-reads the file at every call.

## Threat model, honestly

What this protects against: an agent that obeys instructions it should not obey (a prompt injection in a web page, an issue or a file) and uses the MCP tools. Its reach is limited to its own pane, and anything that executes code or reads other panes needs a human click on a dialog that shows the real command.

What it does not protect against: **malicious local code.** Any process of your user can open the control socket (`$XDG_RUNTIME_DIR/monkeyshell/control-<pid>.sock`, mode 0600, same-uid check by `SO_PEERCRED`) and use its existing operations (`read_pane`, `send_input`...) with no dialog, and an agent that can run shell commands in its pane can do the same without MCP. MCP is not a security boundary against that; it is a control over agents that go through it. In the same way:

- `MONKEYSHELL_PANE_ID` is only a claim: a process that sets it to another pane id is believed. Pane ids are small numbers.
- The agent name in the dialog is whatever the client sent in `clientInfo`.
- An approved command runs with all your privileges, in your shell, outside any sandbox.
- A tool call that waits for a dialog blocks that call only; the agent keeps waiting until you answer or the timeout ends.
- `ui_*` operations of the socket stay disabled unless the window was started with `MONKEYSHELL_UI_CONTROL=1`; a dialog cannot be answered through them otherwise.

The operation added to the socket is `mcp_call` (see `docs/2026-11-22-monkeyshell-control-socket-protocol.md`). It is served only to connections of the same uid like every other one. The window validates all arguments again, so a client other than `monkeyshell mcp` gets the same limits.

## Register it

Start the agent from a MonkeyShell pane (the pane exports `MONKEYSHELL_PANE_ID` and `MONKEYSHELL_CONTROL_SOCKET`; an agent started elsewhere gets "not started from a MonkeyShell pane").

**Claude Code** (checked: `claude mcp add` and `claude mcp list` showed it Connected with Claude Code 2.1.358):

```sh
claude mcp add monkeyshell -- monkeyshell mcp
```

Use `--scope user` to make it available in every project. Remove it with `claude mcp remove monkeyshell`.

**Codex** (`~/.codex/config.toml`; format from the official Codex documentation, [unverified]: Codex is not installed here, so it was not run):

```toml
[mcp_servers.monkeyshell]
command = "monkeyshell"
args = ["mcp"]
tool_timeout_sec = 180
```

Codex waits 60 seconds for a tool by default, which is shorter than a dialog that nobody has answered yet; `tool_timeout_sec = 180` avoids it. `codex mcp add monkeyshell -- monkeyshell mcp` writes the same table [unverified].

**OpenCode** (`opencode.json`; `opencode mcp add --global monkeyshell -- monkeyshell mcp` was run and wrote exactly this shape with OpenCode 2.6.6, the connection itself was not tested):

```json
{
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
```

Older OpenCode releases used `"mcp": { "monkeyshell": { "type": "local", "command": [...], "enabled": true } }`; the current schema marks that form deprecated. The tool timeout key is `timeout.execution` in milliseconds in the current schema [unverified for older releases].

## Uninstall

Remove the server from each agent (`claude mcp remove monkeyshell`, delete the `[mcp_servers.monkeyshell]` table, delete the `monkeyshell` entry of OpenCode) or set `[mcp] enabled = false` to keep the registration but refuse every tool. Nothing else is installed: no files, services or settings outside the config file.

## Checking it by hand

```sh
printf '%s\n' '{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-11-25"}}' \
  '{"jsonrpc":"2.0","id":2,"method":"tools/list"}' | monkeyshell mcp
```

Inside a pane, `tools/call` with `terminal_read` returns the pane text. The protocol, the tools and the permission rules are covered by unit tests in `monkeyshell/src/mcp/` and `monkeyshell/src/mcp_app.rs`; it was also checked against a real instance without a screen (dialog denied with Esc, allowed with a click, tab opened in the background, question answered by a click) with the harness of `docs/ui-testing.md`; the captures are in `docs/design/after-mcp/`.
