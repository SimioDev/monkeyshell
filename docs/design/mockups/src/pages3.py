from lib import *
from pages1 import save
def modal(inner,w=1040,h=680,r=14):
    return f'<div class="scrim"></div><div class="float" style="left:{(1280-w)//2}px;top:{(800-h)//2}px;width:{w}px;height:{h}px;border-radius:{r}px;overflow:hidden;display:flex;flex-direction:column">{inner}</div>'
def p08_changes():
    files=[('M','var(--warning)','app.rs','monkeyshell/src','+12','−3',True),('M','var(--warning)','lib.rs','monkeyshell_renderer/src','+4','−4',False),('D','var(--danger)','README.md','','','−1',False),('?','var(--text3)','design/','docs','','',False)]
    rows=''
    for st,col,name,d,a,r,sel in files:
        rows+=f'''<div class="row g2" style="height:36px;padding:0 10px;margin:0 6px;border-radius:7px;{"background:var(--accent-soft)" if sel else ""}"><span class="mono" style="width:18px;height:18px;border-radius:4px;display:grid;place-items:center;font-size:11px;font-weight:600;color:{col};background:color-mix(in srgb,{col} 15%,transparent)">{st}</span>
<span class="grow ell"><span class="med">{name}</span> <span class="t3" style="font-size:12px">{d}</span></span><span style="font-size:12px;color:var(--success)">{a}</span><span style="font-size:12px;color:var(--danger)">{r}</span></div>'''
    diff=[('h','@@ -1019,7 +1019,11 @@ impl App {'),('c',1019,1019,'                .collapsible(false)'),('c',1020,1020,'                .resizable(false)'),('d',1021,'','                .default_size([560.0, 420.0])'),('a','',1021,'                .anchor(Align2::CENTER_CENTER, vec2(0.0, 0.0))'),('a','',1022,'                .fixed_size(vec2(760.0, 560.0))'),('c',1022,1023,'                .show(ctx, |ui| {'),('c',1023,1024,'                    egui::Panel::left("preferences_nav")'),('d',1024,'','                        .exact_size(140.0)'),('a','',1025,'                        .exact_size(208.0)'),('c',1025,1026,'                        .show(ui, |ui| {'),('h','@@ -1040,6 +1044,9 @@ fn section_heading('),('c',1040,1044,'    ui.heading(label);'),('a','',1045,'    ui.add_space(token::SPACE_2);'),('c',1041,1046,'}')]
    d=''
    for it in diff:
        k=it[0]
        if k=='h': d+=f'<div class="row" style="height:24px;padding:0 12px;background:var(--s1);color:var(--text3);font-size:12px;margin:6px 0 2px">{it[1]}</div>'; continue
        o,n,txt=it[1],it[2],it[3]
        bg={'a':'color-mix(in srgb,var(--success) 13%,transparent)','d':'color-mix(in srgb,var(--danger) 13%,transparent)','c':'transparent'}[k]
        mk={'a':'<span style="color:var(--success)">+</span>','d':'<span style="color:var(--danger)">−</span>','c':' '}[k]
        d+=f'<div class="row mono" style="height:20px;background:{bg};font-size:12px;white-space:pre"><span class="t3" style="width:44px;text-align:right;padding-right:8px;font-size:11px">{o}</span><span class="t3" style="width:44px;text-align:right;padding-right:10px;font-size:11px">{n}</span><span style="width:16px">{mk}</span><span>{txt.replace("<","&lt;")}</span></div>'
    inner=f'''<div class="row g3" style="height:52px;padding:0 12px 0 18px;border-bottom:1px solid var(--line)"><span class="t2">{ic("file")}</span><span style="font-size:15px;font-weight:600">Changes</span><span class="chip">{ic("branch",12)}main</span><span class="t3" style="font-size:12.5px">4 files · <span style="color:var(--success)">+16</span> <span style="color:var(--danger)">−8</span></span><span class="grow"></span><span class="btn ghost" style="gap:8px">{ic("refresh",14)}Refresh {kb("R")}</span><span class="ibtn">{ic("x")}</span></div>
<div class="row" style="flex:1;min-height:0;align-items:stretch"><div style="width:300px;border-right:1px solid var(--line);padding-top:8px;background:var(--s1)">{rows}</div>
<div style="flex:1;min-width:0;display:flex;flex-direction:column"><div class="row g3" style="height:40px;padding:0 16px;border-bottom:1px solid var(--line)"><span class="med">monkeyshell/src/app.rs</span><span class="chip ok">+12</span><span class="chip err">−3</span><span class="grow"></span><span class="t3" style="font-size:12px">Unified diff</span></div><div style="flex:1;overflow:hidden;padding-top:4px">{d}</div></div></div>
<div class="row g4" style="height:34px;padding:0 18px;border-top:1px solid var(--line);background:var(--s1)"><span class="row g1 sub">{kb("↑","↓")}<span class="t3">files</span></span><span class="row g1 sub">{kb("Tab")}<span class="t3">switch pane</span></span><span class="row g1 sub">{kb("Esc")}<span class="t3">close</span></span></div>'''
    w=workspace(focus=2)+modal(inner)+END
    save('08-changes',page('Changes',w))
