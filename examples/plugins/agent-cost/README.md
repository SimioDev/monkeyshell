# Agent cost

Tokens used by Claude Code today, in the last 7 days or in the last 30 days, per model and per project, read from the local logs in `~/.claude/projects/*/*.jsonl`.

Verified against real logs on disk: each request is written several times (one line per content block) with the same `message.id`, so the plugin keeps one entry per request, the last one, which has the final output token count. Fields used: `timestamp`, `cwd`, `message.model`, `message.usage.input_tokens`, `cache_creation_input_tokens`, `cache_read_input_tokens`, `output_tokens`. Synthetic entries are skipped.

Cost is NOT in those logs. To get an estimate, create `~/.config/monkeyshell/agent-cost-prices.json` with your own prices in dollars per million tokens:

```json
{
  "claude-sonnet-5-5": {"input": 3, "cache_write": 3.75, "cache_read": 0.3, "output": 15}
}
```

Models without prices are listed and left out of the total. The prices are yours: the plugin does not ship any.

Not verified, not read: Codex, Gemini and other agents.

The contract has no file permission today, so the plugin declares none, but it does read `~/.claude/projects`. It does not write anything or use the network. Needs `python3`. Messages follow `LANG` (English or Spanish).
