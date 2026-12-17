#!/usr/bin/env python3
"""Randomised UI soak tester for MonkeyShell (stdlib only, reproducible).

Runs N random UI steps against a real, headless MonkeyShell through the
control socket (see ``msui.py``), checks a set of invariants after *every*
step, records the exact socket operations sent, and on failure saves a PNG
screenshot, writes a replay script and (optionally) minimises it.

Examples::

    python3 tools/soak.py --seed 7 --steps 300
    python3 tools/soak.py --seed 1-5 --steps 500 --size 1000x700 --variant notitlebar
    python3 tools/soak.py --seed 3 --steps 60 --screenshots
    python3 tools/soak.py --replay out/seed3-fail.json --minimize

Reproducing a failure: the same ``--seed``/``--steps``/``--size``/``--variant``
regenerates the same action plan (timing dependent behaviour aside); the
``*-fail.json`` file stores the concrete operations for exact replay with
``--replay``.

Invariants checked after each step
----------------------------------
alive            process still running, no ``panicked`` in stderr
responsive       ``ui_sync`` + ``ui_state`` answer in time
bounds           every visible pane rect of the active tab lies inside the area
                 below the tab bar
tiling           pane rects do not overlap and cover the usable area
grid             rows/cols match the content rect and the cell size
focus            focused pane exists and belongs to the active tab
modal            at most one modal overlay is open
drags            no divider/title/tab drag left pending after a step
zombies          no zombie children
resources        RSS / threads / file descriptors stay bounded (end of run)
"""
import argparse
import json
import math
import random
import sys
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from msui import MonkeyShell, UiError  # noqa: E402

VARIANTS = {
    "default": "",
    "notitlebar": "[features]\npane_titlebar = false\n",
    "noscrollback": "[terminal]\nscrollback_lines = 0\n",
    "hold": "[terminal]\nexit_action = \"hold\"\n",
    "restart": "[terminal]\nexit_action = \"restart\"\n",
    "dim": "[colors]\ninactive_pane_dim = 0.5\n",
    "palette": (
        "font_size = 15.0\n[colors]\nbackground = \"#1e1e2e\"\nforeground = \"#cdd6f4\"\n"
        "background_opacity = 1.0\ninactive_pane_dim = 0.3\n"
    ),
    "smallfont": "font_size = 9.0\n",
    "bigfont": "font_size = 22.0\n",
}

MODALS = ("palette", "search", "preferences", "changes", "agents", "claude", "rename")
EPS = 1.01


class Failure(Exception):
    def __init__(self, name, detail):
        super().__init__(f"{name}: {detail}")
        self.name = name
        self.detail = detail


def rect_right(r):
    return r["x"] + r["width"]


def rect_bottom(r):
    return r["y"] + r["height"]


