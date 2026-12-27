# Coding agents in MonkeyShell

MonkeyShell shows the state of coding agents (a dot on the tab, the agents view on `Ctrl+Shift+D`, `agent_status` in the control socket) without tying itself to one vendor. The state has five values: idle, working, done, blocked and error. It comes from one of three sources, in this order of priority:

1. **OSC 7501** (Program Status Protocol), either emitted by the agent itself or by a hook that runs `monkeyshell agent-status`. When a pane has received any 7501 report, nothing else is consulted for that pane.
2. **Heuristics**, only on a pane where the foreground process was recognized as an agent. They are approximations. In the agents view a heuristic "done" reads "Done or waiting", and `list_panes` reports `agent_status_source: "heuristic"`.
3. Nothing. A pane with no recognized agent and no 7501 report stays idle; a long `make` is never mistaken for an agent.

Status of this document: written 2026-12-18. Hook formats were checked against the vendors' current documentation on that day. Anything that could not be confirmed is marked **[unverified]**. No agent other than Claude Code was installed on the machine used to write it, so no fragment below has been exercised against a real agent except where stated.

## Capability matrix

Yes = supported with a documented mechanism. Partial = works with the limits described. No = no mechanism. "Live" says what was observed running the real binary; "docs" means only the vendor documentation was read.

| Agent | Detected by process | State by hook or protocol | State by heuristic | Notes |
|---|---|---|---|---|
| Claude Code | Yes (`claude`, path `@anthropic-ai/claude-code`) | Yes: native OSC 7501 (v2.1.295 or later, per its terminal docs) and hooks (docs) | Partial: OSC 9;4 progress; title glyphs only if you fill them in | Live: starting `claude` in a pty sends the `ESC ] 7501 ; ?` probe that MonkeyShell answers. Hooks were not exercised. |
| Codex CLI | Yes (`codex`) | Yes: hooks `UserPromptSubmit`, `PermissionRequest`, `Stop` (docs); `notify` only reports turn complete | Partial: OSC 9 or BEL via `tui.notification_method` (docs) | Not installed here: docs only. |
| Gemini CLI | Yes (`gemini`, path `@google/gemini-cli`) | Yes: `BeforeAgent`, `AfterAgent`, `Notification` (docs) | Partial: it sets a window title, glyphs not captured here | Not installed: docs only. See the service warning below. |
| Antigravity CLI (`agy`) | Yes (`agy`) | Partial: `PreInvocation` and `Stop`; no permission event (docs) | Partial: activity only | Not installed: docs only. |
| OpenCode (`opencode`, `opencode-native`) | Yes | Partial: a plugin, event names not documented **[unverified]** | Partial: activity only | `opencode-native` is a Rust client in preview. That it shares the server and plugins with `opencode` is **[unverified]**: no official source was found. Not installed. |
| Aider | Yes (`python` running `aider`) | Partial: `--notifications-command`, "ready" only (docs) | Partial: activity only | Not installed: docs only. |
| Goose | Yes (`goose`) | No documented mechanism | Partial: activity only | Not installed. |
| Amp | Yes (`amp`) | No documented mechanism | Partial: activity only | Not installed. |
| Cursor CLI | Yes (`cursor-agent`) | No: it does not emit 7501 (an open request on its forum) | Partial: activity only | Not installed. |

Detection looks at the process name and command line of each pane's foreground job (`[agents]` in the config, merged by `id` with the built-in profiles). A wrapper such as `node`, `npx`, `uv run` or `bash -c` is looked through one level. Agents run inside `ssh`, `docker` or deeper wrapper chains are not detected as agents, but the pane is shown as a remote session (see Remote agents below) and a 7501 report that travels back through ssh still works.

## The `monkeyshell agent-status` command

```
monkeyshell agent-status <idle|working|done|blocked|error|clear> [--kind permission|question|auth] [--app ID] [--msg TEXT] [--json-ok] [--tty PATH]
```

