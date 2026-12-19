#!/usr/bin/env python3
"""Measure MonkeyShell input latency, output throughput and idle CPU (stdlib only).

Runs a private instance inside a headless compositor (``--new-instance``, own
``XDG_RUNTIME_DIR``), so the instance in use on the real desktop is never
touched. Needs ``MONKEYSHELL_UI_CONTROL=1`` (set by ``msui.py``).

Latency: for every key sent with ``ui_key`` the app records, on its own
monotonic clock, when the key was handled, when the first pty output after it
was fed to the terminal, and when the next frame finished ``queue.present``
(``ui_frame_stats``). Reported: key to echo in the grid, and key to presented
frame. This does not include the compositor's input path, scanout or the
display, and the headless compositor has no real vblank.

    python3 tools/latency.py --keys 300 --out result.json
"""
import argparse
import json
import os
import random
import statistics
import subprocess
import sys
import tempfile
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from msui import MonkeyShell, UiError  # noqa: E402


def percentile(values, q):
    if not values:
        return None
    ordered = sorted(values)
    index = min(len(ordered) - 1, max(0, int(round(q / 100.0 * (len(ordered) - 1)))))
    return ordered[index]


def summarize(values_ms):
    if not values_ms:
        return {"n": 0}
    return {
        "n": len(values_ms),
        "min": round(min(values_ms), 2),
        "median": round(statistics.median(values_ms), 2),
        "mean": round(statistics.fmean(values_ms), 2),
        "p95": round(percentile(values_ms, 95), 2),
        "p99": round(percentile(values_ms, 99), 2),
        "max": round(max(values_ms), 2),
    }


def measure_keys(ms, count, mode, seed, inject):
    rng = random.Random(seed)
    if mode == "cat":
        ms.type_text("clear; cat > /dev/null\n")
        time.sleep(0.5)
    else:
        ms.type_text("clear\n")
        time.sleep(0.8)
    ms.sync()
    echo, present, render, dropped = [], [], [], 0
    letters = "abcdefghijklmnopqrstuvwxyz"
    typed = 0
    for _ in range(count):
        ch = letters[rng.randrange(len(letters))]
        if inject == "pty":
            ms.send_input(ch)
        else:
            ms.key(ch, text=ch)
        deadline = time.monotonic() + 1.0
        stats = None
        while time.monotonic() < deadline:
            stats = ms.call("ui_frame_stats")
            if stats["present_ns"] is not None:
                break
            time.sleep(0.001)
        if stats is None or stats["present_ns"] is None:
            dropped += 1
        else:
            echo.append((stats["echo_ns"] - stats["key_ns"]) / 1e6)
            present.append((stats["present_ns"] - stats["key_ns"]) / 1e6)
            render.append(stats["render_us"] / 1e3)
        typed += 1
        if typed % 40 == 0:
            ms.key("Enter")
            time.sleep(0.15)
        time.sleep(0.02 + rng.random() * 0.04)
    if mode == "cat":
        ms.key("Enter")
        time.sleep(0.1)
        ms.key("d", modifiers=["ctrl"])
        time.sleep(0.3)
    return {
        "echo_ms": summarize(echo),
        "present_ms": summarize(present),
        "render_ms": summarize(render),
        "no_frame": dropped,
    }


def wait_marker(ms, marker, timeout):
    deadline = time.monotonic() + timeout
    while time.monotonic() < deadline:
        if marker in ms.read_pane(None, 6):
            return True
        time.sleep(0.02)
    return False


CODE_TOKENS = ["->", "=>", "!=", "==", ">=", "<=", "===", "!==", "::", "&&", "||", "<<", ">>", "//", "/*", "*/", "www", "foo", "bar_baz", "(x)", "{", "}", "[i]", "= 0;", "+=", "|>", "<-", "..", "?:", "i32", "self.x"]


def code_line(rng):
    return " ".join(rng.choice(CODE_TOKENS) for _ in range(rng.randint(8, 16)))[:79].ljust(79)


def measure_throughput(ms, workdir, megabytes, yes_lines, payload="text"):
    result = {}
    big = Path(workdir) / "big.txt"
    rng = random.Random(1)
    target = megabytes * 1024 * 1024
    with open(big, "wb") as handle:
        written = 0
        while written < target:
            if payload == "code":
                block = "".join(code_line(rng) + "\n" for _ in range(4096)).encode()
            else:
                line = ("".join(rng.choice("abcdefghijklmnopqrstuvwxyz0123456789 .,;:-_/") for _ in range(79)) + "\n").encode()
                block = line * 4096
            handle.write(block)
            written += len(block)
    size = big.stat().st_size
    ms.type_text("clear\n")
    time.sleep(0.5)
    ms.sync()
    started = time.monotonic()
    ms.type_text(f"cat {big}; echo MK$((20+2))\n")
    ok = wait_marker(ms, "MK22", 180)
    elapsed = time.monotonic() - started
    result["cat"] = {"bytes": size, "seconds": round(elapsed, 2), "mb_per_s": round(size / 1e6 / elapsed, 1), "completed": ok}
    big.unlink(missing_ok=True)
    ms.type_text("clear\n")
    time.sleep(0.5)
    started = time.monotonic()
    ms.type_text(f"yes | head -n {yes_lines}; echo MK$((20+3))\n")
    ok = wait_marker(ms, "MK23", 180)
    elapsed = time.monotonic() - started
    yes_bytes = yes_lines * 2
    result["yes_head"] = {"bytes": yes_bytes, "seconds": round(elapsed, 2), "mb_per_s": round(yes_bytes / 1e6 / elapsed, 1), "completed": ok}
    return result


