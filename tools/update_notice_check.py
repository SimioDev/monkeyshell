#!/usr/bin/env python3
"""Check that a newer release already known in the update cache is announced in the window.

Seeds a private state directory with a fresh update-check.json that names a far
future version, so no network request is made, starts a primary MonkeyShell in a
headless compositor and waits for the toast with its two actions. Nothing of the
user's own session is touched.
"""
import json
import os
import sys
import tempfile
import time
from pathlib import Path

runtime = tempfile.mkdtemp(prefix="ms-rt-")
os.chmod(runtime, 0o700)
os.environ["XDG_RUNTIME_DIR"] = runtime
sys.path.insert(0, str(Path(__file__).resolve().parent))

from msui import MonkeyShell

CONFIG = '[session]\nrestore = "off"\n'


def toasts(ms):
    return ms.state().get("toasts", [])


def main():
    state_home = Path(tempfile.mkdtemp(prefix="ms-state-"))
    cache = state_home / "monkeyshell"
    cache.mkdir()
    (cache / "update-check.json").write_text(json.dumps({"checked_at": int(time.time()), "latest_tag": "v99.0.0"}))
    ms = MonkeyShell(headless=True, config_text=CONFIG, env={"XDG_STATE_HOME": str(state_home)}, primary=True).start()
    try:
        ms.sync()
        deadline = time.time() + 60
        found = None
        while time.time() < deadline and not found:
            found = next((t for t in toasts(ms) if "99.0.0" in t["title"]), None)
            time.sleep(1)
        assert found, f"no update toast appeared: {toasts(ms)}"
        tags = [a["tag"] for a in found["actions"]]
        assert tags == ["update:install", "update:skip"], tags
        print("ok: update toast shown with", tags)
    finally:
        ms.cleanup()


if __name__ == "__main__":
    main()
