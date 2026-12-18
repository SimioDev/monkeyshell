from lib import *
from pages1 import save
def ask_panel(inner,h):
    return f'<div class="float" style="right:8px;top:44px;width:408px;height:{h}px;border-radius:12px;display:flex;flex-direction:column;overflow:hidden">{inner}</div>'
def ask_head(status):
    return f'''<div class="row g2" style="height:44px;padding:0 8px 0 14px;border-bottom:1px solid var(--line);flex:none"><span style="color:var(--accent)">{ic("sparkle")}</span><span class="sb" style="font-size:13.5px">Ask Claude</span>{status}<span class="grow"></span><span class="ibtn" style="width:26px;height:26px">{ic("x",14)}</span></div>'''
def p10_compose():
    ctx=f'''<div style="margin:12px 14px 0;border-radius:8px;box-shadow:inset 0 0 0 1px var(--line);background:var(--s1)"><div class="row g2" style="height:36px;padding:0 10px 0 12px"><span class="t3">{ic("terminal",14)}</span><span class="grow ell mono" style="font-size:12px">cargo build --release</span><span class="chip err">exit 101</span><span class="sw on" style="margin-left:4px"></span></div>
<div class="row g2 t3" style="height:28px;padding:0 12px;border-top:1px solid var(--line);font-size:12px">{ic("chev-r",12)}<span>Preview what will be sent</span><span class="grow"></span><span>534 characters</span></div></div>'''
    inp=f'''<div style="margin:12px 14px 0;border-radius:8px;background:var(--s1);box-shadow:inset 0 0 0 1px var(--accent);padding:10px 10px 8px 12px;height:92px;display:flex;flex-direction:column"><div class="grow" style="font-size:13.5px;line-height:19px">why did it fail<span class="caret"></span></div><div class="row g2"><span class="t3" style="font-size:12px">{kb("↵")} send &nbsp; {kb("Shift","↵")} new line</span><span class="grow"></span><span class="ibtn" style="width:28px;height:28px;background:var(--accent);color:var(--on-accent)">{ic("arrow-up",16)}</span></div></div>'''
    sug='<div class="row g2" style="margin:10px 14px 0;flex-wrap:wrap">'+''.join(f'<span class="chip line" style="height:24px;padding:0 10px;font-size:12px;border-radius:12px">{t}</span>' for t in ['Explain the error','Suggest the next command','Summarize'])+'</div>'
    inner=ask_head('<span class="t3" style="font-size:12px">sonnet-5-5</span>')+ctx+inp+sug+f'<div class="grow"></div><div class="row g2 t3" style="height:34px;padding:0 14px;border-top:1px solid var(--line);font-size:12px">{ic("info",13)}<span>Sent through your local <span class="mono" style="font-size:11.5px">claude</span> CLI. No tools, no file access.</span></div>'
    w=workspace(focus=0)+ask_panel(inner,372)+END
    save('10-ask-claude-compose',page('Ask Claude compose',w))
def p11_answer():
    code='''<div style="margin:10px 0;border-radius:8px;box-shadow:inset 0 0 0 1px var(--line);background:var(--s1);overflow:hidden"><div class="row g2 t3" style="height:26px;padding:0 6px 0 12px;font-size:11.5px;border-bottom:1px solid var(--line)"><span class="grow">bash</span><span class="row g1" style="gap:4px;color:var(--text2)">%s Copy</span><span style="width:6px"></span><span class="row g1" style="color:var(--text2)">%s Insert</span></div><div class="mono" style="padding:8px 12px;font-size:12.5px;line-height:19px"><span style="color:var(--ansi-yellow)">cargo</span> update -p wgpu</div></div>''' % (ic('copy',12),ic('return',12))
    ic_code=lambda t:f'<span class="mono" style="font-size:12px;background:var(--s3);padding:1px 5px;border-radius:4px">{t}</span>'
    ans=f'''<div style="padding:14px 16px 0;overflow:hidden;flex:1;min-height:0">
<div class="row g2 t3" style="font-size:12px;margin-bottom:10px">{ic("terminal",12)}<span>cargo build --release</span><span>·</span><span>“why did it fail”</span></div>
<div style="font-size:13.5px;line-height:21px"><p>The build fails because {ic_code("egui::Panel")} does not exist at the root of {ic_code("egui")} in version 0.37. The panel types moved into {ic_code("egui::containers")}.</p>
<p style="margin-top:10px"><span class="med">Fix:</span> import it from its new path, or update the pinned version if another crate still expects the old layout.</p>{code}
<p>If it still fails, check that <span class="mono" style="font-size:12px;background:var(--s3);padding:1px 5px;border-radius:4px">Cargo.toml</span> and the vendored <span class="mono" style="font-size:12px;background:var(--s3);padding:1px 5px;border-radius:4px">egui-wgpu</span> agree on the same major version.</p></div></div>'''
    foot=f'''<div class="row g2" style="height:44px;padding:0 10px 0 14px;border-top:1px solid var(--line);flex:none"><span class="t3" style="font-size:12px">4.2 s · $0.021 · 1% ctx</span><span class="grow"></span><span class="btn">{ic("copy",14)}Copy answer</span><span class="btn ghost">Ask again</span></div>'''
    inner=ask_head('<span class="chip ok" style="gap:5px"><span class="sd done" style="width:6px;height:6px"></span>Done</span><span class="t3" style="font-size:12px">sonnet-5-5</span>')+ans+foot
    w=workspace(focus=0)+ask_panel(inner,540)+END
    save('11-ask-claude-answer',page('Ask Claude answer',w))
def p12_thinking():
    pass