def check_state(state, check_grid=True):
    """Return a list of (invariant, detail) violations for one state snapshot."""
    problems = []
    window = state["window"]
    tabs = state["tabs"]
    if not tabs:
        return [("focus", "no tabs")]
    active = state["active_tab"]
    if not 0 <= active < len(tabs):
        return [("focus", f"active_tab {active} out of range")]
    tab = tabs[active]
    area_top = window["tab_bar_height"]
    visible = [p for p in tab["panes"] if p["rect"] is not None]
    ids = {p["id"] for p in tab["panes"]}
    if tab["focused_pane_id"] not in ids:
        problems.append(("focus", f"focused pane {tab['focused_pane_id']} not in active tab {sorted(ids)}"))
    if sum(1 for p in tab["panes"] if p["focused"]) != 1:
        problems.append(("focus", "not exactly one pane flagged focused"))
    for p in visible:
        r = p["rect"]
        if r["x"] < -EPS or r["y"] < area_top - EPS or rect_right(r) > window["width"] + EPS \
                or rect_bottom(r) > window["height"] + EPS:
            problems.append(("bounds", f"pane {p['id']} rect {r} outside {window['width']}x{window['height']}"))
        if r["width"] <= 0 or r["height"] <= 0:
            problems.append(("bounds", f"pane {p['id']} has empty rect {r}"))
    for i, a in enumerate(visible):
        for b in visible[i + 1:]:
            ra, rb = a["rect"], b["rect"]
            ow = min(rect_right(ra), rect_right(rb)) - max(ra["x"], rb["x"])
            oh = min(rect_bottom(ra), rect_bottom(rb)) - max(ra["y"], rb["y"])
            if ow > EPS and oh > EPS:
                problems.append(("tiling", f"panes {a['id']} and {b['id']} overlap {ow:.1f}x{oh:.1f}"))
    if visible and window["width"] > 0:
        usable = window["width"] * (window["height"] - area_top)
        covered = sum(p["rect"]["width"] * p["rect"]["height"] for p in visible)
        slack = 2.0 * (window["width"] + window["height"]) * len(visible)
        if abs(usable - covered) > slack:
            problems.append(("tiling", f"panes cover {covered:.0f}px^2 of {usable:.0f}px^2 usable"))
    if check_grid:
        for p in visible:
            c = p["content_rect"]
            cw, ch = p["cell_width"], p["cell_height"]
            if cw <= 0 or ch <= 0:
                continue
            for label, got, size, cell, floor in (("rows", p["rows"], c["height"], ch, 1), ("cols", p["cols"], c["width"], cw, 2)):
                ratio = int(size) / cell
                allowed = {max(floor, math.floor(ratio)), max(floor, math.floor(ratio + 1e-3))}
                if got not in allowed:
                    problems.append(("grid", f"pane {p['id']} {label}={got}, content {size:.1f}px / cell {cell:.2f} = {ratio:.2f}"))
    overlays = state["overlays"]
    open_modals = [name for name in MODALS if overlays.get(name)]
    if overlays.get("close_confirm"):
        open_modals.append("close_confirm")
    if len(open_modals) > 1:
        problems.append(("modal", f"several modals open at once: {open_modals}"))
    if overlays.get("context_menu") and open_modals:
        problems.append(("modal", f"context menu open together with {open_modals}"))
    return problems


def zombie_problems(ms, grace=2.0):
    zombies = ms.zombies()
    deadline = time.time() + grace
    while zombies and time.time() < deadline:
        time.sleep(0.1)
        zombies = ms.zombies()
    return [("zombies", f"zombie children: {zombies}")] if zombies else []


