#!/usr/bin/env python3
import re
import sys

PEM = re.compile(r"-----BEGIN ([A-Z0-9 ]*PRIVATE KEY)-----.*?(?:-----END \1-----|\Z)", re.S)

RULES = [
    ("aws-access-key", re.compile(r"\b(?:AKIA|ASIA|AGPA|AIDA|AROA|ANPA)[A-Z0-9]{16}\b"), None),
    (
        "aws-secret",
        re.compile(r"(?i)(aws_?secret_?access_?key\s*[=:]\s*[\"']?)([A-Za-z0-9/+=]{40})"),
        r"\1",
    ),
    ("github-token", re.compile(r"\b(?:gh[pousr]_[A-Za-z0-9]{36,255}|github_pat_[A-Za-z0-9_]{22,255})\b"), None),
    ("gitlab-token", re.compile(r"\bglpat-[A-Za-z0-9_-]{20,}\b"), None),
    ("slack-token", re.compile(r"\bxox[abprs]-[A-Za-z0-9-]{10,}\b"), None),
    ("anthropic-key", re.compile(r"\bsk-ant-[A-Za-z0-9_-]{20,}\b"), None),
    ("api-key", re.compile(r"\bsk-[A-Za-z0-9_-]{32,}\b"), None),
    ("jwt", re.compile(r"\beyJ[A-Za-z0-9_-]{8,}\.eyJ[A-Za-z0-9_-]{8,}\.[A-Za-z0-9_-]{8,}\b"), None),
    ("bearer", re.compile(r"(?i)(\b(?:authorization|proxy-authorization)\s*[:=]\s*(?:bearer|basic|token)\s+)[A-Za-z0-9._~+/=-]{8,}"), r"\1"),
    (
        "url-password",
        re.compile(r"(\b[a-zA-Z][a-zA-Z0-9+.-]*://[^\s/:@]+:)[^\s/@]+(@)"),
        r"\1",
    ),
    (
        "assignment",
        re.compile(
            r"(?i)(\b[A-Z0-9_.-]*(?:password|passwd|secret|token|api[_-]?key|private[_-]?key)[A-Z0-9_.-]*\s*[=:]\s*[\"']?)([^\s\"']{6,})"
        ),
        r"\1",
    ),
]


def mask(kind):
    return "[REDACTED:%s]" % kind


def redact(text):
    count = 0

    def pem_sub(match):
        nonlocal count
        count += 1
        return mask("private-key")

    text = PEM.sub(pem_sub, text)
    for kind, pattern, keep in RULES:
        def sub(match, kind=kind, keep=keep):
            nonlocal count
            count += 1
            if keep is None:
                return mask(kind)
            suffix = match.group(2) if kind == "url-password" else ""
            return match.expand(keep) + mask(kind) + suffix

        text = pattern.sub(sub, text)
    return text, count


def main():
    data = sys.stdin.buffer.read().decode("utf-8", errors="replace")
    text, _ = redact(data)
    sys.stdout.write(text)
    return 0


if __name__ == "__main__":
    sys.exit(main())
