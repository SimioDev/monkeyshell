#!/usr/bin/env python3
"""Check that a locale catalog has exactly the keys, order and placeholders of en.txt.

Usage: tools/check_locale.py fr [de pt it ...]
"""
import re
import sys
from pathlib import Path

LOCALES = Path(__file__).resolve().parent.parent / "monkeyshell_ui" / "locales"
MARKER = re.compile(r"\{([A-Za-z0-9_]+)\}")


def parse(path):
    rows = []
    for number, line in enumerate(path.read_text(encoding="utf-8").splitlines(), 1):
        if number == 1:
            rows.append(("#", line, number))
            continue
        key, sep, value = line.partition(" = ")
        rows.append((key, value if sep else None, number))
    return rows


def check(code):
    problems = []
    source = parse(LOCALES / "en.txt")
    target = parse(LOCALES / f"{code}.txt")
    if len(source) != len(target):
        problems.append(f"line count {len(target)} != {len(source)}")
    for (skey, svalue, _), (tkey, tvalue, number) in zip(source, target):
        if skey != tkey:
            problems.append(f"line {number}: key {tkey!r} != {skey!r}")
            continue
        if skey == "#":
            if svalue != tvalue:
                problems.append("line 1: comment changed")
            continue
        if tvalue is None or not tvalue.strip():
            problems.append(f"line {number}: {tkey} has no value")
            continue
        lead = lambda text: len(text) - len(text.lstrip())
        trail = lambda text: len(text) - len(text.rstrip())
        if (lead(svalue), trail(svalue)) != (lead(tvalue), trail(tvalue)):
            problems.append(f"line {number}: {tkey} edge spaces differ from the English ({lead(svalue)},{trail(svalue)})")
        if sorted(MARKER.findall(svalue)) != sorted(MARKER.findall(tvalue)):
            problems.append(f"line {number}: {tkey} placeholders differ")
        if svalue.count("\\n") != tvalue.count("\\n"):
            problems.append(f"line {number}: {tkey} newline count differs")
        if "`" in svalue and svalue.count("`") != tvalue.count("`"):
            problems.append(f"line {number}: {tkey} backticks differ")
        if svalue == tvalue and len(svalue) > 40 and re.search(r"[a-z]{4}", svalue):
            problems.append(f"line {number}: {tkey} looks untranslated")
    return problems


def main():
    codes = sys.argv[1:] or ["es"]
    failed = False
    for code in codes:
        problems = check(code)
        print(f"{code}: {'ok' if not problems else str(len(problems)) + ' problem(s)'}")
        for problem in problems[:40]:
            print("  -", problem)
        failed = failed or bool(problems)
    sys.exit(1 if failed else 0)


if __name__ == "__main__":
    main()
