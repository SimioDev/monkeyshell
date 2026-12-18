from tokens import THEMES, derive
ICONS={
'plus':'<path d="M8 3.5v9M3.5 8h9"/>',
'x':'<path d="M4 4l8 8M12 4l-8 8"/>',
'chev-r':'<path d="M6 3.5L10.5 8 6 12.5"/>',
'chev-u':'<path d="M3.5 10L8 5.5 12.5 10"/>',
'chev-d':'<path d="M3.5 6L8 10.5 12.5 6"/>',
'search':'<circle cx="7" cy="7" r="4.25"/><path d="M10.2 10.2l3.3 3.3"/>',
'split-v':'<rect x="2" y="3" width="12" height="10" rx="2"/><path d="M8 3v10"/>',
'split-h':'<rect x="2" y="3" width="12" height="10" rx="2"/><path d="M2 8h12"/>',
'copy':'<rect x="5.5" y="5.5" width="8" height="8" rx="1.75"/><path d="M10.5 5.5V4.25a1.75 1.75 0 0 0-1.75-1.75h-4.5A1.75 1.75 0 0 0 2.5 4.25v4.5c0 .97.78 1.75 1.75 1.75H5.5"/>',
'paste':'<rect x="3.5" y="3" width="9" height="10.5" rx="2"/><rect x="6" y="1.75" width="4" height="2.5" rx="1"/>',
'select':'<rect x="2.5" y="2.5" width="11" height="11" rx="2" stroke-dasharray="2.2 2.2"/>',
'trash':'<path d="M3 4.5h10M6.5 4.5V3h3v1.5M4.5 4.5l.6 8.5h5.8l.6-8.5"/>',
'branch':'<circle cx="5" cy="3.75" r="1.5"/><circle cx="5" cy="12.25" r="1.5"/><circle cx="11" cy="6.25" r="1.5"/><path d="M5 5.25v5.5M11 7.75c0 2-1.5 3-6 3.5"/>',
'sparkle':'<path d="M8 1.75c.45 3.4 1.9 4.85 5.25 5.25-3.35.4-4.8 1.85-5.25 5.25C7.55 8.85 6.1 7.4 2.75 7 6.1 6.6 7.55 5.15 8 1.75z"/><path d="M12.5 11.5v3M11 13h3" />',
'sliders':'<path d="M2.5 5h5.5M11 5h2.5M2.5 11h2.5M8 11h5.5"/><circle cx="9.5" cy="5" r="1.5"/><circle cx="6.5" cy="11" r="1.5"/>',
'terminal':'<rect x="1.75" y="2.75" width="12.5" height="10.5" rx="2"/><path d="M4.75 6.25L7 8l-2.25 1.75M8.5 10h2.75"/>',
'check':'<path d="M3.5 8.5l3 3 6-7"/>',
'file':'<path d="M4 2.5h5l3 3v8H4z"/><path d="M9 2.5v3h3"/>',
'pulse':'<path d="M1.75 8h3l1.5-4.5 3 9L11 8h3.25"/>',
'warn':'<path d="M8 2.5l6 10.5H2z"/><path d="M8 6.5v3M8 11.25v.01"/>',
'layout':'<rect x="2" y="3" width="12" height="10" rx="2"/><path d="M6 3v10M6 8h8"/>',
'plug':'<path d="M6 2v3.25M10 2v3.25M4.25 5.25h7.5V8a3.75 3.75 0 0 1-7.5 0zM8 11.75V14"/>',
'kbd':'<rect x="1.5" y="3.75" width="13" height="8.5" rx="2"/><path d="M4.5 6.75h.01M7 6.75h.01M9.5 6.75h.01M12 6.75h.01M5 9.5h6"/>',
'info':'<circle cx="8" cy="8" r="6"/><path d="M8 7.25v3.5M8 5.2v.01"/>',
'drop':'<path d="M8 2c2.6 3.1 4.1 4.9 4.1 7.1a4.1 4.1 0 0 1-8.2 0C3.9 6.9 5.4 5.1 8 2z"/>',
'user':'<circle cx="8" cy="5.5" r="2.75"/><path d="M2.75 13.5c.6-2.6 2.6-3.9 5.25-3.9s4.65 1.3 5.25 3.9"/>',
'refresh':'<path d="M13 8a5 5 0 1 1-1.5-3.55M13 2.75V5.5h-2.75"/>',
'arrow-up':'<path d="M8 13V3.5M4 7.25L8 3.25l4 4"/>',
'arrow-down':'<path d="M8 3v9.5M4 8.75l4 4 4-4"/>',
'return':'<path d="M13 3.5v4a1.5 1.5 0 0 1-1.5 1.5H3M5.75 6.25L3 9l2.75 2.75"/>',
'diff':'<path d="M4.5 2.5v6M1.5 5.5h6M9 11h6"/><rect x="2" y="2" width="0" height="0"/>',
'zoom':'<path d="M2.5 6V2.5H6M10 2.5h3.5V6M13.5 10v3.5H10M6 13.5H2.5V10"/>',
'broadcast':'<circle cx="8" cy="8" r="1.5"/><path d="M4.9 4.9a4.4 4.4 0 0 0 0 6.2M11.1 4.9a4.4 4.4 0 0 1 0 6.2M2.9 2.9a7.2 7.2 0 0 0 0 10.2M13.1 2.9a7.2 7.2 0 0 1 0 10.2"/>',
'rename':'<path d="M2.5 13.5h3L13 6l-3-3-7.5 7.5zM9 4l3 3"/>',
'folder':'<path d="M1.75 4.5a1.5 1.5 0 0 1 1.5-1.5h3l1.5 1.75h4.5a1.5 1.5 0 0 1 1.5 1.5V11.5a1.5 1.5 0 0 1-1.5 1.5H3.25a1.5 1.5 0 0 1-1.5-1.5z"/>',
'worktree':'<circle cx="4.5" cy="3.75" r="1.5"/><circle cx="4.5" cy="12.25" r="1.5"/><path d="M4.5 5.25v5.5M8.5 8.5h5M11 6v5"/>',
'upload':'<path d="M8 10.5V2.75M4.75 5.75L8 2.5l3.25 3.25M2.5 10.5v2a1 1 0 0 0 1 1h9a1 1 0 0 0 1-1v-2"/>',
'tab':'<path d="M2 12.5v-8a1.5 1.5 0 0 1 1.5-1.5h3.25l1 1.5h4.75a1.5 1.5 0 0 1 1.5 1.5v6.5a1.5 1.5 0 0 1-1.5 1.5h-9A1.5 1.5 0 0 1 2 12.5z" />',
'bell':'<path d="M4 11.5V7a4 4 0 0 1 8 0v4.5l1 1H3zM6.5 14.25h3"/>',
}
def ic(name,size=16,cls=''):
    return f'<svg class="ic {cls}" width="{size}" height="{size}" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round">{ICONS[name]}</svg>'