def p09_agents():
    def row(st,label,agent,title,cwd,br,sel=False,chipcls='warn'):
        return f'''<div class="row g3" style="height:52px;padding:0 14px;margin:0 8px;border-radius:9px;{"background:var(--accent-soft)" if sel else ""}"><span class="sd {st}" style="margin:0 2px"></span>
<div class="grow"><div class="row g2"><span class="med ell">{title}</span><span class="chip">{agent}</span></div><div class="mono t3 ell" style="font-size:11.5px;margin-top:2px">{cwd}</div></div>
<span class="chip">{ic("branch",12)}{br}</span><span class="chip {chipcls}" style="width:92px;justify-content:center">{label}</span><span style="width:48px;text-align:right">{kb("↵") if sel else ""}</span></div>'''
    sec=lambda t,n: f'<div class="row g2 section-l" style="padding:14px 22px 6px">{t}<span class="t3" style="font-weight:500;letter-spacing:0">{n}</span></div>'
    body=sec('Needs you','1')+row('blocked','Needs input','Claude Code','monkeyshell — refactor prefs','~/Desktop/Projects/personal/monkeyshell','main',True,'warn')
    body+=sec('Working','2')+row('work','Working','Claude Code','api-server — fix pagination','~/work/api-server','fix/pagination',False,'info')+row('work','Working','Codex','docs — rewrite install guide','~/work/docs','main',False,'info')
    body+=sec('Idle','3')+row('idle','Idle','Claude Code','logs · prod','~/work/infra','main',False,'')+row('done','Done','Claude Code','tests — flaky suite','~/work/api-server','fix/flaky',False,'ok')
    inner=f'''<div class="row g3" style="height:52px;padding:0 12px 0 22px;border-bottom:1px solid var(--line)"><span class="t2">{ic("pulse")}</span><span style="font-size:15px;font-weight:600">Agents</span><span class="chip warn">1 needs you</span><span class="chip info">2 working</span><span class="chip">3 idle</span><span class="grow"></span><span class="ibtn">{ic("x")}</span></div>
<div style="flex:1;overflow:hidden;padding-bottom:8px">{body}</div>
<div class="row g4" style="height:34px;padding:0 22px;border-top:1px solid var(--line);background:var(--s1)"><span class="row g1 sub">{kb("↑","↓")}<span class="t3">select</span></span><span class="row g1 sub">{kb("↵")}<span class="t3">jump to pane</span></span><span class="row g1 sub">{kb("Esc")}<span class="t3">close</span></span></div>'''
    w=workspace(focus=2)+modal(inner,w=880,h=560)+END
    save('09-agents',page('Agents',w))