- It writes `ESC ] 7501 ; state=<state>[:kind=<kind>][:app=<id>][:msg=<base64>] BEL`. `kind` is only sent with `blocked`. `msg` is stripped of control characters, cut to 512 bytes and base64 encoded. MonkeyShell itself ignores `msg`.
- Destination, in order: `--tty`, `/dev/tty`, then the first `/dev/pts/N` found on fd 0 to 2 of the nearest ancestor process. If none works it does nothing.
- Inside tmux (`$TMUX` set) the sequence is wrapped in tmux passthrough, which needs `set -g allow-passthrough on`.
- With `MONKEYSHELL_ASK=1` in the environment no sequence is written, so hooks do not disturb the state while MonkeyShell runs an agent in the background.
- `--json-ok` prints `{}` on stdout, for agents whose hooks require JSON. Extra positional arguments (such as the JSON Codex passes to `notify`) are ignored.
- The exit code is always 0, so a hook never breaks the agent.
- Child shells get `MONKEYSHELL=1`, so a hook can tell it runs under MonkeyShell. `tools/monkeyshell-agent-status` is an equivalent `sh` script for machines without the binary on `PATH`; it only takes the state.

## Hook fragments

Each fragment lists what was confirmed against the official documentation on 2026-12-18.

### Claude Code

Only needed as a fallback: with a recent Claude Code, MonkeyShell answers its probe and it reports on its own. File `~/.claude/settings.json`. The nesting (event, matcher group, hooks with `type` and `command`) and the six event names are confirmed in https://code.claude.com/docs/en/hooks, as are the `Notification` matcher values used here. No stdout is printed, which that page documents as success.

```json
{
  "hooks": {
    "UserPromptSubmit": [{ "hooks": [{ "type": "command", "command": "monkeyshell agent-status working" }] }],
    "PermissionRequest": [{ "hooks": [{ "type": "command", "command": "monkeyshell agent-status blocked --kind permission" }] }],
    "Notification": [{ "matcher": "permission_prompt|elicitation_dialog|agent_needs_input", "hooks": [{ "type": "command", "command": "monkeyshell agent-status blocked --kind question" }] }],
    "Stop": [{ "hooks": [{ "type": "command", "command": "monkeyshell agent-status done" }] }],
    "StopFailure": [{ "hooks": [{ "type": "command", "command": "monkeyshell agent-status error" }] }],
    "SessionEnd": [{ "hooks": [{ "type": "command", "command": "monkeyshell agent-status clear" }] }]
  }
}
```

Inside tmux, Claude Code checks tmux instead of the terminal for 7501 support, so hooks are the reliable path there.

### Codex CLI

File `~/.codex/config.toml`. The `[[hooks.<Event>]]` and `[[hooks.<Event>.hooks]]` tables with `type` and `command`, the optional `matcher`, the event names and the trust review are confirmed in https://learn.chatgpt.com/docs/hooks. Hooks that are not managed do not run until you trust them with `/hooks`. Only `Stop` gets `--json-ok`, because that event needs JSON on stdout; for the others empty output is documented as success. That `{}` is accepted by `Stop` is **[unverified]** (the page says plain text is invalid there but does not name the minimum valid value).

```toml
[[hooks.UserPromptSubmit]]
[[hooks.UserPromptSubmit.hooks]]
type = "command"
command = "monkeyshell agent-status working"

[[hooks.PostToolUse]]
[[hooks.PostToolUse.hooks]]
type = "command"
command = "monkeyshell agent-status working"

[[hooks.PermissionRequest]]
[[hooks.PermissionRequest.hooks]]
type = "command"
command = "monkeyshell agent-status blocked --kind permission"

[[hooks.Stop]]
[[hooks.Stop.hooks]]
type = "command"
command = "monkeyshell agent-status done --json-ok"
```