def theme_css():
    out=''
    for n in THEMES:
        d=derive(n); t=THEMES[n]
        sel=':root' if n=='dark' else f':root[data-theme="{n}"]'
        v=''.join(f'--{k.replace("_","-")}:{val};' for k,val in d.items() if isinstance(val,str) and val.startswith('#'))
        v+=''.join(f'--ansi-{k}:{val};' for k,val in t['ansi'].items())
        v+=f'--shadow-a:{".34" if d["dark"] else ".14"};--scrim:{".46" if d["dark"] else ".30"};'
        out+=f'{sel}{{{v}}}\n'
    return out

BASE_CSS = theme_css()+r'''
*{box-sizing:border-box;margin:0;padding:0}
html,body{width:1280px;height:800px;overflow:hidden;background:#111}
body{font-family:'Ubuntu Sans','Noto Sans',sans-serif;font-size:13px;line-height:18px;color:var(--text1);-webkit-font-smoothing:antialiased;font-feature-settings:"tnum" 1}
.win{position:relative;width:1280px;height:800px;background:var(--bg);overflow:hidden}
.mono,.t{font-family:'JetBrainsMono Nerd Font Mono','JetBrains Mono',monospace}
.ic{flex:none;display:block}
/* terminal */
.term{position:absolute;overflow:hidden;font-family:'JetBrainsMono Nerd Font Mono',monospace;font-size:13px;line-height:16.25px;color:var(--text1);white-space:pre;padding:6px 8px}
.term .g{color:var(--ansi-green)}.term .r{color:var(--ansi-red)}.term .y{color:var(--ansi-yellow)}.term .b{color:var(--ansi-blue)}.term .p{color:var(--ansi-purple)}.term .c{color:var(--ansi-cyan)}.term .d{color:var(--text3)}.term .w{font-weight:700}
.cur{display:inline-block;width:7.8px;height:14px;background:var(--text1);vertical-align:-2px}
.hl{background:color-mix(in srgb,var(--accent) 34%,transparent);color:inherit;border-radius:2px}
.hla{background:var(--accent);color:var(--on-accent);border-radius:2px}
/* tab bar */
.tb{position:absolute;left:0;top:0;right:0;height:36px;background:var(--s1);border-bottom:1px solid var(--line);display:flex;align-items:flex-end;padding:0 8px;gap:2px}
.tab{position:relative;height:30px;min-width:120px;max-width:220px;padding:0 8px 0 12px;display:flex;align-items:center;gap:8px;border-radius:8px 8px 0 0;color:var(--text2);font-size:13px;white-space:nowrap}
.tab .lbl{flex:1;overflow:hidden;text-overflow:ellipsis}
.tab.on{height:32px;background:var(--bg);color:var(--text1);font-weight:500;box-shadow:0 0 0 1px var(--line);clip-path:inset(-1px -1px 0 -1px)}
.tab.on::after{content:"";position:absolute;left:0;right:0;bottom:-1px;height:2px;background:var(--bg)}
.tab.hov{background:var(--s3);color:var(--text1)}
.tab .x{width:18px;height:18px;border-radius:5px;display:grid;place-items:center;color:var(--text3);opacity:0}
.tab.on .x,.tab.hov .x{opacity:1}
.tab .x:hover{background:var(--s4);color:var(--text1)}
.sd{width:7px;height:7px;border-radius:50%;flex:none}
.sd.work{background:var(--info);box-shadow:0 0 0 3px color-mix(in srgb,var(--info) 25%,transparent)}.sd.blocked{background:var(--warning)}.sd.done{background:var(--success)}.sd.idle{background:var(--text3)}.sd.err{background:var(--danger)}
.ibtn{width:28px;height:28px;border-radius:6px;display:grid;place-items:center;color:var(--text2);position:relative}
.ibtn.hov{background:var(--s3);color:var(--text1)}
.ibtn .bd{position:absolute;right:2px;top:2px;min-width:14px;height:14px;border-radius:7px;background:var(--warning);color:#000;font-size:10px;line-height:14px;text-align:center;font-weight:600;padding:0 3px}
.tbr{margin-left:auto;display:flex;gap:2px;align-self:center;padding-bottom:0}
.tbnew{align-self:center;margin-left:2px}
/* panes */
.pane{position:absolute;overflow:hidden}
.pt{position:absolute;left:0;right:0;top:0;height:24px;display:flex;align-items:center;gap:8px;padding:0 6px 0 10px;font-size:12px;color:var(--text3);border-bottom:1px solid var(--line);background:var(--bg)}
.pt .ttl{overflow:hidden;text-overflow:ellipsis;white-space:nowrap;flex:1}
.pt.foc{color:var(--text1)}
.pt.foc::after{content:"";position:absolute;left:0;right:0;bottom:-1px;height:2px;background:var(--accent)}
.chip{display:inline-flex;align-items:center;gap:4px;height:18px;padding:0 6px;border-radius:5px;font-size:11.5px;color:var(--text2);background:var(--s3)}
.chip.line{background:transparent;box-shadow:inset 0 0 0 1px var(--line2)}
.chip.warn{color:var(--warning);background:color-mix(in srgb,var(--warning) 16%,transparent)}
.chip.err{color:var(--danger);background:color-mix(in srgb,var(--danger) 16%,transparent)}
.chip.ok{color:var(--success);background:color-mix(in srgb,var(--success) 16%,transparent)}
.chip.info{color:var(--info);background:color-mix(in srgb,var(--info) 16%,transparent)}
.pt .x{width:18px;height:18px;border-radius:5px;display:grid;place-items:center;color:var(--text3)}
.div{position:absolute;background:var(--line)}
/* overlays */
.scrim{position:absolute;inset:0;background:rgba(0,0,0,var(--scrim))}
.float{position:absolute;background:var(--s2);border-radius:12px;box-shadow:0 0 0 1px var(--line2),0 1px 2px rgba(0,0,0,var(--shadow-a)),0 12px 32px rgba(0,0,0,var(--shadow-a)),0 2px 8px rgba(0,0,0,calc(var(--shadow-a)*.6))}
.float.pop{border-radius:10px;box-shadow:0 0 0 1px var(--line2),0 8px 24px rgba(0,0,0,var(--shadow-a))}
.hair{height:1px;background:var(--line);margin:4px 0}
.kb{display:inline-flex;gap:3px;align-items:center}
.kc{min-width:20px;height:20px;padding:0 5px;border-radius:5px;background:var(--s3);box-shadow:inset 0 -1px 0 var(--line2);font-size:11px;line-height:20px;text-align:center;color:var(--text2);font-weight:500}
.kt{font-size:12px;color:var(--text3);letter-spacing:.01em}
/* menu */
.menu{padding:4px;width:272px}
.mi{height:28px;border-radius:6px;display:flex;align-items:center;gap:10px;padding:0 8px;color:var(--text1)}
.mi .ic{color:var(--text2)}
.mi .kt{margin-left:auto}
.mi.hov{background:var(--s3)}
.mi.dis{color:var(--text3)}.mi.dis .ic{color:var(--text3)}
.mi.dng:hover,.mi.dng.hov{background:color-mix(in srgb,var(--danger) 14%,transparent);color:var(--danger)}
.mi.dng.hov .ic{color:var(--danger)}
.mi .ic.acc{color:var(--accent)}
/* inputs, buttons */
.btn{white-space:nowrap;height:28px;padding:0 12px;border-radius:6px;display:inline-flex;align-items:center;gap:6px;font-size:13px;font-weight:500;background:var(--s3);color:var(--text1);box-shadow:inset 0 0 0 1px var(--line2)}
.btn.pri{background:var(--accent);color:var(--on-accent);box-shadow:none}
.btn.dng{background:var(--danger-fill);color:#fff;box-shadow:none}
.btn.ghost{background:transparent;box-shadow:none;color:var(--text2)}
.btn.dis{opacity:.45}
.btn.lg{height:32px;padding:0 14px}
.btn.focus,.inp.focus{outline:2px solid var(--accent);outline-offset:1px}
.inp{height:32px;border-radius:6px;background:var(--bg);box-shadow:inset 0 0 0 1px var(--line2);display:flex;align-items:center;gap:8px;padding:0 10px;color:var(--text1)}
.float .inp{background:var(--s1)}
.inp .ph{color:var(--text3)}
.inp.focus{box-shadow:inset 0 0 0 1px var(--accent)}
.inp.err{box-shadow:inset 0 0 0 1px var(--danger)}
.sel{background:var(--accent);color:var(--on-accent);border-radius:2px;padding:0 1px}
.caret{display:inline-block;width:1.5px;height:15px;background:var(--text1);vertical-align:-3px;margin-left:1px}
.sw{width:30px;height:18px;border-radius:9px;background:var(--s4);box-shadow:inset 0 0 0 1px var(--line3);position:relative;flex:none}
.sw::after{content:"";position:absolute;left:2px;top:2px;width:14px;height:14px;border-radius:50%;background:var(--text2)}
.sw.on{background:var(--accent);box-shadow:none}.sw.on::after{left:14px;background:var(--on-accent)}
.cb{width:16px;height:16px;border-radius:4px;box-shadow:inset 0 0 0 1.5px var(--line3);display:grid;place-items:center;flex:none;color:var(--on-accent)}
.cb.on{background:var(--accent);box-shadow:none}
.section-l{font-size:11.5px;font-weight:600;letter-spacing:.05em;text-transform:uppercase;color:var(--text3)}
.sub{color:var(--text2);font-size:12.5px;line-height:17px}
.t3{color:var(--text3)}.t2{color:var(--text2)}.med{font-weight:500}.sb{font-weight:600}
.row{display:flex;align-items:center}
.g1{gap:4px}.g2{gap:8px}.g3{gap:12px}.g4{gap:16px}
.grow{flex:1;min-width:0}
.ell{overflow:hidden;text-overflow:ellipsis;white-space:nowrap}
.toast{width:340px;padding:12px 12px 12px 14px;display:flex;gap:10px;align-items:flex-start;border-radius:10px;position:absolute}
'''
def page(title,body,css='',theme_js=True):
    js='<script>(function(){var h=location.hash.slice(1);if(h)document.documentElement.setAttribute("data-theme",h)})()</script>'
    return f'<!DOCTYPE html><html lang="en"><head><meta charset="utf-8"><title>{title}</title><style>{BASE_CSS}{css}</style>{js}</head><body>{body}</body></html>'

