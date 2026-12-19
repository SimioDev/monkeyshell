#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
WORK="$(mktemp -d "${TMPDIR:-/tmp}/ms-desktop-test.XXXXXX")"
trap 'rm -rf "$WORK"' EXIT

fail() {
    echo "FAIL: $*" >&2
    exit 1
}

bash -n "$ROOT/install.sh" || fail "install.sh has a syntax error"

source "$ROOT/install.sh"

render_desktop /home/test/.local/bin/monkeyshell > "$WORK/plain.desktop"
grep -qx 'Exec=/home/test/.local/bin/monkeyshell' "$WORK/plain.desktop" || fail "plain Exec"
grep -qx 'Exec=/home/test/.local/bin/monkeyshell --new-instance' "$WORK/plain.desktop" || fail "NewWindow Exec"
grep -qx 'Exec=/home/test/.local/bin/monkeyshell --new-tab' "$WORK/plain.desktop" || fail "NewTab Exec"
grep -qx 'Actions=NewWindow;NewTab;' "$WORK/plain.desktop" || fail "Actions"
grep -qx 'Categories=System;TerminalEmulator;' "$WORK/plain.desktop" || fail "Categories"
grep -qx 'StartupWMClass=monkeyshell' "$WORK/plain.desktop" || fail "StartupWMClass"
if grep -q '%[uUfF]' "$WORK/plain.desktop"; then fail "a terminal does not take files or URLs"; fi

render_desktop "/home/test user/bin/monkeyshell" > "$WORK/spaced.desktop"
grep -qx 'Exec="/home/test user/bin/monkeyshell"' "$WORK/spaced.desktop" || fail "quoted Exec"
grep -qx 'Exec="/home/test user/bin/monkeyshell" --new-instance' "$WORK/spaced.desktop" || fail "quoted NewWindow Exec"

for file in "$ROOT/assets/monkeyshell.desktop" "$WORK/plain.desktop" "$WORK/spaced.desktop"; do
    if command -v desktop-file-validate >/dev/null 2>&1; then
        desktop-file-validate "$file" || fail "desktop-file-validate rejected $file"
    fi
done

mkdir -p "$WORK/release"
cp "$ROOT/install.sh" "$ROOT/assets/monkeyshell.desktop" "$WORK/release/"
(source "$WORK/release/install.sh"; [[ "$DESKTOP_TEMPLATE" == "$WORK/release/monkeyshell.desktop" ]]) || fail "release layout template"

if main --bogus >/dev/null 2>&1; then fail "an unknown option must fail"; fi
main --help | grep -q -- '--set-default' || fail "help mentions --set-default"

mkdir -p "$WORK/stub"
cat > "$WORK/stub/gsettings" <<'STUB'
#!/bin/sh
echo "$@" >> "$GSETTINGS_LOG"
STUB
chmod +x "$WORK/stub/gsettings"
GSETTINGS_LOG="$WORK/gsettings.log"
export GSETTINGS_LOG
PATH="$WORK/stub:$PATH" set_default_terminal /home/test/.local/bin/monkeyshell >/dev/null
grep -qx 'set org.gnome.desktop.default-applications.terminal exec /home/test/.local/bin/monkeyshell' "$GSETTINGS_LOG" || fail "gsettings exec"
grep -qx 'set org.gnome.desktop.default-applications.terminal exec-arg -e' "$GSETTINGS_LOG" || fail "gsettings exec-arg"
[[ "$(wc -l < "$GSETTINGS_LOG")" == 2 ]] || fail "only two gsettings calls"

if grep -n 'sudo' "$ROOT/install.sh" | grep -v 'echo' | grep -v '^[0-9]*:[[:space:]]*#' | grep -v 'usa sudo\|requiere sudo\|Con sudo\|con sudo\|Sin sudo' >/dev/null; then
    fail "install.sh must never run sudo"
fi

echo "ok"
