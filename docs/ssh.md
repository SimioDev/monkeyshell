# SSH

MonkeyShell organizes, launches and observes SSH sessions. The real `ssh` of your system runs inside the pane: MonkeyShell does not implement the protocol, does not store passwords, does not read private keys and does not replace your `~/.ssh/config`.

## Where the hosts come from

- `~/.ssh/config` (read only). `Host`, `HostName`, `User`, `Port`, `ProxyJump`, `ProxyCommand` (shown as text only) and `IdentityFile` are read. `Include` is followed, with globs (`*`, `?`) and paths relative to `~/.ssh`, up to 8 levels and 128 files; loops, unreadable files and broken lines are skipped. `Host` patterns with `*`, `?` or `!` are not launchable and are ignored, and so are aliases with characters that could not be passed safely. As in `ssh`, the first value found for an option wins. `Match` blocks are ignored. The home directory is the one of the system (`HOME`, or `USERPROFILE`).
- Your own hosts, in the config file or in Preferences, SSH:

```toml
[[ssh.hosts]]
name = "prod-web"
host = "web.example.com"
user = "deploy"
port = 2222
jump = "bastion.example.com"
identity_file = "~/.ssh/id_work"
extra_args = ["-o", "ServerAliveInterval=30"]
notes = "customer A"
```

`name` and `host` are required (the name defaults to the host). Names are unique without regard to case, and a saved host replaces a `~/.ssh/config` entry with the same name. Entries that fail validation are dropped on load; the rest of the file is still used. The list is capped at 256 hosts. Only the path of `identity_file` is stored.

## Launching

- Command palette: one entry `SSH: <name>  ·  <destination>` per host, searched by name, host and user. Typing `user@host:port` adds a quick connect entry (only when it has an `@` or a `:port`).
- Command line: `monkeyshell ssh HOST` opens a tab in the running instance, or a window if there is none. `HOST` is a name from `~/.ssh/config`, a saved host or `user@host[:port]`. `monkeyshell ssh --list` prints `name`, destination and origin, tab separated. It does not interfere with `-e`, `agent-status`, `plugin`, `config` or `update`.
- The tab is named after the host. The command is started without a shell with an explicit argument list: `ssh -- ALIAS` for a `~/.ssh/config` alias, and `ssh [-p PORT] [-J JUMP] [-i IDENTITY] [EXTRA...] -- [USER@]HOST` for a saved host. If `ssh` exits with an error the tab stays open to show the message; a clean exit closes it.
- Opening in a split instead of a tab is not available yet.

## Security decisions

- No shell is involved at any point, so spaces, `;`, `$()`, backticks and newlines in a host are never interpreted. They are also rejected: a host is only letters, digits, `.`, `-`, `_` (or an IPv6 address), cannot start with `-` or `.`, and a user cannot start with `-`. Control characters are rejected everywhere. `--` always precedes the destination.
- `extra_args` must be ssh options. A word that does not start with `-` is only accepted as the value of an option that takes one (`-o X`, `-p 22`), so it can never become the destination or a remote command.
- Options that can run local commands are refused when you add or edit a host in Preferences: `-o ProxyCommand`, `LocalCommand`, `PermitLocalCommand`, `KnownHostsCommand`, `RemoteCommand`, `Include`, and `-F`. If you write them yourself in the config file they are kept, because the file is yours; editing such a host in Preferences keeps them only while they are unchanged.
- A `~/.ssh/config` alias is passed to `ssh` as is (after `--`), so everything in that file, including its `ProxyCommand`, behaves exactly as when you run `ssh` yourself.

## Duplicate and reconnect

- Pane menu, "Duplicate SSH Session": appears when the foreground job of the pane is `ssh`. The command line is read from the process (`/proc/<pgid>/cmdline` on Linux), checked (it must be `ssh`, free of control characters, under 64 arguments and not truncated) and started again in a new tab.
- Pane menu, "Reconnect SSH": appears when an ssh tab ended with an error, or when the last command of a shell pane that had run `ssh` failed (this needs the shell integration). In a held ssh tab it opens a new tab with the same line. In a shell pane it only types the line at the prompt, quoted, without pressing Enter, so nothing runs until you do.

## Remote sessions in the Agents view

See `docs/agents.md`, "Remote agents". The view shows the pane as a remote session with its host or container. Because `/proc` is local, the state of an agent on the other side only comes from OSC 7501 and titles; that document has the exact `printf` and hook fragments.

## Out of scope

SFTP and a remote file explorer, a password manager and tunnels (`-L`, `-R`, `-D` as a feature) are not part of MonkeyShell. You can still pass `-L` and friends in `extra_args` or in `~/.ssh/config`, but they are not managed.

## Platform notes

The code that is specific to Linux is small and isolated: `foreground_cmdline` in `monkeyshell/src/remote_session.rs` (reads `/proc` with an injectable root) and the foreground process lookup it relies on. The rest (config parsing, argument building, palette, CLI, Preferences) uses `Path`/`PathBuf` and looks for `ssh` in `PATH`.