def kb(*keys): return '<span class="kb">'+''.join(f'<span class="kc">{k}</span>' for k in keys)+'</span>'
def kt(text): return f'<span class="kt">{text}</span>'

PROMPT='<span class="g w">~/monkeyshell</span> <span class="d">on</span> <span class="p"> main</span> <span class="y">!2</span> <span class="b">?1</span>\n<span class="g">❯</span> '
def tab(label,on=False,dot=None,hov=False):
    cls='tab'+(' on' if on else '')+(' hov' if hov else '')
    d=f'<span class="sd {dot}"></span>' if dot else ''
    return f'<div class="{cls}">{d}<span class="lbl">{label}</span><span class="x">{ic("x",12)}</span></div>'
def tabbar(tabs,right=True,badge=True):
    r=''
    if right:
        r=f'<div class="tbr"><div class="ibtn">{ic("pulse")}{"<span class=bd>1</span>" if badge else ""}</div><div class="ibtn">{ic("diff") if False else ic("file")}</div><div class="ibtn">{ic("sparkle")}</div><div class="ibtn">{ic("sliders")}</div></div>'
    return f'<div class="tb">{"".join(tabs)}<div class="ibtn tbnew">{ic("plus")}</div>{r}</div>'
def ptitle(text,focused=False,branch='main',x=True):
    b=f'<span class="chip">{ic("branch",12)}{branch}<span class="d" style="color:var(--warning)">&nbsp;!2</span></span>' if branch else ''
    return f'<div class="pt{" foc" if focused else ""}"><span class="ttl">{text}</span>{b}<span class="x">{ic("x",12)}</span></div>'

