# Environment completion

MonkeyShell can suggest things from your working directory while you type a command: git branches, package scripts, make targets, cargo targets, ssh hosts, kubectl contexts, folders and files. It works next to the completion of your shell and never replaces it: no key is taken from the shell unless the list is open, and nothing is ever run for you.

## Turning it on

```toml
[completion]
mode = "on-demand"   # "off", "on-demand" (default) or "auto"
max_results = 12     # 8 to 50

[completion.sources]
git = true
npm = true
make = true
cargo = true
ssh = true
kube = true
paths = true
```

The same settings are in Preferences, Terminal, Completion.

- `on-demand`: press `Ctrl+Shift+I` (action `complete_env`, rebindable, also in the command palette) with the cursor at the end of what you typed.
- `auto`: the list opens by itself after you have typed two characters of the current word and stopped for 250 ms, and only when something matches. Otherwise it behaves like `on-demand`.
- `off`: nothing happens, the shortcut only shows a notice.

Why `Ctrl+Shift+I`: key bindings in MonkeyShell are Ctrl and Shift plus a key, so an Alt based shortcut is not possible without changing the binding format, and Alt or AltGr combinations are used by Spanish and other layouts for characters. `Ctrl+Shift+<letter>` is not seen by shells, `I` was free, and it does not clash with the editors or shells that were checked.

## Using the list

The list opens next to the cursor. While it is open only these keys are taken: `Up`, `Down`, `Enter` or `Tab` to accept, and `Esc` to close. Every other key goes to the shell as usual and the list is filtered again after the shell echoes it. While the list is closed every key goes to the shell exactly as before.

Accepting writes to the shell only the text that is missing after what you already typed, quoted so that the shell reads it as one word (single quotes when the text has spaces, `;`, `$`, quotes and the like). A name that does not start with what you typed (a fuzzy match, or a different case) replaces the typed word: the typed characters are erased with Backspace and the whole name is written. A name with a line break or any other control character is never offered. Accepting never sends Enter, so the command is yours to run.

## What it recognises

| After | Offers | Where it reads |
| --- | --- | --- |
| `git checkout`, `switch`, `merge`, `rebase`, `branch`, `diff`, `log`, `cherry-pick`, `reset`, `show`, `revert` | branches, remote branches, tags (not for `switch` and `branch`) | `git for-each-ref` in the pane directory |
| `git push`, `pull`, `fetch` | remotes, then branches | `git for-each-ref`, `git remote` |
| `npm run`, `npm run-script`, `pnpm run`, `pnpm`, `yarn`, `yarn run`, `bun run` | scripts | `package.json` in the directory or an ancestor |
| `make`, `just` | targets or recipes | `Makefile`, `GNUmakefile`, `makefile`; `justfile` in the directory or an ancestor |
| `cargo` | subcommands | a built-in list |
| `cargo ... --bin`, `--example`, `--package`, `-p`, `--test`, `--bench` (also `--bin=name`) | target names | `Cargo.toml` and the workspace members |
| `ssh`, `sftp` | hosts | `~/.ssh/config` (simple `Host` names, `Include`), `~/.ssh/known_hosts` (names that are not hashed) |
| `scp`, `rsync` | hosts (written with `:`) and files | the same, plus the directory |
| `kubectl --context`, `kubectl config use-context`, `kubectx` | contexts | the files in `KUBECONFIG` or `~/.kube/config`, read as text |
| `cd`, `pushd` | folders | the directory, with `~` and `$VAR` |
| any other command, and redirections | folders and files | the directory, with `~` and `$VAR` |

It also sees through `sudo`, `env`, `time`, leading `VAR=value`, and the part after `&&`, `||`, `;` and `|`.

## Limits

- It needs OSC 133 prompt marks. The text being edited is read from the screen between the prompt mark and the cursor, so a shell that does not send the marks gets no completion in that pane, and MonkeyShell says so once instead of guessing. MonkeyShell ships `shell-integration/zsh-integration.zsh`, which sends them for zsh; bash, fish and prompt tools such as starship can send them too, but whether they do depends on your setup, so check each shell by pressing the shortcut: a notice appears when the shell sends no marks.
- It does not read your shell history, your aliases or your shell functions. A command that is an alias is not recognised as the command it expands to.
- It acts only at the prompt: not while a command runs in the foreground, not in a full screen program and not while a coding agent has the pane.
- The text left of the cursor is the line, so what is to the right of the cursor is ignored. Commands inside `$( )` or backticks are not completed.
- Git, npm, make, cargo and the other sources are read by a background thread. A subprocess has 300 ms, its output is capped, and results are cached for a few seconds, so a branch created a moment ago can take a few seconds to show. `git` runs with the file system monitor disabled and without optional locks. Makefiles, justfiles, `package.json`, manifests and the kubeconfig are parsed as text; no `make -n`, no `npm`, no `kubectl` and nothing from the repository is run.
- Each source lists at most about a thousand names and `max_results` are shown. Directories with more than 5000 entries are read only in part.
- Matching is fuzzy and case insensitive, with names that start with what you typed first.
- Not verified on every shell and every terminal setup; see the changelog for what was tried.
