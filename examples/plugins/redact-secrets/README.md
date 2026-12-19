# Redact secrets

Two actions: copy the selection, or the last finished command and its output, to the clipboard with secrets replaced by `[REDACTED:<kind>]`. Nothing leaves the machine and nothing is pasted.

Masked: AWS access keys and `aws_secret_access_key` values, GitHub (`ghp_`, `gho_`, `ghu_`, `ghs_`, `ghr_`, `github_pat_`), GitLab (`glpat-`), Slack (`xox*-`), Anthropic (`sk-ant-`) and other `sk-` keys, JWTs, PEM private key blocks, `Authorization`/`Proxy-Authorization` values, passwords in URLs (`scheme://user:pass@host`) and `NAME=value` or `NAME: value` assignments whose name contains password, secret, token, api key or private key.

It is a safety net, not a guarantee: a secret in a format it does not know passes through. Read what you paste.

Permissions: `read_selection`, `read_last_block`, `write_clipboard`. Needs `python3`.
