"""Usage: [BIN=path] [OUT=dir] python3 capture7.py WIDTH HEIGHT [scenes]. Chrome captures for step 7 (tab bar, pane titles, context menus)."""
import os, sys, time, shutil, tempfile, subprocess
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "..", "tools"))
from msui import MonkeyShell
R = os.path.abspath(os.path.join(os.path.dirname(__file__), "..", "..", ".."))
S = tempfile.mkdtemp(prefix="mscap7-")
OUT = os.environ.get("OUT", S + "/raw")
os.makedirs(OUT, exist_ok=True)
BIN = os.environ.get("BIN", R + "/target/debug/monkeyshell")
W, H = int(sys.argv[1]), int(sys.argv[2])
tag = f"{W}x{H}"
only = sys.argv[3].split(",") if len(sys.argv) > 3 else None
want = lambda n: only is None or n in only
os.makedirs(S + "/demo", exist_ok=True)
def sh(*a): subprocess.run(a, cwd=S + "/demo", check=True, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
sh("git", "init", "-q", "-b", "main"); sh("git", "config", "user.email", "d@example.com"); sh("git", "config", "user.name", "D")
open(S + "/demo/a.txt", "w").write("a\n"); sh("git", "add", "."); sh("git", "commit", "-q", "-m", "init")
open(S + "/demo/a.txt", "w").write("b\n"); open(S + "/demo/n.txt", "w").write("n\n")
wd = S + "/wd"; os.makedirs(wd, exist_ok=True)
LONG = "gopenux@gx-lt-pc2k42ft:/tmp/claude-1000/s/667099552689/scratchpad/demo"
LANGUAGE = os.environ.get("LANGUAGE_CODE", "")
LANG_CFG = f'[ui]\nlanguage = "{LANGUAGE}"\n' if LANGUAGE else ""
OWNER = '[colors]\nbackground = "#000000"\nforeground = "#ffffff"\nfocus_border_color = "#cc0000"\n'

def shot(ms, name):
    ms.sync(); time.sleep(0.5); ms.sync()
    ms.screenshot(f"{OUT}/{name}-{tag}.png")

def esc(ms):
    ms.key("Escape"); ms.sync(); time.sleep(0.3)

def setup_tabs(ms, titles, states, splits_in_first=True):
    def ty(t, w=0.5): ms.type_text(t); ms.sync(); time.sleep(w)
    for i, title in enumerate(titles):
        if i > 0:
            ms.action("new_tab"); ms.sync(); time.sleep(0.4)
        ty(f"cd {S}/demo && clear && printf '\\033]0;{title}\\007'\n")
        st = states[i] if i < len(states) else None
        if st:
            ty(f"printf '\\033]7501;state={st}\\007'\n", 0.4)
    if splits_in_first:
        ms.action("goto_tab_1") if False else None
        for _ in range(len(titles) - 1):
            ms.action("prev_tab"); ms.sync()
        ms.action("split_vertical"); ms.sync(); time.sleep(0.4)
        ty(f"cd {S}/demo && clear && printf '\\033]0;git log\\007'\n")
        ms.action("split_horizontal"); ms.sync(); time.sleep(0.4)
        ty(f"cd {S}/demo && clear && printf '\\033]0;git status\\007'\n")

def scene_main(name, cfg, titles, states):
    with MonkeyShell(binary=BIN, headless=True, headless_size="1600x1000", size=(W, H), config_text=cfg + LANG_CFG, env={}, workdir=wd) as ms:
        setup_tabs(ms, titles, states)
        st = ms.state(); win = st["window"]; bar = win["tab_bar_height"]
        tabs = st["tabs"]
        shot(ms, f"{name}-01-base")
        t1 = tabs[1]["rect"] if len(tabs) > 1 else tabs[0]["rect"]
        if True:
            ms.move(t1["x"] + t1["width"] / 2, bar / 2); ms.sync(); ms.move(t1["x"] + t1["width"] / 2 + 1, bar / 2); shot(ms, f"{name}-02-hover-tab")
            ms.move(t1["x"] + t1["width"] - 17, bar / 2); ms.sync(); ms.move(t1["x"] + t1["width"] - 16, bar / 2); shot(ms, f"{name}-03-hover-close")
            tb = win["toolbar"]
            if tb:
                b = tb[0]; ms.move(b["x"] + 14, bar / 2); ms.sync(); ms.move(b["x"] + 15, bar / 2); shot(ms, f"{name}-04-hover-icon")
            pr = tabs[st["active_tab"]]["panes"][0]["rect"]
            ms.move(pr["x"] + pr["width"] / 2, pr["y"] + 10); ms.sync(); ms.move(pr["x"] + pr["width"] / 2 + 1, pr["y"] + 10); shot(ms, f"{name}-05-hover-pane-title")
            ms.move(W / 2, H / 2); ms.sync()
        if True:
            p = tabs[st["active_tab"]]["panes"][0]["content_rect"]
            ms.click(p["x"] + p["width"] / 2, p["y"] + 60, button="right"); shot(ms, f"{name}-06-ctx-pane"); esc(ms)
            ms.click(t1["x"] + t1["width"] / 2, bar / 2, button="right"); shot(ms, f"{name}-07-ctx-tab"); esc(ms)
            ms.click(W - 6, H - 6, button="right"); shot(ms, f"{name}-08-ctx-corner"); esc(ms)

def scene_plain(name, cfg, titles, states):
    with MonkeyShell(binary=BIN, headless=True, headless_size="1600x1000", size=(W, H), config_text=cfg, env={}, workdir=wd) as ms:
        setup_tabs(ms, titles, states, splits_in_first=False)
        shot(ms, f"{name}-01-base")

if want("dark"):
    scene_main("dark", "", [LONG, "api-server", "logs · prod"], ["blocked", "working", None])
if want("owner"):
    scene_main("owner", OWNER, [LONG, "api-server", "logs · prod"], ["blocked", "working", None])
if want("one"):
    scene_plain("one", "", ["monkeyshell"], [])
if want("eight"):
    scene_plain("eight", "", [f"{n}" for n in ["monkeyshell", LONG, "api-server", "logs · prod", "db-migrations", "frontend", "k8s-mtx", "docs"]], ["working", "blocked", None, "done"])
print("out", OUT)
if not OUT.startswith(S): shutil.rmtree(S, ignore_errors=True)
