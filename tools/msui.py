#!/usr/bin/env python3
"""Drive a real MonkeyShell window through its control socket (stdlib only).

``MonkeyShell`` launches an instance with ``MONKEYSHELL_UI_CONTROL=1`` inside
a headless compositor (see ``headless.py``), connects to its control socket
and exposes the UI operations as plain methods::

    from msui import MonkeyShell
    with MonkeyShell(headless=True) as ms:
        ms.action("split_vertical")
        ms.sync()
        print(ms.state()["tabs"][0]["panes"])
        ms.screenshot("/tmp/shot.png")

The instance never uses the user's real display unless ``display=`` names one
explicitly. Only the process this module started is ever killed, by its own
PID.
"""
import base64
import json
import os
import shutil
import socket
import subprocess
import tempfile
import time
from pathlib import Path

REPO = Path(__file__).resolve().parent.parent
DEFAULT_BINARY = REPO / "target" / "debug" / "monkeyshell"
INSTALLED_BINARY = Path.home() / ".local" / "bin" / "monkeyshell"


class UiError(RuntimeError):
    """The server answered ``ok: false`` or the connection failed."""


def runtime_dir():
    return Path(os.environ.get("XDG_RUNTIME_DIR") or f"/run/user/{os.getuid()}")


def proc_children(pid):
    """Return [(pid, state, comm)] of direct children of ``pid`` from /proc."""
    children = []
    for entry in Path("/proc").iterdir():
        if not entry.name.isdigit():
            continue
        try:
            stat = (entry / "stat").read_text()
        except OSError:
            continue
        rparen = stat.rfind(")")
        comm = stat[stat.find("(") + 1:rparen]
        fields = stat[rparen + 2:].split()
        if int(fields[1]) == pid:
            children.append((int(entry.name), fields[0], comm))
    return children


