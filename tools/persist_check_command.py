#!/usr/bin/env python3
"""Check that a pane started with -e survives closing the window when [session] keep_running is on.

Runs a small script as the pane's command, closes the window, opens another one
with the same state and verifies that the script is still running (it prints a
marker only after the second window types into it). Nothing of the user's own
session is touched.
"""
import glob
import os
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
SCRIPT = 'echo command-started; read line; echo "got-$line"; sleep 1'


def main():
    state = tempfile.mkdtemp(prefix="ms-state-")
    env = {"XDG_STATE_HOME": state}
    hosts = runtime_dir() / "monkeyshell" / "hosts"
    first = MonkeyShell(headless=True, config_text=CONFIG, env=env, primary=True, args=["-e", "sh", "-c", SCRIPT]).start()
    try:
        first.sync()
        assert first.wait_for_text("command-started"), "the command never started"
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
        assert second.wait_for_text("command-started", timeout=20), "the command's screen did not come back"
        second.type_text("alive\n")
        assert second.wait_for_text("got-alive", timeout=20), "the command was not running any more"
        time.sleep(3)
    finally:
        second.cleanup()
    left = glob.glob(str(hosts / "*.sock"))
    assert not left, f"background sessions left after the command ended: {left}"
    print("ok: the command kept running after reopening the window")


if __name__ == "__main__":
    main()
