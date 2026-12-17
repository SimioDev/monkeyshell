#!/usr/bin/env bash
set -u
cd "$(dirname "$0")/.."
RUNS=${RUNS:-5}
LOAD=${LOAD:-4}
THREADS=${TEST_THREADS:-4}
pids=()
for _ in $(seq "$LOAD"); do nice -n 19 yes >/dev/null & pids+=($!); done
trap 'kill "${pids[@]}" 2>/dev/null' EXIT
fail=0
for i in $(seq "$RUNS"); do
    echo "run $i loadavg: $(cut -d' ' -f1 /proc/loadavg)"
    log="${TMPDIR:-/tmp}/ms-stress-$$-$i.log"
    nice -n 19 cargo test -p monkeyshell -p monkeyshell_vt -p monkeyshell_config -p monkeyshell_pty -p monkeyshell_panel -p monkeyshell_plugin -- --test-threads="$THREADS" >"$log" 2>&1 || {
        fail=$((fail + 1))
        grep -E '^test .* FAILED|panicked' "$log"
    }
done
echo "failed runs: $fail/$RUNS"
[ "$fail" -eq 0 ]
