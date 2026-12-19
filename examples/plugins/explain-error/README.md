# Explain error

Explains the last finished command in the focused pane (needs the shell integration so MonkeyShell knows where blocks start and end).

It looks for an agent CLI in this order and uses the first one installed: `claude`, `codex`, `llm`, `ollama`. If none is installed it sends nothing and says so. The explanation is only shown in the panel, never pasted or run.

Optional file `~/.config/monkeyshell/explain-error.conf`:

```
agent=ollama
model=llama3
```

Permission: `read_last_block`. What the block contains goes to the agent you picked, so secrets that appear in the output leave your machine when the agent is a hosted model; run the redact-secrets plugin first or use `ollama` for local-only. The agent is called without tools. The plugin runs with a clean environment (no API keys): `claude` and `ollama` work with your logged-in session, an agent that needs an environment variable for its key will not find it.

Verified on this machine: `claude` and `ollama` detection. Not verified: the exact flags for `codex` (`exec -`) and `llm`.

Textos: the messages follow `LANG` (English or Spanish); the action label is fixed because the plugin contract has no localised labels.