class Soak:
    def __init__(self, seed, steps, size, variant, outdir, display=None, screenshots=False,
                 binary=None, rss_limit_mib=400, verbose=False, headless_size="1280x800",
                 allow=()):
        self.seed = seed
        self.steps = steps
        self.size = size
        self.variant = variant
        self.outdir = Path(outdir)
        self.outdir.mkdir(parents=True, exist_ok=True)
        self.display = display
        self.screenshots = screenshots
        self.binary = binary
        self.rss_limit_kib = rss_limit_mib * 1024
        self.verbose = verbose
        self.headless_size = headless_size
        self.allow = set(allow)
        self.rng = random.Random(seed)
        self.actions = []
        self.series = []
        self.bigfile = None
        self.ms = None
        self.tag = f"seed{seed}-{variant}-{size[0]}x{size[1]}"

    def launch(self):
        self.ms = MonkeyShell(binary=self.binary, config_text=VARIANTS[self.variant], display=self.display,
                              headless=self.display is None, size=self.size, headless_size=self.headless_size)
        self.ms.start()
        self.bigfile = self.ms.workdir / "big.txt"
        with open(self.bigfile, "w") as fh:
            for i in range(120000):
                fh.write(f"line {i} " + "x" * 60 + "\n")
        return self.ms

    def snapshot(self, name):
        path = self.outdir / f"{self.tag}-{name}.png"
        try:
            self.ms.screenshot(path)
        except UiError:
            return None
        return str(path)

    def settle(self, resized=False):
        self.ms.sync()
        if resized:
            time.sleep(0.15)
            self.ms.sync()

    def check(self, step):
        ms = self.ms
        if not ms.alive():
            raise Failure("alive", f"process exited with code {ms.proc.returncode}")
        if "panicked" in ms.stderr_text():
            raise Failure("alive", "panic in stderr:\n" + ms.stderr_text()[-1500:])
        try:
            self.settle()
            state = ms.state()
        except UiError as err:
            raise Failure("responsive", str(err)) from err
        problems = check_state(state)
        for _ in range(3):
            if not problems:
                break
            time.sleep(0.4)
            self.settle(resized=True)
            state = ms.state()
            problems = check_state(state)
        problems += zombie_problems(ms)
        problems += self.drag_problems(state)
        problems = [p for p in problems if p[0] not in self.allow]
        proc = state["process"]
        self.series.append((step, proc["rss_kib"] or 0, proc["threads"] or 0, proc["open_fds"] or 0))
        if problems:
            tab = state["tabs"][state["active_tab"]]
            table = "\n".join(
                f"  pane {p['id']} rect={p['rect']} rows={p['rows']} cols={p['cols']} cell=({p['cell_width']:.2f},{p['cell_height']:.2f}) zoomed={p['zoomed']}"
                for p in tab["panes"])
            w = state["window"]
            raise Failure(problems[0][0], "; ".join(f"[{n}] {d}" for n, d in problems)
                          + f"\n window {w['width']}x{w['height']} tab_bar={w['tab_bar_height']} title_h={w['pane_title_height']}\n" + table)
        return state

    def drag_problems(self, state):
        drag = state["drag"]
        out = []
        if drag["divider_drag"] or drag["title_drag"] is not None or drag["tab_drag"] is not None:
            out.append(("drags", f"drag state left pending: {drag}"))
        return out

    def finish_checks(self):
        if len(self.series) < 40:
            return
        warm = self.series[10:25]
        tail = self.series[-10:]
        base = max(s[1] for s in warm)
        final = sorted(s[1] for s in tail)[len(tail) // 2]
        if final - base > self.rss_limit_kib and "resources" not in self.allow:
            raise Failure("resources", f"RSS grew {(final - base) / 1024:.0f} MiB (base {base / 1024:.0f}, final {final / 1024:.0f})")
        fds = max(s[3] for s in tail) - max(s[3] for s in warm)
        if fds > 40 and "resources" not in self.allow:
            raise Failure("resources", f"open fds grew by {fds}")
        threads = max(s[2] for s in tail) - max(s[2] for s in warm)
        if threads > 30 and "resources" not in self.allow:
            raise Failure("resources", f"threads grew by {threads}")

    def run(self):
        ms = self.launch()
        result = {"seed": self.seed, "variant": self.variant, "size": list(self.size), "steps": 0, "failure": None}
        try:
            self.check(0)
            for step in range(1, self.steps + 1):
                try:
                    state = ms.state()
                except UiError as err:
                    try:
                        ms.proc.wait(timeout=3)
                    except Exception:
                        pass
                    raise Failure("alive" if not ms.alive() else "responsive",
                                  f"state before step {step}: {err} (exit code {ms.proc.poll()})\n{ms.stderr_text()[-800:]}") from err
                name, fn, weight = self.pick(state)
                before = len(ms.log)
                try:
                    note = fn(state) or ""
                except UiError as err:
                    ops = [{k: v for k, v in op.items() if k != "id"} for op in ms.log[before:]]
                    self.actions.append({"step": step, "action": name, "note": "(FAILED)", "ops": ops})
                    time.sleep(0.5)
                    if not ms.alive():
                        raise Failure("alive", f"process died during {name}: {err}\n{ms.stderr_text()[-800:]}") from err
                    raise Failure("responsive", f"{name} failed: {err}") from err
                ops = [{k: v for k, v in op.items() if k != "id"} for op in ms.log[before:]]
                self.actions.append({"step": step, "action": name, "note": note, "ops": ops})
                if self.verbose:
                    print(f"  step {step}: {name} {note}", flush=True)
                self.check(step)
                result["steps"] = step
                if self.screenshots and name not in ("type", "bigoutput", "scroll"):
                    self.snapshot(f"step{step:04d}-{name}")
            self.finish_checks()
        except Failure as failure:
            shot = self.snapshot("FAIL") if ms.alive() else None
            script = self.outdir / f"{self.tag}-fail.json"
            script.write_text(json.dumps({
                "seed": self.seed, "variant": self.variant, "size": list(self.size),
                "invariant": failure.name, "detail": failure.detail, "actions": self.actions,
            }, indent=1))
            result["failure"] = {"invariant": failure.name, "detail": failure.detail,
                                 "screenshot": shot, "script": str(script),
                                 "last_actions": [f"{a['step']}:{a['action']}{a['note']}" for a in self.actions[-6:]]}
        finally:
            if result["failure"] is None:
                result["rss_mib_end"] = round(self.series[-1][1] / 1024) if self.series else None
            ms.cleanup()
        return result

    def pick(self, state):
        table = self.table(state)
        total = sum(w for _, _, w in table)
        roll = self.rng.uniform(0, total)
        for entry in table:
            roll -= entry[2]
            if roll <= 0:
                return entry
        return table[-1]

    def table(self, state):
        tab = state["tabs"][state["active_tab"]]
        total_panes = sum(len(t["panes"]) for t in state["tabs"])
        busy = bool(state["overlays"]["context_menu"]) or any(state["overlays"][m] for m in MODALS) \
            or bool(state["overlays"]["close_confirm"])
        if busy:
            return [("dismiss", self.a_dismiss, 10), ("type_in_modal", self.a_type_in_modal, 3),
                    ("click_menu_item", self.a_click_menu_item, 3)]
        t = [
            ("split_v", lambda s: self.act("split_vertical"), 6),
            ("split_h", lambda s: self.act("split_horizontal"), 6),
            ("new_tab", lambda s: self.act("new_tab"), 3),
            ("zoom", lambda s: self.act("toggle_zoom"), 3),
            ("next_tab", lambda s: self.act("next_tab"), 3),
            ("prev_tab", lambda s: self.act("prev_tab"), 2),
            ("move_tab", self.a_move_tab, 2),
            ("resize_window", self.a_resize_window, 4),
            ("resize_pane_key", self.a_resize_pane_key, 4),
            ("focus_key", self.a_focus_key, 4),
            ("swap_key", self.a_swap_key, 3),
            ("drag_divider", self.a_drag_divider, 5),
            ("drag_title", self.a_drag_title, 4),
            ("rename_tab", self.a_rename_tab, 2),
            ("rename_pane", self.a_rename_pane, 2),
            ("open_overlay", self.a_open_overlay, 5),
            ("type", self.a_type, 6),
            ("bigoutput", self.a_bigoutput, 2),
            ("catfile", self.a_catfile, 1),
            ("broadcast", self.a_broadcast, 2),
            ("context_menu", self.a_context_menu, 4),
            ("tab_click", self.a_tab_click, 4),
            ("scroll", self.a_scroll, 4),
            ("select", self.a_select, 3),
            ("bigpaste", self.a_bigpaste, 1),
            ("click_pane", self.a_click_pane, 4),
            ("zoom_font", self.a_zoom_font, 2),
            ("alt_screen", self.a_alt_screen, 1),
            ("shell_exit", self.a_shell_exit, 1),
        ]
        if total_panes > 1 or len(state["tabs"]) > 1:
            t.append(("close_pane", self.a_close_pane, 6))
        if len(state["tabs"]) > 1:
            t.append(("close_tab_mid", self.a_close_tab_middle, 3))
            t.append(("close_other_tabs", self.a_close_other_tabs, 1))
        if total_panes >= 24:
            t = [e for e in t if e[0] not in ("split_v", "split_h", "new_tab")] + [("close_pane", self.a_close_pane, 20)]
        return t

    def act(self, name):
        self.ms.action(name)
        return f"({name})"

    def a_dismiss(self, state):
        o = state["overlays"]
        cc = o["close_confirm"]
        total = sum(len(t["panes"]) for t in state["tabs"])
        safe = cc and cc["kind"] != "window" and not (
            (cc["kind"] == "tab" and len(state["tabs"]) <= 1) or (cc["kind"] == "pane" and total <= 1))
        if safe and self.rng.random() < 0.5:
            self.ms.key("Enter")
            return "(confirm close)"
        self.ms.key("Escape")
        if state["overlays"]["context_menu"]:
            return "(esc menu)"
        return "(esc)"

    def a_type_in_modal(self, state):
        self.ms.key(self.rng.choice("abcxyz"))
        return ""

    def a_click_menu_item(self, state):
        menu = state["overlays"]["context_menu"]
        if not menu:
            self.ms.key("Escape")
            return "(no menu: esc)"
        total = sum(len(t["panes"]) for t in state["tabs"])
        last = total <= 1 and len(state["tabs"]) <= 1
        ok = [i for i, label in enumerate(menu["entries"])
              if "laude" not in label and "orktree" not in label
              and not (last and label.startswith("Close"))]
        if not ok:
            self.ms.key("Escape")
            return "(esc menu)"
        i = self.rng.choice(ok)
        x = menu["x"] + menu["item_width"] / 2
        y = menu["y"] + menu["item_height"] * (i + 0.5)
        self.ms.click(x, y)
        return f"(item {i}: {menu['entries'][i]})"

    def a_move_tab(self, s):
        return self.act(self.rng.choice(["move_tab_left", "move_tab_right"]))

    def a_resize_window(self, s):
        w = self.rng.choice([400, 520, 640, 800, 1000, 1280, self.rng.randint(300, 1280)])
        h = self.rng.choice([260, 340, 480, 600, 800, self.rng.randint(220, 800)])
        self.ms.resize(w, h)
        self.settle(resized=True)
        return f"({w}x{h})"

    def a_resize_pane_key(self, s):
        d = self.rng.choice(["ArrowUp", "ArrowDown", "ArrowLeft", "ArrowRight"])
        for _ in range(self.rng.randint(1, 4)):
            self.ms.key(d, ["ctrl", "shift"])
        return f"({d})"

    def a_focus_key(self, s):
        d = self.rng.choice(["ArrowUp", "ArrowDown", "ArrowLeft", "ArrowRight"])
        self.ms.key(d, ["alt"])
        return f"({d})"

    def a_swap_key(self, s):
        d = self.rng.choice(["ArrowUp", "ArrowDown", "ArrowLeft", "ArrowRight"])
        self.ms.key(d, ["alt", "shift"])
        return f"({d})"

    def boundaries(self, state):
        tab = state["tabs"][state["active_tab"]]
        vis = [p["rect"] for p in tab["panes"] if p["rect"]]
        found = []
        for a in vis:
            for b in vis:
                if a is b:
                    continue
                if abs(rect_right(a) - b["x"]) < 1.0:
                    lo, hi = max(a["y"], b["y"]), min(rect_bottom(a), rect_bottom(b))
                    if hi - lo > 8:
                        found.append(("v", b["x"], (lo + hi) / 2))
                if abs(rect_bottom(a) - b["y"]) < 1.0:
                    lo, hi = max(a["x"], b["x"]), min(rect_right(a), rect_right(b))
                    if hi - lo > 8:
                        found.append(("h", (lo + hi) / 2, b["y"]))
        return found

    def a_drag_divider(self, state):
        bs = self.boundaries(state)
        if not bs:
            return self.a_click_pane(state)
        kind, x, y = self.rng.choice(bs)
        amount = self.rng.choice([-300, -120, -40, 40, 120, 300, 2000, -2000])
        dx, dy = (amount, 0) if kind == "v" else (0, amount)
        self.ms.drag(x, y, dx, dy, steps=self.rng.randint(1, 12))
        return f"({kind} at {x:.0f},{y:.0f} by {amount})"

    def a_drag_title(self, state):
        tab = state["tabs"][state["active_tab"]]
        th = state["window"]["pane_title_height"]
        vis = [p for p in tab["panes"] if p["rect"]]
        if th <= 0 or len(vis) < 2:
            return self.a_click_pane(state)
        src, dst = self.rng.sample(vis, 2)
        sx = src["rect"]["x"] + src["rect"]["width"] * self.rng.uniform(0.1, 0.6)
        sy = src["rect"]["y"] + th / 2
        r = dst["rect"]
        tx = r["x"] + r["width"] * self.rng.uniform(0.1, 0.9)
        ty = r["y"] + r["height"] * self.rng.uniform(0.1, 0.9)
        self.ms.drag(sx, sy, tx - sx, ty - sy, steps=self.rng.randint(2, 10))
        return f"({src['id']}->{dst['id']})"

    def a_rename_tab(self, s):
        self.ms.action("rename_tab")
        self.settle()
        name = self.rng.choice(["alpha", "x" * 40, "a b c", "ñandú", "", "tab-" + str(self.rng.randint(0, 99))])
        for ch in name:
            self.ms.key(ch if ch != " " else "space")
        self.ms.key(self.rng.choice(["Enter", "Escape"]))
        return f"({name!r})"

    def a_rename_pane(self, state):
        tab = state["tabs"][state["active_tab"]]
        th = state["window"]["pane_title_height"]
        vis = [p for p in tab["panes"] if p["rect"]]
        if th <= 0 or not vis:
            return self.a_click_pane(state)
        p = self.rng.choice(vis)
        x = p["rect"]["x"] + p["rect"]["width"] * 0.3
        self.ms.double_click(x, p["rect"]["y"] + th / 2)
        self.settle()
        if self.ms.state()["overlays"]["rename"]:
            for ch in self.rng.choice(["pane", "zz", "long" * 12]):
                self.ms.key(ch)
            self.ms.key(self.rng.choice(["Enter", "Escape"]))
        return f"({p['id']})"

    def a_open_overlay(self, s):
        name = self.rng.choice(["open_palette", "open_search", "open_preferences", "show_changes", "show_agents"])
        self.ms.action(name)
        return f"({name})"

    def a_type(self, s):
        cmd = self.rng.choice(["echo hello", "ls -la /usr/bin | head -40", "printf 'a\\tb\\n'", "true",
                               "echo -e '\\e[31mred\\e[0m \\u00e9\\u4e2d'", "sleep 1", "cat /etc/hostname", "seq 1 300"])
        self.ms.type_text(cmd + "\n")
        return f"({cmd!r})"

    def a_bigoutput(self, s):
        self.ms.type_text("yes | head -n 100000\n")
        return ""

    def a_catfile(self, s):
        self.ms.type_text(f"cat {self.bigfile}\n")
        return ""

    def a_broadcast(self, s):
        self.ms.action("toggle_broadcast")
        self.ms.type_text("echo bc\n")
        return ""

    def a_context_menu(self, state):
        tab = state["tabs"][state["active_tab"]]
        vis = [p for p in tab["panes"] if p["rect"]]
        if not vis:
            return ""
        r = self.rng.choice(vis)["rect"]
        x = r["x"] + r["width"] * self.rng.uniform(0.02, 0.98)
        y = r["y"] + r["height"] * self.rng.uniform(0.05, 0.98)
        self.ms.click(x, y, button="right")
        return f"({x:.0f},{y:.0f})"

    def a_tab_click(self, state):
        limit = state["window"]["width"] - (80 if len(state["tabs"]) <= 1 else 0)
        x = self.rng.uniform(0, max(1, limit))
        y = self.rng.uniform(1, max(2, state["window"]["tab_bar_height"] - 1))
        button = self.rng.choice(["left", "left", "left", "right"])
        self.ms.click(x, y, button=button)
        return f"({button} {x:.0f},{y:.0f})"

    def a_close_tab_middle(self, state):
        x = self.rng.uniform(30, max(31, state["window"]["width"] * 0.6))
        self.ms.click(x, 8, button="middle")
        return f"({x:.0f})"

    def a_close_other_tabs(self, state):
        self.ms.click(self.rng.uniform(30, min(200, state["window"]["width"] - 90)), 8, button="right")
        return ""

    def a_scroll(self, state):
        tab = state["tabs"][state["active_tab"]]
        vis = [p for p in tab["panes"] if p["rect"]]
        if not vis:
            return ""
        r = self.rng.choice(vis)["rect"]
        x, y = r["x"] + r["width"] / 2, r["y"] + r["height"] / 2
        for _ in range(self.rng.randint(1, 6)):
            self.ms.wheel(x, y, self.rng.choice([-5, -1, 1, 5, 20, -20]))
        return ""

    def a_select(self, state):
        tab = state["tabs"][state["active_tab"]]
        vis = [p for p in tab["panes"] if p["rect"]]
        if not vis:
            return ""
        c = self.rng.choice(vis)["content_rect"]
        x = c["x"] + c["width"] * self.rng.uniform(0.0, 1.0)
        y = c["y"] + c["height"] * self.rng.uniform(0.0, 1.0)
        mods = self.rng.choice([(), (), ("shift",), ("alt",)])
        self.ms.drag(x, y, self.rng.uniform(-300, 300), self.rng.uniform(-200, 200), steps=self.rng.randint(1, 8),
                     modifiers=mods)
        if self.rng.random() < 0.3:
            self.ms.double_click(x, y)
        return f"({x:.0f},{y:.0f})"

    def a_bigpaste(self, s):
        self.ms.send_input("echo " + "p" * 20000 + "\n" + ("x" * 200 + "\n") * 2000)
        return ""

    def a_click_pane(self, state):
        tab = state["tabs"][state["active_tab"]]
        vis = [p for p in tab["panes"] if p["rect"]]
        if not vis:
            return ""
        c = self.rng.choice(vis)["content_rect"]
        self.ms.click(c["x"] + c["width"] * 0.5, c["y"] + c["height"] * self.rng.uniform(0.1, 0.9))
        return ""

    def a_zoom_font(self, s):
        return self.act(self.rng.choice(["zoom_in", "zoom_out", "zoom_reset"]))

    def a_alt_screen(self, s):
        self.ms.type_text(self.rng.choice(["less /etc/services\n", "top -b -n 1 >/dev/null; vi -u NONE /etc/hosts\n"]))
        self.settle()
        time.sleep(0.2)
        self.ms.type_text(self.rng.choice(["q", ":q!\r", "\x03"]))
        return ""

    def a_shell_exit(self, state):
        total = sum(len(t["panes"]) for t in state["tabs"])
        if total <= 1 or state["broadcast"] != "off":
            return "(skipped)"
        self.ms.type_text("exit\n")
        return ""

    def a_close_pane(self, state):
        total = sum(len(t["panes"]) for t in state["tabs"])
        if total <= 1:
            return "(skipped: last pane)"
        self.ms.action("close_pane")
        return ""


def replay(path, outdir, display=None, binary=None, ops_filter=None):
    """Replay a saved failure script; returns the first Failure or None."""
    data = json.loads(Path(path).read_text())
    soak = Soak(data["seed"], 0, tuple(data["size"]), data["variant"], outdir, display=display, binary=binary)
    ms = soak.launch()
    try:
        for i, action in enumerate(data["actions"]):
            if ops_filter is not None and i not in ops_filter:
                continue
            for op in action["ops"]:
                fields = {k: v for k, v in op.items() if k != "op"}
                try:
                    ms.call(op["op"], **fields)
                except UiError:
                    pass
            try:
                soak.check(i)
            except Failure as failure:
                return failure
        return None
    finally:
        ms.cleanup()


def minimize(path, outdir, display=None, binary=None, max_runs=30):
    """Delta-debug the action list of a failure script, keeping the same invariant."""
    data = json.loads(Path(path).read_text())
    target = data["invariant"]
    keep = list(range(len(data["actions"])))
    runs = 0

    def fails(subset):
        nonlocal runs
        runs += 1
        failure = replay(path, outdir, display, binary, ops_filter=set(subset))
        return failure is not None and failure.name == target

    chunk = max(1, len(keep) // 2)
    while chunk >= 1 and runs < max_runs:
        i = 0
        while i < len(keep) and runs < max_runs:
            candidate = keep[:i] + keep[i + chunk:]
            if candidate and fails(candidate):
                keep = candidate
            else:
                i += chunk
        chunk //= 2
    minimal = [data["actions"][i] for i in keep]
    out = Path(outdir) / (Path(path).stem + "-min.json")
    out.write_text(json.dumps({**data, "actions": minimal}, indent=1))
    return minimal, str(out), runs


def parse_seeds(text):
    seeds = []
    for part in text.split(","):
        if "-" in part:
            a, b = part.split("-")
            seeds.extend(range(int(a), int(b) + 1))
        else:
            seeds.append(int(part))
    return seeds


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--seed", default="1", help="seed, list (1,4,9) or range (1-5)")
    parser.add_argument("--steps", type=int, default=200)
    parser.add_argument("--size", default="800x600", help="initial window size WxH")
    parser.add_argument("--variant", default="default", choices=sorted(VARIANTS))
    parser.add_argument("--out", default="soak-out")
    parser.add_argument("--screenshots", action="store_true", help="capture a PNG after each relevant step")
    parser.add_argument("--binary")
    parser.add_argument("--display", help="use this existing Wayland display instead of starting a headless one")
    parser.add_argument("--headless-size", default="1280x800")
    parser.add_argument("--rss-limit-mib", type=int, default=400)
    parser.add_argument("--allow", default="", help="comma list of invariants to ignore (known open bugs)")
    parser.add_argument("--replay")
    parser.add_argument("--minimize", action="store_true")
    parser.add_argument("--verbose", action="store_true")
    args = parser.parse_args()

    from headless import Compositor
    comp = None
    display = args.display
    if display is None:
        comp = Compositor(size=args.headless_size).start()
        display = comp.display
    try:
        if args.replay:
            if args.minimize:
                minimal, out, runs = minimize(args.replay, args.out, display, args.binary)
                print(f"minimised to {len(minimal)} actions in {runs} runs -> {out}")
                for a in minimal:
                    print(f"  {a['step']}: {a['action']}{a['note']}")
                return 1
            failure = replay(args.replay, args.out, display, args.binary)
            print("replay:", failure or "no failure")
            return 1 if failure else 0
        w, h = (int(v) for v in args.size.split("x"))
        failed = 0
        for seed in parse_seeds(args.seed):
            soak = Soak(seed, args.steps, (w, h), args.variant, args.out, display=display,
                        screenshots=args.screenshots, binary=args.binary, rss_limit_mib=args.rss_limit_mib,
                        verbose=args.verbose, headless_size=args.headless_size,
                        allow=[a for a in args.allow.split(",") if a])
            t0 = time.time()
            result = soak.run()
            result["seconds"] = round(time.time() - t0, 1)
            print(json.dumps(result), flush=True)
            if result["failure"]:
                failed += 1
                if args.minimize:
                    minimal, out, runs = minimize(result["failure"]["script"], args.out, display, args.binary)
                    print(f"  minimised to {len(minimal)} actions ({runs} runs): {out}", flush=True)
        return 1 if failed else 0
    finally:
        if comp:
            comp.stop()


if __name__ == "__main__":
    sys.exit(main())
