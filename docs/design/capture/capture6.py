"""Usage: [BIN=path] [OUT=dir] [LANGUAGE_CODE=en|es] python3 capture6.py WIDTH HEIGHT [scenes]. Captures Preferences (every page), Changes and Agents."""
import os, sys, time, shutil, tempfile, subprocess
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "..", "tools"))
from msui import MonkeyShell
R = os.path.abspath(os.path.join(os.path.dirname(__file__), "..", "..", ".."))
S = tempfile.mkdtemp(prefix="mscap6-")
OUT = os.environ.get("OUT", S + "/raw")
os.makedirs(OUT, exist_ok=True)
BIN = os.environ.get("BIN", R + "/target/debug/monkeyshell")
W, H = int(sys.argv[1]), int(sys.argv[2])
tag = f"{W}x{H}"
LANGUAGE = os.environ.get("LANGUAGE_CODE", "")
only = sys.argv[3].split(",") if len(sys.argv) > 3 else None
want = lambda n: only is None or n in only
os.makedirs(S + "/demo", exist_ok=True); os.makedirs(S + "/agentbin", exist_ok=True)
def sh(*a, cwd=None): subprocess.run(a, cwd=cwd or S + "/demo", check=True, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
sh("git", "init", "-q", "-b", "main"); sh("git", "config", "user.email", "d@example.com"); sh("git", "config", "user.name", "D")
d = S + "/demo"
os.makedirs(d + "/src", exist_ok=True)
open(d + "/src/main.rs", "w").write("fn main() {\n    let name = \"world\";\n    println!(\"hello, {}\", name);\n    run();\n}\n\nfn run() {\n    let retries = 3;\n    for i in 0..retries {\n        println!(\"attempt {}\", i);\n    }\n}\n")
open(d + "/README.md", "w").write("# demo\n\nA small demo repository.\n")
open(d + "/old.txt", "w").write("obsolete\nfile\n")
open(d + "/config.toml", "w").write("[server]\nport = 8080\n")
sh("git", "add", "."); sh("git", "commit", "-q", "-m", "initial")
open(d + "/src/main.rs", "w").write("fn main() {\n    let name = \"MonkeyShell\";\n    println!(\"hello, {}!\", name);\n    run();\n    shutdown();\n}\n\nfn run() {\n    let retries = 5;\n    for i in 0..retries {\n        println!(\"attempt {}\", i);\n    }\n}\n\nfn shutdown() {\n    println!(\"bye\");\n}\n")
open(d + "/README.md", "w").write("# demo\n\nA small demo repository.\n\nRun it with cargo.\n"); sh("git", "add", "README.md")
open(d + "/config.toml", "w").write("[server]\nport = 9090\n")
sh("git", "add", "config.toml")
open(d + "/config.toml", "a").write("host = \"0.0.0.0\"\n")
os.remove(d + "/old.txt")
open(d + "/NOTES.md", "w").write("todo\nship it\n")
open(d + "/src/lib.rs", "w").write("pub fn add(a: i32, b: i32) -> i32 {\n    a + b\n}\n")
with open(S + "/agentbin/claude", "w") as f: f.write("#!/bin/sh\nexec -a claude sleep \"$1\"\n")
os.chmod(S + "/agentbin/claude", 0o755)
wd = S + "/wd"; os.makedirs(wd + "/plugins", exist_ok=True)
for p in ("explain-with-claude", "copy-as-markdown"): shutil.copytree(f"{R}/examples/plugins/{p}", f"{wd}/plugins/{p}")
cfg = "[terminal]\nconfirm_close_running = true\n"
if LANGUAGE: cfg += f'[ui]\nlanguage = "{LANGUAGE}"\n'
env = {"PATH": S + "/agentbin:" + os.environ["PATH"]}
PAGES = ["global", "appearance", "terminal", "features", "profiles", "layouts", "agents", "keybindings", "plugins", "about"]

def shot(ms, name):
    ms.sync(); time.sleep(0.5); ms.sync()
    ms.screenshot(f"{OUT}/{name}-{LANGUAGE or 'en'}-{tag}.png")

def esc(ms):
    ms.key("Escape"); ms.sync(); time.sleep(0.3)

def ty(ms, t, w=0.5):
    ms.type_text(t); ms.sync(); time.sleep(w)

with MonkeyShell(binary=BIN, headless=True, headless_size="1600x1000", size=(W, H), config_text=cfg, env=env, workdir=wd) as ms:
    ty(ms, f"cd {d} && clear\n")
    if want("prefs"):
        pages = os.environ.get("PAGES", ",".join(PAGES)).split(",")
        ms.action("open_preferences"); time.sleep(0.6)
        ms.move(W / 2, H / 2); ms.sync()
        for i, name in enumerate(PAGES):
            if name in pages:
                shot(ms, f"prefs-{i:02d}-{name}")
            ms.key("Tab", modifiers=["ctrl"]); ms.sync(); time.sleep(0.25)
        if want("prefs-record"):
            for _ in range(7): ms.key("Tab", modifiers=["ctrl"]); ms.sync(); time.sleep(0.2)
            mw = min(840, W - 24) if (W <= 800 or H <= 600) else 840
            mh = min(620, H - 24) if (W <= 800 or H <= 600) else 620
            left, top = (W - mw) / 2, (H - mh) / 2
            ms.move(left + mw - 90, top + 178); ms.sync(); ms.click(left + mw - 90, top + 178)
            shot(ms, "prefs-record")
            esc(ms)
        if want("prefs-search"):
            for c in ("fuente" if LANGUAGE == "es" else "font"): ms.key(c)
            shot(ms, "prefs-search")
        esc(ms); esc(ms)
    if want("changes"):
        ms.action("show_changes"); time.sleep(1.5); shot(ms, "changes-1")
        ms.key("Down"); ms.sync(); ms.key("Down"); ms.sync(); time.sleep(0.8); shot(ms, "changes-2")
        for _ in range(3): ms.key("Down"); ms.sync()
        time.sleep(0.8); shot(ms, "changes-3")
        esc(ms)
    if want("agents"):
        ms.action("new_tab"); ms.sync(); time.sleep(0.4)
        ty(ms, f"cd {d} && clear && printf '\\033]0;refactor prefs\\007' && claude 600\n", 1.5)
        ms.action("new_tab"); ms.sync(); time.sleep(0.4)
        ty(ms, f"cd {d}/src && clear && printf '\\033]0;fix pagination\\007\\033]7501;state=working\\007'\n")
        ms.action("new_tab"); ms.sync(); time.sleep(0.4)
        ty(ms, f"cd /tmp && clear && printf '\\033]0;docs rewrite\\007\\033]7501;state=blocked\\007'\n")
        ms.action("new_tab"); ms.sync(); time.sleep(0.4)
        ty(ms, f"cd {d} && clear && printf '\\033]0;flaky suite\\007\\033]7501;state=done\\007'\n")
        time.sleep(3.0)
        ms.action("show_agents"); time.sleep(1.0); shot(ms, "agents-1")
        ms.key("Down"); ms.sync(); time.sleep(0.3); shot(ms, "agents-2")
        esc(ms)
print("out", OUT)
if not OUT.startswith(S): shutil.rmtree(S, ignore_errors=True)
