"""Usage: [BIN=path] [OUT=dir] [LANGUAGE_CODE=en|es] python3 capture.py WIDTH HEIGHT [states]. Builds its own fake claude and demo git repo in a temp dir; see docs/ui-testing.md for the harness."""
import os
import sys, json, time, os, shutil
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)),"..","..","..","tools"))
from msui import MonkeyShell
R=os.path.abspath(os.path.join(os.path.dirname(__file__),"..","..",".."))
import tempfile
S=tempfile.mkdtemp(prefix="mscap-")
os.makedirs(S+"/bin",exist_ok=True); os.makedirs(S+"/agentbin",exist_ok=True); os.makedirs(S+"/demo",exist_ok=True)
OUT=os.environ.get("OUT",S+"/raw")
os.makedirs(OUT, exist_ok=True)
BIN=os.environ.get("BIN",R+"/target/release/monkeyshell")
FAKE_CLAUDE = r"""#!/bin/sh
sleep 1.5
printf '%s\n' '{"type":"stream_event","event":{"type":"content_block_delta","delta":{"type":"text_delta","text":"The build failed because the manifest is missing. "}}}'
sleep 3
printf '%s\n' '{"type":"stream_event","event":{"type":"content_block_delta","delta":{"type":"text_delta","text":"Run `cargo init` first:\n\n```bash\ncargo init --bin demo\n```\n\nThen build again."}}}'
sleep 2
printf '%s\n' '{"type":"result","subtype":"success","is_error":false,"result":"The build failed because the manifest is missing. Run `cargo init` first:\n\n```bash\ncargo init --bin demo\n```\n\nThen build again.","duration_ms":4200,"total_cost_usd":0.021,"usage":{"input_tokens":1800,"output_tokens":240},"modelUsage":{"claude-sonnet-5-5":{"contextWindow":200000}}}'
"""
with open(S+"/bin/claude","w") as f: f.write(FAKE_CLAUDE)
os.chmod(S+"/bin/claude",0o755)
with open(S+"/agentbin/claude","w") as f: f.write("#!/bin/sh\nexec -a claude sleep \"$1\"\n")
os.chmod(S+"/agentbin/claude",0o755)
import subprocess
def sh(*a): subprocess.run(a,cwd=S+"/demo",check=True,stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL)
sh("git","init","-q","-b","main"); sh("git","config","user.email","demo@example.com"); sh("git","config","user.name","Demo")
open(S+"/demo/main.py","w").write("print('hello')\n# demo\n"); open(S+"/demo/notes.txt","w").write("one\ntwo\nthree\n"); open(S+"/demo/old.txt","w").write("gone\n")
sh("git","add","."); sh("git","commit","-q","-m","initial")
open(S+"/demo/main.py","w").write("print('hello, world')\nprint('changed')\n"); open(S+"/demo/notes.txt","w").write("one\nTWO\nthree\nfour\n"); os.remove(S+"/demo/old.txt"); open(S+"/demo/new.txt","w").write("fresh\n")
W,H = int(sys.argv[1]), int(sys.argv[2])
tag=f"{W}x{H}"
only = sys.argv[3].split(",") if len(sys.argv)>3 else None
def want(n): return only is None or n in only
def shot(ms,name):
    ms.sync(); time.sleep(0.4); ms.sync()
    ms.screenshot(f"{OUT}/{name}-{tag}.png")
def esc(ms):
    ms.key("Escape"); ms.sync(); time.sleep(0.25)
LANGUAGE=os.environ.get("LANGUAGE_CODE","")
cfg="[terminal]\nconfirm_close_running = true\n[claude]\nconfirm_before_send = true\nshow_usage = true\n"
if LANGUAGE: cfg+=f"[ui]\nlanguage = \"{LANGUAGE}\"\n"
env={"MONKEYSHELL_CLAUDE_BIN":os.environ.get("CB",S+"/bin/claude"),"PATH":S+"/agentbin:"+os.environ["PATH"]}
wd=S+"/wd"; shutil.rmtree(wd,ignore_errors=True); os.makedirs(wd+"/plugins")
for p in ("explain-with-claude","copy-as-markdown"): shutil.copytree(f"{R}/examples/plugins/{p}", f"{wd}/plugins/{p}")
with MonkeyShell(binary=BIN, headless=True, headless_size="1600x1000", size=(W,H), config_text=cfg, env=env, workdir=wd) as ms:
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
            NX=int(os.environ.get("NX","70")); NY=int(os.environ.get("NAVY0","80"))+int(os.environ.get("NAVDY","37"))*k; ms.move(NX,NY); ms.sync(); ms.move(NX+.5,NY+1); ms.sync(); ms.click(NX,NY)
            time.sleep(0.4); shot(ms,f"{20+k}-prefs-{n}")
        esc(ms)
    if want("agentsrun"):
        ms.action("new_tab"); ms.sync(); time.sleep(0.5)
        ty(f"cd {S}/demo && clear && claude 600\n"); time.sleep(2.0)
        ms.action("show_agents"); time.sleep(1.5); shot(ms,"09b-agents-detected"); esc(ms)
        ms.key("c",modifiers=["ctrl"]); time.sleep(0.4)
    print("done",tag)
if want("toasts"):
    with MonkeyShell(binary=BIN, headless=True, headless_size="1600x1000", size=(W,H), config_text="[ui\nbroken = \n", env={**env, "LANG": "es_ES.UTF-8" if LANGUAGE == "es" else "en_US.UTF-8", "LC_ALL": "", "LANGUAGE": ""}, workdir=wd) as ms:
        time.sleep(1.0); shot(ms,"16-toast-config-problem")
print("out",OUT)
if not OUT.startswith(S): shutil.rmtree(S,ignore_errors=True)
