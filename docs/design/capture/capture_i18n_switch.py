"""Usage: [BIN=path] [OUT=dir] python3 capture_i18n_switch.py WIDTH HEIGHT. Changes the language from Preferences with the window open and captures before and after."""
import os, sys, time, tempfile
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "..", "tools"))
from msui import MonkeyShell
R = os.path.abspath(os.path.join(os.path.dirname(__file__), "..", "..", ".."))
S = tempfile.mkdtemp(prefix="mscapsw-")
OUT = os.environ.get("OUT", S + "/raw")
os.makedirs(OUT, exist_ok=True)
BIN = os.environ.get("BIN", R + "/target/debug/monkeyshell")
W, H = int(sys.argv[1]), int(sys.argv[2])
tag = f"{W}x{H}"
wd = S + "/wd"; os.makedirs(wd, exist_ok=True)

def shot(ms, name):
    ms.sync(); time.sleep(0.5); ms.sync()
    ms.screenshot(f"{OUT}/{name}-{tag}.png")

def pick(ms, combo, index, name):
    ms.move(*combo); ms.sync(); ms.move(combo[0] + 1, combo[1] + 1); ms.sync(); ms.click(*combo)
    time.sleep(0.5); ms.sync()
    shot(ms, f"{name}-dropdown")
    ms.click(combo[0], combo[1] + 33 * (index + 1)); time.sleep(0.6); ms.sync()

with MonkeyShell(binary=BIN, headless=True, headless_size="1600x1000", size=(W, H), config_text='[ui]\nlanguage = "en"\n', env={"LANG": "en_US.UTF-8"}, workdir=wd) as ms:
    ms.action("new_tab"); ms.sync(); time.sleep(0.4)
    ms.action("open_preferences"); time.sleep(0.5); ms.sync()
    shot(ms, "switch-1-english")
    combo = (230, 186)
    pick(ms, combo, 2, "switch-2")
    shot(ms, "switch-3-spanish-live")
    ms.key("Escape"); ms.sync(); time.sleep(0.3)
    saved = open(wd + "/monkeyshell.toml").read()
    print("saved language es:", 'language = "es"' in saved)
    p = ms.state()["tabs"][0]["panes"][0]["content_rect"]
    ms.click(p["x"] + 100, p["y"] + 80, button="right"); shot(ms, "switch-4-menu-spanish"); ms.key("Escape"); ms.sync()
    ms.action("open_preferences"); time.sleep(0.5); ms.sync()
    pick(ms, (230, 202), 1, "switch-5")
    shot(ms, "switch-6-english-again")
    ms.key("Escape"); ms.sync(); time.sleep(0.3)
    saved = open(wd + "/monkeyshell.toml").read()
    print("saved language en:", 'language = "en"' in saved)
print("out", OUT)
