#!/usr/bin/env python3
"""Run a throwaway Wayland compositor with no physical output.

The UI test harness must never open windows on the user's real desktop. This
module starts a *separate* compositor with a virtual monitor on its own
WAYLAND_DISPLAY socket and its own private D-Bus session, so nothing it
displays reaches the real screen and nothing can steal focus.

Supported back ends, probed in this order:

* ``gnome-shell --headless`` (GNOME 45+; this is what the project machine has)
* ``weston --backend=headless``
* ``cage`` / ``sway`` with ``WLR_BACKENDS=headless``

Only the processes started here are ever signalled (our own process group,
created with ``setsid``), never anything found by name.

Usage::

    python3 tools/headless.py start [--size 1280x800] [--display NAME]
    python3 tools/headless.py stop  --pidfile PATH
    python3 tools/headless.py probe

or from Python::

    with Compositor(size="1280x800") as comp:
        env = comp.env()
"""
import argparse
import os
import shutil
import signal
import subprocess
import sys
import tempfile
import time
from pathlib import Path


def runtime_dir():
    return Path(os.environ.get("XDG_RUNTIME_DIR") or f"/run/user/{os.getuid()}")


def probe():
    """Report which headless back ends and software Vulkan drivers exist."""
    found = {}
    for name in ("gnome-shell", "mutter", "weston", "cage", "sway", "vulkaninfo"):
        found[name] = shutil.which(name)
    icd = Path("/usr/share/vulkan/icd.d/lvp_icd.json")
    found["lavapipe_icd"] = str(icd) if icd.exists() else None
    return found


class CompositorError(RuntimeError):
    pass


class Compositor:
    def __init__(self, size="1280x800", display=None, backend=None, log_path=None):
        self.size = size
        self.display = display or f"msui-{os.getpid()}-{int(time.time()) % 100000}"
        self.backend = backend or self._pick_backend()
        self.log_path = Path(log_path) if log_path else Path(tempfile.gettempdir()) / f"{self.display}.log"
        self.proc = None
        self._log = None

    @staticmethod
    def _pick_backend():
        if shutil.which("gnome-shell") and shutil.which("dbus-run-session"):
            return "gnome-shell"
        if shutil.which("weston"):
            return "weston"
        if shutil.which("cage"):
            return "cage"
        if shutil.which("sway"):
            return "sway"
        raise CompositorError(
            "no headless Wayland compositor found (tried gnome-shell, weston, cage, sway); "
            "install one or run against a visible session explicitly"
        )

    def _command(self):
        env = os.environ.copy()
        env.pop("DISPLAY", None)
        if self.backend == "gnome-shell":
            cmd = [
                "dbus-run-session", "--", "gnome-shell", "--headless", "--wayland", "--no-x11",
                f"--wayland-display={self.display}", "--virtual-monitor", self.size,
            ]
        elif self.backend == "weston":
            w, h = self.size.split("x")
            cmd = [
                "weston", "--backend=headless", f"--socket={self.display}",
                f"--width={w}", f"--height={h}", "--no-config",
            ]
        elif self.backend == "cage":
            env["WLR_BACKENDS"] = "headless"
            env["WLR_LIBINPUT_NO_DEVICES"] = "1"
            env["WAYLAND_DISPLAY"] = self.display
            cmd = ["cage", "--", "sleep", "86400"]
        else:
            env["WLR_BACKENDS"] = "headless"
            env["WLR_LIBINPUT_NO_DEVICES"] = "1"
            cmd = ["sway", "--unsupported-gpu"]
        return cmd, env

    def start(self, timeout=30.0):
        cmd, env = self._command()
        self._log = open(self.log_path, "wb")
        self.proc = subprocess.Popen(
            cmd, env=env, stdout=self._log, stderr=subprocess.STDOUT,
            stdin=subprocess.DEVNULL, start_new_session=True,
        )
        sock = runtime_dir() / self.display
        deadline = time.time() + timeout
        while time.time() < deadline:
            if self.proc.poll() is not None:
                raise CompositorError(f"{self.backend} exited early (code {self.proc.returncode}); see {self.log_path}")
            if sock.exists():
                time.sleep(0.5)
                return self
            time.sleep(0.1)
        self.stop()
        raise CompositorError(f"{self.backend} did not create {sock} within {timeout}s; see {self.log_path}")

    def env(self):
        env = os.environ.copy()
        env.pop("DISPLAY", None)
        env["WAYLAND_DISPLAY"] = self.display
        env["XDG_SESSION_TYPE"] = "wayland"
        return env

    def stop(self):
        proc, self.proc = self.proc, None
        if proc is None:
            return
        if proc.poll() is None:
            try:
                os.killpg(proc.pid, signal.SIGTERM)
            except ProcessLookupError:
                pass
            try:
                proc.wait(timeout=8)
            except subprocess.TimeoutExpired:
                try:
                    os.killpg(proc.pid, signal.SIGKILL)
                except ProcessLookupError:
                    pass
                proc.wait(timeout=5)
        for leftover in (runtime_dir() / self.display, runtime_dir() / f"{self.display}.lock"):
            leftover.unlink(missing_ok=True)
        if self._log:
            self._log.close()
            self._log = None

    def __enter__(self):
        return self.start()

    def __exit__(self, *exc):
        self.stop()


def _main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = parser.add_subparsers(dest="cmd", required=True)
    start = sub.add_parser("start", help="start a headless compositor and print its display name")
    start.add_argument("--size", default="1280x800")
    start.add_argument("--display")
    start.add_argument("--pidfile", default=str(Path(tempfile.gettempdir()) / "msui-headless.pid"))
    stop = sub.add_parser("stop", help="stop the compositor recorded in the pidfile (its own process group only)")
    stop.add_argument("--pidfile", default=str(Path(tempfile.gettempdir()) / "msui-headless.pid"))
    sub.add_parser("probe", help="report available back ends")
    args = parser.parse_args()
    if args.cmd == "probe":
        for key, value in probe().items():
            print(f"{key}: {value}")
        return 0
    if args.cmd == "start":
        comp = Compositor(size=args.size, display=args.display)
        comp.start()
        Path(args.pidfile).write_text(f"{comp.proc.pid}\n{comp.display}\n")
        print(comp.display)
        return 0
    pid_text = Path(args.pidfile).read_text().split()
    pid = int(pid_text[0])
    try:
        os.killpg(pid, signal.SIGTERM)
    except ProcessLookupError:
        pass
    Path(args.pidfile).unlink(missing_ok=True)
    return 0


if __name__ == "__main__":
    sys.exit(_main())