`PostToolUse` returns to working after a permission is granted, since there is no "approved" event. Minimal fallback that only reports "done": `notify = ["monkeyshell", "agent-status", "done"]` (documented: the program receives one JSON argument, which the command ignores; only `agent-turn-complete` exists). Codex can also emit OSC 9 itself: `tui.notification_method` is `auto`, `osc9` or `bel` and `tui.notification_condition` is `unfocused` or `always`; the documented example types for `tui.notifications` include `approval-requested`. What text it puts in the OSC 9 message is **[unverified]**.

### Gemini CLI

File `~/.gemini/settings.json`. The structure (event, array of groups with `matcher` and `hooks`, handlers with `type`, `command`, optional `name`) and the event names `BeforeAgent`, `AfterAgent`, `BeforeTool`, `SessionEnd` and `Notification` are confirmed in https://geminicli.com/docs/hooks/. The page says stdout must be only the final JSON object and does not say whether `{}` or empty output is accepted, so `--json-ok` is **[unverified]** here. What `Notification` fires on, and whether it covers permission prompts, is **[unverified]** (the page lists no notification types).

```json
{
  "hooks": {
    "BeforeAgent": [{ "hooks": [{ "name": "ms-working", "type": "command", "command": "monkeyshell agent-status working --json-ok" }] }],
    "BeforeTool": [{ "matcher": ".*", "hooks": [{ "name": "ms-working-tool", "type": "command", "command": "monkeyshell agent-status working --json-ok" }] }],
    "Notification": [{ "hooks": [{ "name": "ms-blocked", "type": "command", "command": "monkeyshell agent-status blocked --kind permission --json-ok" }] }],
    "AfterAgent": [{ "hooks": [{ "name": "ms-done", "type": "command", "command": "monkeyshell agent-status done --json-ok" }] }],
    "SessionEnd": [{ "hooks": [{ "name": "ms-clear", "type": "command", "command": "monkeyshell agent-status clear --json-ok" }] }]
  }
}
```

**Service warning.** Per Google's announcement (https://developers.googleblog.com/en/an-important-update-transitioning-gemini-cli-to-antigravity-cli/, read 2026-12-17), Gemini CLI stopped serving consumer accounts (Google AI Pro, Ultra and free Code Assist) on 2026-06-18 and was replaced by Antigravity CLI. It keeps working with a paid API key or Enterprise licences. Do not invest in Gemini-specific setup unless you are in one of those cases.

### Antigravity CLI (`agy`)

File `~/.gemini/config/hooks.json` (the global path; `.agents/hooks.json` for a project). Confirmed in https://antigravity.google/docs/hooks?tab=cli: the top-level key is a hook name, under it the event names (`SessionStart`, `PreInvocation`, `PostInvocation`, `PreToolUse`, `PostToolUse`, `Stop`) each map to an array of groups whose `hooks` hold `type` and `command`. That `{}` is valid stdout for `PreInvocation`, `Stop` and `SessionStart` is **[unverified]**: the page only documents `{}` for `PostToolUse`.

```json
{
  "monkeyshell": {
    "PreInvocation": [{ "hooks": [{ "type": "command", "command": "monkeyshell agent-status working --json-ok" }] }],
    "Stop": [{ "hooks": [{ "type": "command", "command": "monkeyshell agent-status done --json-ok" }] }],
    "SessionStart": [{ "hooks": [{ "type": "command", "command": "monkeyshell agent-status idle --json-ok" }] }]
  }
}
```

There is no permission or notification event, so "blocked" cannot be reported. `Stop` also fires when the user cancels, and its stdout is read for a `decision`; `{}` is not documented to mean "do nothing".

### OpenCode (and `opencode-native`)

Global plugin `~/.config/opencode/plugins/monkeyshell.js`. The auto-discovery locations (`.opencode/plugins/` and the config directory equivalent) are confirmed in https://opencode.ai/docs/plugins/. The **event names are not in the current documentation** (the v2 server page shows `ctx.event.subscribe` and only `config.updated` as an example type) so everything in the handler below is **[unverified]**: it is the classic plugin form and event names reported by third parties, and must be checked against the installed binary before relying on it. It writes straight to `/dev/tty` so it does not depend on `PATH`.

