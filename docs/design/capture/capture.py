"""Usage: python3 capture.py WIDTH HEIGHT [states]. Needs a fake claude in $S/bin/claude and a git repo in $S/demo; see docs/ui-testing.md for the harness."""
import os
import sys, json, time, os, shutil
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)),"..","..","..","tools"))
from msui import MonkeyShell
R=os.path.abspath(os.path.join(os.path.dirname(__file__),"..","..",".."))
import tempfile
S=tempfile.mkdtemp(prefix="mscap-")
os.makedirs(S+"/bin",exist_ok=True); os.makedirs(S+"/agentbin",exist_ok=True); os.makedirs(S+"/demo",exist_ok=True)
OUT=S+"/raw"
os.makedirs(OUT, exist_ok=True)
W,H = int(sys.argv[1]), int(sys.argv[2])
tag=f"{W}x{H}"
only = sys.argv[3].split(",") if len(sys.argv)>3 else None
def want(n): return only is None or n in only
def shot(ms,name):
    ms.sync(); time.sleep(0.4); ms.sync()
    ms.screenshot(f"{OUT}/{name}-{tag}.png")
def esc(ms):
    ms.key("Escape"); ms.sync(); time.sleep(0.25)
cfg="[terminal]\nconfirm_close_running = true\n[claude]\nconfirm_before_send = true\nshow_usage = true\n"
env={"MONKEYSHELL_CLAUDE_BIN":os.environ.get("CB",S+"/bin/claude"),"PATH":S+"/agentbin:"+os.environ["PATH"]}
wd=S+"/wd"; shutil.rmtree(wd,ignore_errors=True); os.makedirs(wd+"/plugins")
for p in ("explain-with-claude","copy-as-markdown"): shutil.copytree(f"{R}/examples/plugins/{p}", f"{wd}/plugins/{p}")
with MonkeyShell(binary=R+"/target/release/monkeyshell", headless=True, headless_size="1600x1000", size=(W,H), config_text=cfg, env=env, workdir=wd) as ms:
    def ty(t,w=0.5): ms.type_text(t); ms.sync(); time.sleep(w)
    print("window", ms.state()["window"]["width"], ms.state()["window"]["height"])
    ty(f"cd {S}/demo && clear\n")
    ms.action("new_tab"); ms.sync(); time.sleep(0.4)
    ty(f"cd {S}/demo && clear && echo second tab\n")
    ms.action("split_vertical"); ms.sync(); time.sleep(0.4)
    ty(f"cd {S}/demo && clear && git log --oneline\n")
    ms.action("split_horizontal"); ms.sync(); time.sleep(0.4)
    ty(f"cd {S}/demo && clear\n")
    st=ms.state(); win=st["window"]; tbh=win["tab_bar_height"]
    tab=st["tabs"][st["active_tab"]]
    ms.action("prev_tab") ; ms.sync()
    ms.action("next_tab"); ms.sync()
    ms.action("focus_pane_left") if False else None
    shot(ms,"00-base-tabs-splits")
    if want("ctx"):
        p=tab["panes"][0]["content_rect"]
        ms.click(p["x"]+p["width"]/2,p["y"]+80,button="right"); shot(ms,"01-context-menu-pane"); esc(ms)
        ms.click(win["width"]*0.45, tbh/2, button="right"); shot(ms,"02-context-menu-tab"); esc(ms)
        pp=tab["panes"][0]["rect"]
        ms.click(pp["x"]+pp["width"]/2, pp["y"]+tbh/2+6, button="right"); shot(ms,"03-context-menu-pane-title"); esc(ms)
        ty("echo selecttext\n")
        ms.double_click(p["x"]+60,p["y"]+10)
        ms.click(p["x"]+p["width"]/2,p["y"]+80,button="right"); shot(ms,"03b-context-menu-with-selection"); esc(ms)
    if want("rename"):
        ms.action("rename_tab"); shot(ms,"04-rename-tab"); esc(ms)
        pp=tab["panes"][0]["rect"]
        ms.move(pp["x"]+pp["width"]/2, pp["y"]+tbh/2+6); ms.sync()
        ms.double_click(pp["x"]+pp["width"]/2, pp["y"]+tbh/2+6); ms.sync(); time.sleep(0.4); shot(ms,"04b-rename-pane"); esc(ms)
    if want("palette"):
        ms.action("open_palette"); shot(ms,"05-palette-empty")
        for c in "spl": ms.key(c)
        shot(ms,"06-palette-filtered"); esc(ms)
    if want("search"):
        ms.action("open_search")
        for c in "init": ms.key(c)
        shot(ms,"07-search"); esc(ms)
    if want("changes"):
        ms.action("show_changes"); time.sleep(1.2); shot(ms,"08-changes"); esc(ms)
    if want("agents"):
        ms.action("show_agents"); time.sleep(0.5); shot(ms,"09-agents-idle"); esc(ms)
    if want("claude"):
        ty("cargo build --offline 2>&1 | head -3; false\n"); time.sleep(0.5)
        ms.action("ask_claude"); shot(ms,"10-claude-compose")
        for c in "why did it fail": ms.key(c if c!=" " else "space")
        shot(ms,"11-claude-compose-typed")
        ms.key("Enter"); time.sleep(1.0); shot(ms,"12-claude-waiting")
        time.sleep(3.5); shot(ms,"12b-claude-streaming")
        time.sleep(6.0); shot(ms,"13-claude-answer")
        esc(ms)
    if want("closeconfirm"):
        ty("sleep 300\n"); time.sleep(0.5)
        ms.action("close_pane"); shot(ms,"15-close-confirm"); esc(ms)
        ms.key("c",modifiers=["ctrl"]); time.sleep(0.4)
    if want("prefs"):
        ms.action("open_preferences"); time.sleep(0.5); ms.sync()
        names=["global","appearance","terminal","features","profiles","layouts","agents","keybindings","plugins","about"]
        shot(ms,"19-prefs-open")
        for k,n in enumerate(names):
            NX=int(os.environ.get("NX","70")); ms.move(NX,96+37*k-16); ms.sync(); ms.move(NX+.5,96+37*k-15); ms.sync(); ms.click(NX,96+37*k-16)
            time.sleep(0.4); shot(ms,f"{20+k}-prefs-{n}")
        esc(ms)
    if want("agentsrun"):
        ms.action("new_tab"); ms.sync(); time.sleep(0.5)
        ty(f"cd {S}/demo && clear && claude 600\n"); time.sleep(2.0)
        ms.action("show_agents"); time.sleep(1.5); shot(ms,"09b-agents-detected"); esc(ms)
        ms.key("c",modifiers=["ctrl"]); time.sleep(0.4)
    print("done",tag)