class MonkeyShell:
    def __init__(self, binary=None, config_text="", env=None, display=None, headless=False,
                 size=None, workdir=None, headless_size="1280x800", use_installed=False,
                 software_gpu=False, startup_timeout=45.0, args=(), primary=False):
        if binary is None:
            binary = INSTALLED_BINARY if use_installed else DEFAULT_BINARY
        self.binary = Path(binary)
        self.config_text = config_text
        self.extra_env = env or {}
        self.display = display
        self.headless = headless
        self.headless_size = headless_size
        self.initial_size = size
        self.software_gpu = software_gpu
        self.startup_timeout = startup_timeout
        self.args = list(args)
        self.primary = primary
        self.workdir = Path(workdir) if workdir else Path(tempfile.mkdtemp(prefix="msui-"))
        self._owns_workdir = workdir is None
        self.compositor = None
        self.proc = None
        self.sock = None
        self._file = None
        self._next_id = 1
        self.log = []
        self.stderr_path = self.workdir / "stderr.log"

    def start(self):
        if not self.binary.exists():
            raise UiError(f"binary not found: {self.binary} (run `cargo build` first)")
        if self.display is None and not self.headless:
            raise UiError("refusing to open a window on the real desktop: pass headless=True or an explicit display=")
        env = os.environ.copy()
        if self.headless and self.display is None:
            from headless import Compositor
            self.compositor = Compositor(size=self.headless_size, log_path=self.workdir / "compositor.log").start()
            env = self.compositor.env()
        else:
            env.pop("DISPLAY", None)
            env["WAYLAND_DISPLAY"] = self.display
        config_path = self.workdir / "monkeyshell.toml"
        config_path.write_text(self.config_text)
        env["MONKEYSHELL_CONFIG"] = str(config_path)
        env["MONKEYSHELL_UI_CONTROL"] = "1"
        env["HISTFILE"] = "/dev/null"
        env["RUST_BACKTRACE"] = "1"
        if self.software_gpu:
            env["VK_ICD_FILENAMES"] = "/usr/share/vulkan/icd.d/lvp_icd.json"
        env.update(self.extra_env)
        stderr = open(self.stderr_path, "wb")
        self.proc = subprocess.Popen(
            [str(self.binary), *([] if self.primary else ["--new-instance"]), *self.args], env=env, stdout=subprocess.DEVNULL, stderr=stderr,
            stdin=subprocess.DEVNULL, cwd=str(self.workdir), start_new_session=True,
        )
        self._connect()
        if self.initial_size:
            self.resize(*self.initial_size)
        return self

    def _connect(self):
        path = runtime_dir() / "monkeyshell" / f"control-{self.proc.pid}.sock"
        deadline = time.time() + self.startup_timeout
        last = None
        while time.time() < deadline:
            if self.proc.poll() is not None:
                raise UiError(f"monkeyshell exited during startup (code {self.proc.returncode}):\n{self.stderr_text()}")
            if path.exists():
                try:
                    self._open(path)
                    state = self.state()
                    if state["window"]["width"] > 0 and state["window"]["has_renderer"]:
                        return
                except (UiError, OSError, ValueError) as err:
                    last = err
                    self._close_socket()
            time.sleep(0.1)
        raise UiError(f"timed out waiting for the control socket / window ({last})")

    def _open(self, path):
        self.sock = socket.socket(socket.AF_UNIX)
        self.sock.settimeout(30)
        self.sock.connect(str(path))
        self._file = self.sock.makefile("rw", encoding="utf-8", newline="\n")

    def _close_socket(self):
        for obj in (self._file, self.sock):
            try:
                if obj:
                    obj.close()
            except OSError:
                pass
        self._file = self.sock = None

    def call(self, op, timeout=30, **fields):
        """Send one request and return its ``result`` (raises UiError on ok:false)."""
        if self._file is None:
            raise UiError("not connected")
        request = {"op": op, "id": self._next_id, **{k: v for k, v in fields.items() if v is not None}}
        self._next_id += 1
        self.sock.settimeout(timeout)
        try:
            self._file.write(json.dumps(request) + "\n")
            self._file.flush()
            line = self._file.readline()
        except (OSError, TimeoutError) as err:
            raise UiError(f"{op}: connection failed: {err}") from err
        if not line:
            raise UiError(f"{op}: connection closed (process alive={self.alive()})")
        response = json.loads(line)
        if op not in ("ui_state", "ui_sync", "read_pane"):
            self.log.append(request)
        if not response.get("ok"):
            raise UiError(f"{op}: {response.get('error')}")
        return response.get("result")

    def state(self):
        return self.call("ui_state")

    def action(self, name):
        return self.call("ui_action", name=name)

    def key(self, key, modifiers=(), text=None, state=None):
        return self.call("ui_key", key=key, modifiers=list(modifiers), text=text, state=state)

    def mouse(self, kind, x=None, y=None, button=None, dx=None, dy=None, modifiers=(), steps=None):
        return self.call("ui_mouse", kind=kind, x=x, y=y, button=button, dx=dx, dy=dy,
                         modifiers=list(modifiers), steps=steps)

    def move(self, x, y):
        return self.mouse("move", x, y)

    def click(self, x, y, button="left", modifiers=()):
        return self.mouse("click", x, y, button=button, modifiers=modifiers)

    def double_click(self, x, y, button="left"):
        return self.mouse("double_click", x, y, button=button)

    def drag(self, x, y, dx, dy, steps=10, button="left", modifiers=()):
        return self.mouse("drag", x, y, button=button, dx=dx, dy=dy, steps=steps, modifiers=modifiers)

    def wheel(self, x, y, dy, dx=0.0):
        return self.mouse("wheel", x, y, dx=dx, dy=dy)

    def resize(self, width, height, wait=True, timeout=10.0):
        self.call("ui_resize", width=width, height=height)
        if not wait:
            return None
        deadline = time.time() + timeout
        resent = time.time()
        while time.time() < deadline:
            self.sync()
            window = self.state()["window"]
            if (window["width"], window["height"]) == (width, height):
                return window
            if time.time() - resent > 1.0:
                self.call("ui_resize", width=width, height=height)
                resent = time.time()
            time.sleep(0.05)
        raise UiError(f"window did not reach {width}x{height}")

    def screenshot(self, path):
        return self.call("ui_screenshot", path=os.path.abspath(str(path)), timeout=30)

    def sync(self):
        return self.call("ui_sync", timeout=30)

    def quit(self):
        try:
            self.call("ui_quit", timeout=5)
        except UiError:
            pass

    def focused_pane_id(self, state=None):
        state = state or self.state()
        return state["tabs"][state["active_tab"]]["focused_pane_id"]

    def send_input(self, data, pane_id=None):
        """Write raw bytes to a pane's pty (default: the focused pane)."""
        if isinstance(data, str):
            data = data.encode()
        pane_id = self.focused_pane_id() if pane_id is None else pane_id
        return self.call("send_input", pane_id=pane_id, bytes=base64.b64encode(data).decode())

    def type_text(self, text, pane_id=None):
        return self.send_input(text, pane_id)

    def read_pane(self, pane_id=None, lines=None):
        pane_id = self.focused_pane_id() if pane_id is None else pane_id
        return self.call("read_pane", pane_id=pane_id, lines=lines)["text"]

    def wait_for_text(self, needle, pane_id=None, timeout=10.0, lines=200):
        deadline = time.time() + timeout
        while time.time() < deadline:
            if needle in self.read_pane(pane_id, lines):
                return True
            time.sleep(0.1)
        return False

    def alive(self):
        return self.proc is not None and self.proc.poll() is None

    def stderr_text(self):
        try:
            return self.stderr_path.read_text(errors="replace")
        except OSError:
            return ""

    def zombies(self):
        return [c for c in proc_children(self.proc.pid) if c[1] == "Z"]

    def kill(self):
        """Stop the instance we started (own PID only), then the compositor."""
        self._close_socket()
        if self.proc is not None and self.proc.poll() is None:
            self.proc.terminate()
            try:
                self.proc.wait(timeout=5)
            except subprocess.TimeoutExpired:
                self.proc.kill()
                self.proc.wait(timeout=5)
        if self.compositor is not None:
            self.compositor.stop()
            self.compositor = None

    def cleanup(self):
        self.kill()
        sock = runtime_dir() / "monkeyshell" / f"control-{self.proc.pid}.sock" if self.proc else None
        if sock is not None:
            sock.unlink(missing_ok=True)
        if self._owns_workdir:
            shutil.rmtree(self.workdir, ignore_errors=True)

    def __enter__(self):
        return self.start()

    def __exit__(self, *exc):
        self.cleanup()


def center(rect):
    return rect["x"] + rect["width"] / 2.0, rect["y"] + rect["height"] / 2.0


if __name__ == "__main__":
    import argparse
    import sys

    sys.path.insert(0, str(Path(__file__).resolve().parent))
    parser = argparse.ArgumentParser(description="Open a headless MonkeyShell and print/capture its UI state")
    parser.add_argument("--binary")
    parser.add_argument("--installed", action="store_true")
    parser.add_argument("--screenshot")
    args = parser.parse_args()
    with MonkeyShell(binary=args.binary, use_installed=args.installed, headless=True) as ms:
        print(json.dumps(ms.state(), indent=2))
        if args.screenshot:
            print(ms.screenshot(args.screenshot))