def cpu_ticks(pid):
    stat = Path(f"/proc/{pid}/stat").read_text()
    fields = stat[stat.rfind(")") + 2:].split()
    return int(fields[11]) + int(fields[12])


def ctx_switches(pid):
    voluntary = involuntary = 0
    for task in Path(f"/proc/{pid}/task").iterdir():
        try:
            for row in (task / "status").read_text().splitlines():
                if row.startswith("voluntary_ctxt_switches"):
                    voluntary += int(row.split()[1])
                elif row.startswith("nonvoluntary_ctxt_switches"):
                    involuntary += int(row.split()[1])
        except OSError:
            pass
    return voluntary, involuntary


def measure_idle(ms, seconds):
    ms.type_text("clear\n")
    time.sleep(1.0)
    ms.sync()
    time.sleep(1.0)
    pid = ms.proc.pid
    hz = os.sysconf("SC_CLK_TCK")
    t0, c0, s0 = time.monotonic(), cpu_ticks(pid), ctx_switches(pid)
    time.sleep(seconds)
    t1, c1, s1 = time.monotonic(), cpu_ticks(pid), ctx_switches(pid)
    wall = t1 - t0
    frames0 = None
    return {
        "seconds": round(wall, 1),
        "cpu_percent_of_one_core": round((c1 - c0) / hz / wall * 100, 2),
        "voluntary_switches_per_s": round((s1[0] - s0[0]) / wall, 1),
        "involuntary_switches_per_s": round((s1[1] - s0[1]) / wall, 1),
        "frames_during_idle": frames0,
    }


def idle_with_frames(ms, seconds):
    before = ms.call("ui_frame_stats")["frames"]
    idle = measure_idle(ms, seconds)
    after = ms.call("ui_frame_stats")["frames"]
    idle["frames_during_idle"] = after - before
    return idle


def machine_info():
    def run(cmd):
        try:
            return subprocess.run(cmd, capture_output=True, text=True, timeout=10).stdout.strip()
        except (OSError, subprocess.SubprocessError):
            return ""

    cpu = next((row.split(":", 1)[1].strip() for row in run(["lscpu"]).splitlines() if row.startswith("Model name")), "")
    gpu = "; ".join(row.split(": ", 1)[-1] for row in run(["lspci"]).splitlines() if "VGA" in row or "3D" in row)
    return {
        "cpu": cpu,
        "cores": os.cpu_count(),
        "gpu": gpu,
        "kernel": run(["uname", "-r"]),
        "load_avg_start": os.getloadavg(),
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--binary")
    parser.add_argument("--keys", type=int, default=300)
    parser.add_argument("--mode", choices=["cat", "shell"], default="cat")
    parser.add_argument("--inject", choices=["key", "pty"], default="key", help="key: ui_key (requests a redraw, like a real key press); pty: write to the pty only")
    parser.add_argument("--megabytes", type=int, default=50)
    parser.add_argument("--payload", choices=["text", "code"], default="text")
    parser.add_argument("--yes-lines", type=int, default=5000000)
    parser.add_argument("--idle-seconds", type=float, default=15)
    parser.add_argument("--size", default="1000x700")
    parser.add_argument("--skip", default="", help="comma list of: latency,throughput,idle")
    parser.add_argument("--config", default="")
    parser.add_argument("--label", default="")
    parser.add_argument("--out")
    args = parser.parse_args()
    skip = set(filter(None, args.skip.split(",")))
    width, height = (int(v) for v in args.size.split("x"))
    runtime = tempfile.mkdtemp(prefix="mslat-xdg-")
    os.chmod(runtime, 0o700)
    os.environ["XDG_RUNTIME_DIR"] = runtime
    report = {"label": args.label, "machine": machine_info(), "mode": args.mode, "inject": args.inject, "payload": args.payload, "binary": args.binary or "target/debug/monkeyshell"}
    try:
        with MonkeyShell(binary=args.binary, headless=True, size=(width, height), config_text=args.config) as ms:
            if "latency" not in skip:
                report["latency"] = measure_keys(ms, args.keys, args.mode, 7, args.inject)
            if "throughput" not in skip:
                report["throughput"] = measure_throughput(ms, ms.workdir, args.megabytes, args.yes_lines, args.payload)
            if "idle" not in skip:
                report["idle"] = idle_with_frames(ms, args.idle_seconds)
            report["load_avg_end"] = os.getloadavg()
            report["rss_kib"] = ms.state()["process"]["rss_kib"]
    except UiError as err:
        report["error"] = str(err)
    finally:
        import shutil

        shutil.rmtree(runtime, ignore_errors=True)
    text = json.dumps(report, indent=2)
    print(text)
    if args.out:
        Path(args.out).write_text(text + "\n")
    return 1 if "error" in report else 0


if __name__ == "__main__":
    sys.exit(main())