```js
import { writeFileSync } from "node:fs"
const emit = (state) => {
  try { writeFileSync("/dev/tty", "\u001b]7501;state=" + state + "\u0007") } catch {}
}
export const MonkeyShell = async () => ({
  event: async ({ event }) => {
    if (event.type === "session.idle") emit("done")
    else if (event.type === "session.error") emit("error")
    else if (event.type === "permission.asked") emit("blocked")
    else if (event.type === "session.status") emit("working")
  },
})
```

`session.status` may also fire when returning to idle; filter on its `status` value once you see it in a real capture. Whether `opencode-native` loads the same plugins is **[unverified]**.

### Aider

File `.aider.conf.yml`. The keys `notifications` and `notifications_command` (and `AIDER_NOTIFICATIONS`, `AIDER_NOTIFICATIONS_COMMAND`) are confirmed in https://aider.chat/docs/usage/notifications.html. It fires when the model has finished and Aider waits for input, so only "done" is possible.

```yaml
notifications: true
notifications_command: monkeyshell agent-status done
```

### Goose, Amp, Cursor CLI

No hook or notification mechanism was found in their documentation. They rely on the heuristics below.

## Answering from MonkeyShell (attention tray)

The agents view (`Ctrl+Shift+D`) lists every pane, and `next_attention` (default `Ctrl+Shift+H`, rebindable, also in the command palette) jumps to the next pane whose agent is blocked or in error, starting with the one that has waited longest and cycling through them across tabs. If nobody needs you it says so. The counter on the toolbar icon counts blocked and error panes. When a pane reported a blocked `kind` through OSC 7501 (permission, question or sign-in) the row shows it.

A blocked agent's toast has a **Jump** button. That is all MonkeyShell can do on its own: the **Approve** and **Deny** buttons exist only for a profile that defines the keys to send.

**The approve keys are not preconfigured.** Every agent changes its interface between versions, and no key sequence has been checked against a real agent here, so guessing would risk sending the wrong answer to a permission prompt. You define them per profile in `[[agents.known]]`, for example after trying the keys by hand:

```toml
[[agents.known]]
id = "claude"
approve_keys = "1"
deny_keys = "3"
confirm_keys = true
```

The `"1"` and `"3"` above only show the shape of the setting; they are not a recommendation. Use whatever your agent's prompt expects.

- `approve_keys` and `deny_keys` are TOML strings. `"y"` sends one key; `"1\r"` sends the key and Enter. Every control character is removed except carriage return, line feed and tab, so Escape and cursor sequences cannot be sent. At most 32 characters. Empty (the default for every profile) means no button.
- The keys are written straight to that pane's pty, not pasted, so an agent that reads single keys sees them. They go to the pane that reported the block, whatever pane has the focus, and the focus does not move. Nothing is sent if that pane is no longer blocked when you confirm.
- `confirm_keys` (default `true`) makes every press ask "Send 'y' to Claude Code in ~/project?" first, in the row or in a toast. The confirmation has a "Don't ask again" button that writes `confirm_keys = false` for that profile. With it off, Approve sends immediately.
- In the agents view `A` approves and `D` denies the selected row, `Enter` confirms and `Esc` cancels a pending question.
- A profile is found through the detected agent or, for a pane with no detected process, the `app=` field of the OSC 7501 report, which `monkeyshell agent-status --app ID` sets.

## Remote agents

When the foreground job of a pane is `ssh`, `mosh`, `docker exec` or `docker run` with `-i` or `-t`, `podman exec`, `kubectl exec` with `-i` or `-t`, or `devcontainer`, the Agents view shows the pane with a chip such as `ssh · prod`, `docker · web` or `kubectl · prod/api-0`. The target is read from the command line of that process; nothing is run and nothing is contacted.

What MonkeyShell can and cannot see:

