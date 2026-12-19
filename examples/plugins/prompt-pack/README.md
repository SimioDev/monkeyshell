# Prompt pack

Eight ready prompts for coding agents: review changes, write tests, find the root cause, explain a diff, security review, pull request description, refactor plan and commit message. Pick one from the command palette or the context menu; it is typed into the focused pane as a bracketed paste and Enter is not pressed, so you can edit it first.

Permission: `paste_to_pane`. No network, no files read besides its own prompts.

The prompts follow your system language (`LC_ALL`, `LC_MESSAGES` or `LANG` starting with `es` gives Spanish, anything else English). Action labels are English only because the plugin contract has no localised labels.

Add your own: drop `prompts/en/<id>.txt` and `prompts/es/<id>.txt` and a matching `[[actions]]` block with `command = ["./run.sh", "<id>"]` in `plugin.toml` (at most 20 actions per plugin). Editing the plugin makes it need confirmation again.
