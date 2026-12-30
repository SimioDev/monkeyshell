#!/usr/bin/env python3
"""Check that shells survive closing the window when [session] keep_running is on.

Starts a primary MonkeyShell in a private runtime and state directory inside a
headless compositor, runs a command, closes the window, opens another one with
the same state and verifies that the old screen and the same shell (same pid)
came back. Nothing of the user's own session is touched.
"""
import glob
import os
import re
import sys
import tempfile
import time
from pathlib import Path

runtime = tempfile.mkdtemp(prefix="ms-rt-")
os.chmod(runtime, 0o700)
os.environ["XDG_RUNTIME_DIR"] = runtime
sys.path.insert(0, str(Path(__file__).resolve().parent))

from msui import MonkeyShell, runtime_dir

CONFIG = '[session]\nrestore = "on"\nkeep_running = true\n'


def shell_pid(ms, tag):
    ms.type_text(f'echo "{tag}=$$"\n')
    deadline = time.time() + 15
    while time.time() < deadline:
        found = re.findall(tag + r"=(\d+)", ms.read_pane(lines=100))
        if found:
            return found[-1]
        time.sleep(0.2)
    raise SystemExit(f"no pid printed for {tag}")


def main():
    state = tempfile.mkdtemp(prefix="ms-state-")
    env = {"XDG_STATE_HOME": state}
    hosts = runtime_dir() / "monkeyshell" / "hosts"
    first = MonkeyShell(headless=True, config_text=CONFIG, env=env, primary=True).start()
    try:
        first.sync()
        before = shell_pid(first, "FIRST")
        first.type_text("echo persisted-marker\n")
        assert first.wait_for_text("persisted-marker"), "the marker never appeared"
        first.sync()
        time.sleep(1.5)
        first.quit()
        time.sleep(2)
    finally:
        first.cleanup()
    alive = glob.glob(str(hosts / "*.sock"))
    assert len(alive) == 1, f"expected one background session after closing, found {alive}"
    second = MonkeyShell(headless=True, config_text=CONFIG, env=env, primary=True).start()
    try:
        second.sync()
        assert second.wait_for_text("persisted-marker", timeout=20), "the old screen did not come back"
        after = shell_pid(second, "SECOND")
        assert before == after, f"the shell changed: {before} -> {after}"
        second.type_text("exit\n")
        time.sleep(2.5)
    finally:
        second.cleanup()
    left = glob.glob(str(hosts / "*.sock"))
    assert not left, f"background sessions left after exit: {left}"
    print("ok: same shell", before, "after reopening the window")


if __name__ == "__main__":
    main()