- It cannot see the processes of the other machine or container: `/proc` is local. A remote `claude` is not recognized as an agent, and the heuristics that depend on the agent profile (title glyphs, the profile's own detection) do not apply.
- The state of a remote agent comes only from OSC 7501 (`ESC ] 7501 ; state=... BEL`) that the remote side writes to its terminal, which travels through ssh, mosh, `docker exec -t` or `kubectl exec -t` like any other output, and from the window titles and notifications that already reach the pane. Without a report the pane stays idle.
- `docker run` and `kubectl exec` without `-t` have no terminal, so nothing can come back.
- The `monkeyshell agent-status` subcommand does not exist on the remote host. Use the `printf` forms below.

### Emitting OSC 7501 from the remote host

```sh
ms_status() { printf '\033]7501;state=%s\007' "$1" > /dev/tty; }
ms_status working
ms_status done
printf '\033]7501;state=blocked:kind=permission\007' > /dev/tty
printf '\033]7501;state=clear\007' > /dev/tty
```

States are `idle`, `working`, `done`, `blocked`, `error` and `clear`; `kind` (`permission`, `question`, `auth`) is only sent with `blocked`. Writing to `/dev/tty` matters because hooks usually run with stdout redirected.

Inside tmux on the remote host the sequence must be wrapped and tmux must let it through. Enable it once for the pane (`tmux set -p allow-passthrough on`) or for everything (`set -g allow-passthrough on` in `~/.tmux.conf`), then wrap each report:

```sh
printf '\033Ptmux;\033\033]7501;state=%s\007\033\\' "$1" > /dev/tty
```

If you also run tmux on your own machine, the same option is needed there.

### Hook fragments for the remote host

Claude Code, `~/.claude/settings.json` on the remote host (same events as above, with `printf` instead of the subcommand):

```json
{
  "hooks": {
    "UserPromptSubmit": [{ "hooks": [{ "type": "command", "command": "printf '\\033]7501;state=working\\007' > /dev/tty" }] }],
    "PermissionRequest": [{ "hooks": [{ "type": "command", "command": "printf '\\033]7501;state=blocked:kind=permission\\007' > /dev/tty" }] }],
    "Stop": [{ "hooks": [{ "type": "command", "command": "printf '\\033]7501;state=done\\007' > /dev/tty" }] }],
    "StopFailure": [{ "hooks": [{ "type": "command", "command": "printf '\\033]7501;state=error\\007' > /dev/tty" }] }],
    "SessionEnd": [{ "hooks": [{ "type": "command", "command": "printf '\\033]7501;state=clear\\007' > /dev/tty" }] }]
  }
}
```

Codex CLI, `~/.codex/config.toml` on the remote host:

```toml
[[hooks.UserPromptSubmit]]
[[hooks.UserPromptSubmit.hooks]]
type = "command"
command = "printf '\\033]7501;state=working\\007' > /dev/tty"

[[hooks.PermissionRequest]]
[[hooks.PermissionRequest.hooks]]
type = "command"
command = "printf '\\033]7501;state=blocked:kind=permission\\007' > /dev/tty"

[[hooks.Stop]]
[[hooks.Stop.hooks]]
type = "command"
command = "printf '\\033]7501;state=done\\007' > /dev/tty; printf '{}'"
```

OpenCode: the plugin shown above already writes to `/dev/tty` and needs no change; install it on the remote host. Its event names stay **[unverified]**.

Not verified against a real remote agent: the hook fragments were adapted from the local ones and the OSC path was checked with the `printf` forms only (see `docs/ssh.md`).

## Heuristics and their limits

They apply only to a pane with a recognized agent, never when that pane has received an OSC 7501 report, and can be turned off with `[agents] heuristics = false`. `heuristics_output = false` turns off only the output-activity guess.

- Window title: the first character of the title is compared with the profile fields `title_working`, `title_idle` and `title_blocked` (each is a set of characters). **The built-in profiles ship these empty**, because no real title could be captured: the only agent installed here, Claude Code, sent no title in the capture that was taken (it only showed its trust prompt and the 7501 probe), and the glyphs other tools use come from issues and docs, not from a capture. Fill them in `[[agents.known]]` from your own capture (`script -q -c <agent> /tmp/cap.typescript`, then look for `ESC ] 0 ;` or `ESC ] 2 ;`). When a title shows working or idle, the output-activity guess is switched off for that pane.
- OSC 9;4 progress (the ConEmu form): `1` or `3` is working, `0` is done (or idle if it was not working), `2` is error. Other values are ignored.
- OSC 9 and OSC 777;notify notifications: a one-off "look at me". They map to done, or to blocked if the text contains "approval", "permission" or "approve" (the real text of each agent is **[unverified]**). The text is only used to classify and is never shown. `OSC 9;9` and other ConEmu sub-commands that start with a number and a semicolon are ignored.
- Output activity: 256 or more bytes within one second is working, unless the user typed in the last 300 ms (the echo of typing does not count). Output within 500 ms after a resize is ignored. After 3 seconds of silence, working becomes done. It never produces blocked or error.

Honest limits:

- Silence is ambiguous: "finished" and "waiting for your permission" look the same, which is why a heuristic done is labelled "Done or waiting". Notifying is still right, since the user has to look, but MonkeyShell cannot say which it is.
- An agent that redraws a spinner while idle, or a long task that prints nothing, gives false working or done.
- Only OSC 7501 (native or from a hook) tells blocked apart reliably.
- Working and blocked fall back to idle at the next prompt (OSC 133 A) and when the foreground job ends; done and error persist until the next report.

## Not done yet in this batch

## Launcher

New Agent Worktree types the launch command of `[agents] launcher` (default `claude`) in the new tab and leaves it for you to review; it never presses Enter. Each profile in `[[agents.known]]` has `launch`, an argv with a `{prompt}` marker, and `initial_prompt`. With `initial_prompt = false` only the bare command is typed and the task is dropped.

| Agent | Typed command | Status |
|---|---|---|
| `claude` | `claude '<task>'` | Verified with `--help` of the installed binary (interactive by default) |
| `opencode` | `opencode --prompt '<task>'` | Verified: `--prompt` exists on the root command (`opencode run` takes a message instead) |
| `codex` | `codex '<task>'` | Not verified (binary not installed here) |
| `gemini` | `gemini -i '<task>'` | Not verified |
| `antigravity` | `agy '<task>'` | Not verified |
| `amp`, `aider`, `goose`, `cursor-agent` | the bare command | Not verified, no initial prompt |

## Ask AI providers

The Ask AI panel (`Ctrl+Shift+Y`) sends text only when you ask. `[assistant] provider` picks the CLI that answers (`auto` by default: the agent detected in the focused pane, then the first verified one in `PATH`, `claude` before `opencode`). `MONKEYSHELL_ASK_BIN` overrides the binary of any provider.

| Provider | Command | Output | Without tools | Status |
|---|---|---|---|---|
| `claude` | `claude -p` with `--tools ""`, no MCP, no settings, no persistence | stream-json | Yes | Verified |
| `opencode` | `opencode run [--model M] <prompt>` | plain text, ANSI removed | No guarantee | Command exists in the installed 2.6.6; no successful run could be captured (no provider configured here), so its output is not verified |
| `codex`, `gemini`, `antigravity`, `amp` | none | none | No guarantee | Not verified: the panel answers "provider not verified" and does not run them |
| `custom` | `[assistant.custom] command = [...]` with `stdin`, `parser` (`plain`, `claude_stream` or `ndjson_text`) and `text_pointer` | yours | None, it is your command | Yours |

Only `claude` is run without tools. Every other provider can read files and run commands as you, so the panel refuses to run it until `[assistant] acknowledge_tool_access = true` (Preferences, Features) and then shows a "Can use tools" badge. No provider other than `claude` has a verified read-only mode. The old `[claude]` table, the `ask_claude` shortcut name and `MONKEYSHELL_CLAUDE_BIN` keep working; `ask_ai` and `ask_assistant` are accepted too.