LEFT='''<span class="g w">~/monkeyshell</span> <span class="d">on</span> <span class="p"> main</span> <span class="y">!2</span> <span class="b">?1</span>
<span class="g">❯</span> <span class="y">cargo</span> test -p monkeyshell_config
<span class="g w">   Compiling</span> monkeyshell_config v0.5.1
<span class="g w">    Finished</span> `test` profile [unoptimized + debuginfo] in 2.41s
<span class="g w">     Running</span> unittests src/lib.rs

running 48 tests
test claude_defaults_to_no_model_and_visible_usage ... <span class="g">ok</span>
test a_missing_claude_table_loads_the_defaults ... <span class="g">ok</span>
test broken_claude_values_fall_back_without_panicking ... <span class="g">ok</span>
test claude_settings_round_trip_through_save_and_load ... <span class="g">ok</span>

test result: <span class="g">ok</span>. 48 passed; 0 failed; 0 ignored

<span class="g w">~/monkeyshell</span> <span class="d">on</span> <span class="p"> main</span> <span class="y">!2</span> <span class="b">?1</span>
<span class="g">❯</span> <span class="y">cargo</span> build --release
<span class="r w">error[E0432]</span>: unresolved import `egui::Panel`
  <span class="b">--&gt;</span> monkeyshell/src/app.rs:1024:21
   <span class="b">|</span>
<span class="b">1024</span> <span class="b">|</span>     use egui::Panel;
   <span class="b">|</span>                <span class="r">^^^^^</span> <span class="r">no `Panel` in the root</span>

<span class="g w">~/monkeyshell</span> <span class="d">on</span> <span class="p"> main</span> <span class="y">!2</span> <span class="b">?1</span>
<span class="r">❯</span> <span class="cur"></span>'''
RTOP='''<span class="g w">~/monkeyshell</span> <span class="d">on</span> <span class="p"> main</span> <span class="y">!2</span> <span class="b">?1</span>
<span class="g">❯</span> <span class="y">git</span> log --oneline -8
<span class="y">43c8787</span> <span class="c">(HEAD -&gt; main)</span> Release 0.5.1
<span class="y">5ab648f</span> Navigate to the adjacent pane on the pressed side
<span class="y">7405787</span> Release 0.5.0
<span class="y">a12d9e0</span> Add saved layouts and the agents overview
<span class="y">f09c3b2</span> Detect agent status from OSC 133 marks
<span class="y">3e77a41</span> Keep the focused pane visible when zooming
<span class="y">91bd0c4</span> Throttle redraws while the window is hidden
<span class="y">0c2fa83</span> Fix selection across wrapped lines

<span class="g w">~/monkeyshell</span> <span class="d">on</span> <span class="p"> main</span> <span class="y">!2</span> <span class="b">?1</span>
<span class="g">❯</span> <span class="cur"></span>'''
RBOT='''<span class="g w">~/monkeyshell</span> <span class="d">on</span> <span class="p"> main</span> <span class="y">!2</span> <span class="b">?1</span>
<span class="g">❯</span> <span class="y">git</span> status -s
<span class="y"> M</span> monkeyshell/src/app.rs
<span class="y"> M</span> monkeyshell_renderer/src/lib.rs
<span class="r"> D</span> README.md
<span class="b">??</span> docs/design/

<span class="g w">~/monkeyshell</span> <span class="d">on</span> <span class="p"> main</span> <span class="y">!2</span> <span class="b">?1</span>
<span class="g">❯</span> <span class="cur"></span>'''
def workspace(focus=2,tabs=None,left=LEFT,rtop=RTOP,rbot=RBOT,dim=False,tabs_right=True,titles=('monkeyshell — cargo','git log','git status')):
    tabs=tabs or [tab('monkeyshell',True,dot='blocked'),tab('api-server',dot='work'),tab('logs · prod',hov=False)]
    f=[focus==0,focus==1,focus==2]
    o=f'<div class="win">{tabbar(tabs,tabs_right)}'
    o+=f'<div class="pane" style="left:0;top:36px;width:640px;height:764px">{ptitle(titles[0],f[0])}<div class="term" style="left:0;top:24px;right:0;bottom:0">{left}</div></div>'
    o+=f'<div class="pane" style="left:641px;top:36px;width:639px;height:382px">{ptitle(titles[1],f[1])}<div class="term" style="left:0;top:24px;right:0;bottom:0">{rtop}</div></div>'
    o+=f'<div class="pane" style="left:641px;top:419px;width:639px;height:381px">{ptitle(titles[2],f[2])}<div class="term" style="left:0;top:24px;right:0;bottom:0">{rbot}</div></div>'
    o+='<div class="div" style="left:640px;top:36px;width:1px;height:764px"></div><div class="div" style="left:641px;top:418px;width:639px;height:1px"></div>'
    return o
END='</div>'
