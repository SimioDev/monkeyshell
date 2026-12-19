# Security policy

## Reporting a vulnerability

Please do not open a public issue for a security problem. Use GitHub's private vulnerability reporting on this repository (Security tab, "Report a vulnerability"). Include the version, how to reproduce it and the impact you see.

You can expect an acknowledgement within a few days. Fixes are released as a new version and credited in the changelog unless you prefer otherwise.

## Scope

- The terminal, its control socket, the Claude panel and the plugin system are in scope.
- Plugins run with the permissions of the user who enabled them. The permission list in a plugin manifest is informed consent, not a sandbox, so a plugin doing what its manifest says is not a vulnerability. Escaping the plugin folder while importing an archive, or running anything before the user confirms, is.
- A plugin is trusted code today. MonkeyShell runs it with a clean environment, a time limit with a process-group kill and a 1 MiB output cap, but it does not isolate it: a plugin, being a process of the same user, can still open the control socket by its path and read or type into any pane, read your files and use the network. This is a known limit, documented in `docs/plugins.md`, and not a vulnerability to report on its own. A way to make a plugin do more than the consent screen showed without touching the socket or the user's files (for example, bypassing the clean environment, the limits or the confirmation) is in scope.
- The control socket is local to the user's runtime directory and rejects other users. Anything that lets another user or another origin reach it is in scope.

## Supported versions

Only the latest release receives fixes.

## Known advisories

The weekly `cargo audit` run ignores two advisories that have no fix available to us. The ignore list lives in `.cargo/audit.toml` and in `.github/workflows/audit.yml`. Every other advisory fails the run.

- RUSTSEC-2026-0253, `lru` 0.16.4: `LruCache::pop()` is not panic safe and can cause a use-after-free. The crate comes only from `glyphon` 0.12.0, the latest release, which pins `lru` 0.16. Its glyph atlas calls `peek_lru` and `pop_lru`, never `pop`, and MonkeyShell code does not use `lru` directly, so the affected function is not reached. Fixed in `lru` 0.18.2. We will drop the ignore when `glyphon` moves to a patched `lru`.
- RUSTSEC-2026-0192, `ttf-parser` 0.25.1: the crate is unmaintained. It is a maintenance notice, not a known vulnerability. It comes from `fontdb`, `cosmic-text`, `glyphon` and `owned_ttf_parser`, and the renderer also uses it to parse the fonts installed on the system. There is no fixed release. We will replace it when `cosmic-text` and `glyphon` move to a maintained parser such as `skrifa`.
