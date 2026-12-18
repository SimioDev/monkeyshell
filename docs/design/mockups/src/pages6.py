from lib import *
from tokens import THEMES,derive
from pages1 import save
SHEET_CSS='html,body{height:auto!important;overflow:visible!important}html{background:var(--bg)}body{background:var(--bg)}.sheet{width:1280px;padding:40px 48px;background:var(--bg)}h2{font-size:12px;font-weight:600;letter-spacing:.06em;text-transform:uppercase;color:var(--text3);margin:30px 0 12px}.sw2{height:56px;border-radius:8px;box-shadow:inset 0 0 0 1px rgba(128,128,128,.25);padding:6px 8px;font-size:11px;display:flex;flex-direction:column;justify-content:flex-end;line-height:13px}'
def p15_tokens():
    keys=[('bg','background'),('s1','surface 1'),('s2','surface 2'),('s3','hover'),('s4','pressed'),('line','line'),('line2','line strong'),('line3','control edge'),('text1','text 1'),('text2','text 2'),('text3','text 3'),('accent','accent'),('accent_soft','accent soft'),('danger','danger'),('success','success'),('warning','warning')]
    rows=''
    for n in THEMES:
        d=derive(n); r=d['_ratios']
        label={'dark':'Default theme (#282c34, accent #5e9eff)','light':'Light theme (#fafafa, accent #0969da)','owner':'Owner theme (#000000, focus #cc0000 collides, UI accent falls back to ANSI blue)'}[n]
        sws=''
        for k,name in keys:
            bg=d[k]; 
            from tokens import h2r,cr,lum
            fgc='#fff' if lum(h2r(bg))<0.3 else '#000'
            extra={'text1':f"{r['text1']:.1f}:1",'text2':f"{r['text2']:.1f}:1",'text3':f"{r['text3']:.1f}:1",'accent':f"{r['acc_ui']:.1f}:1",'danger':f"{r['danger']:.1f}:1",'line3':f"{r['line3']:.1f}:1"}.get(k,'')
            sws+=f'<div class="sw2" style="background:{bg};color:{fgc}"><span style="font-weight:600">{name}</span><span style="opacity:.85">{bg} {extra}</span></div>'
        rows+=f'<h2>{label}</h2><div style="display:grid;grid-template-columns:repeat(8,1fr);gap:8px">{sws}</div>'
    type_=''.join(f'<div class="row g4" style="height:{lh+10}px;border-bottom:1px solid var(--line)"><span class="t3" style="width:110px;font-size:12px">{n}</span><span class="t3 mono" style="width:120px;font-size:11.5px">{sz}/{lh} · {w}</span><span style="font-size:{sz}px;font-weight:{w};line-height:{lh}px">Split right, then ask Claude about the build</span></div>' for n,sz,lh,w in [('Display',20,26,600),('Title',15,20,600),('Heading',13.5,20,500),('Body',13,18,400),('Small',12.5,17,400),('Caption',12,16,400),('Micro (keycaps)',11,14,500),('Terminal mono',13,16.25,400)])
    sp=''.join(f'<div class="row g2"><span class="t3 mono" style="width:60px;font-size:11.5px">{n} · {v}</span><span style="height:10px;width:{v*4}px;background:var(--accent);border-radius:2px"></span></div>' for n,v in [('s1',4),('s2',8),('s3',12),('s4',16),('s5',24),('s6',32)])
    rad=''.join(f'<div style="text-align:center"><div style="width:56px;height:56px;background:var(--s3);box-shadow:inset 0 0 0 1px var(--line2);border-radius:{v}px"></div><div class="t3" style="font-size:11.5px;margin-top:4px">{n} {v}</div></div>' for n,v in [('chip',4),('control',6),('popover',10),('dialog',14)])
    el=f'''<div class="row g4"><div class="float pop" style="position:relative;width:150px;height:64px;padding:10px"><div class="med">e1 popover</div><div class="sub">border + 8/24 shadow</div></div><div class="float" style="position:relative;width:150px;height:64px;padding:10px"><div class="med">e2 dialog</div><div class="sub">scrim + 12/32 shadow</div></div></div>'''
    body=f'<div class="sheet"><div style="font-size:22px;font-weight:600">Design tokens</div><div class="sub" style="margin-top:4px;font-size:13px">Every value below is computed from the terminal theme. Ratios are WCAG contrast against surface 2 (text and accent) as measured by the derivation script.</div>{rows}<div style="display:grid;grid-template-columns:1.5fr 1fr;gap:48px"><div><h2>Type scale (Ubuntu Sans, static Regular 400, Medium 500, SemiBold 600)</h2>{type_}</div><div><h2>Spacing (4 px grid)</h2><div style="display:flex;flex-direction:column;gap:6px">{sp}</div><h2>Radius</h2><div class="row g4">{rad}</div><h2>Elevation</h2>{el}</div></div></div>'
    save('15-design-tokens',page('Design tokens',body,SHEET_CSS))
def p16_components():
    btns=f'<div class="row g3"><span class="btn pri lg">Primary</span><span class="btn lg">Secondary</span><span class="btn ghost lg">Ghost</span><span class="btn dng lg">Danger</span><span class="btn lg dis">Disabled</span><span class="btn lg focus">Focus ring</span></div>'
    inps=f'<div class="row g3"><div class="inp" style="width:200px"><span class="ph">Default</span></div><div class="inp focus" style="width:200px"><span>Focused</span><span class="caret"></span></div><div class="inp err" style="width:200px"><span>Invalid</span></div><div class="inp" style="width:200px;opacity:.5"><span class="ph">Disabled</span></div></div>'
    ctl=f'<div class="row g4"><span class="sw"></span><span class="sw on"></span><span class="row g2"><span class="cb"></span>Off</span><span class="row g2"><span class="cb on">{ic("check",12)}</span>On</span><span class="kb"><span class="kc">Ctrl</span><span class="kc">Shift</span><span class="kc">P</span></span><span class="chip">neutral</span><span class="chip ok">ok</span><span class="chip warn">warning</span><span class="chip err">error</span><span class="chip info">info</span></div>'
    mi=lambda cls,t,i:f'<div class="mi {cls}" style="width:220px">{ic(i)}<span>{t}</span></div>'
    menu=f'<div class="row g3" style="align-items:flex-start"><div class="float pop" style="position:relative;padding:4px">{mi("","Default","paste")}{mi("hov","Hover or keyboard focus","paste")}{mi("dis","Disabled","paste")}{mi("dng hov","Danger hover","trash")}</div>'
    tabs=f'<div class="tb" style="position:relative;width:560px;height:36px;border:1px solid var(--line)">{tab("Default")}{tab("Hover",hov=True)}{tab("Active",True,dot="work")}{tab("Agent done",dot="done")}</div></div>'
    names=''.join(f'<div style="text-align:center;width:88px"><div style="height:36px;display:grid;place-items:center;color:var(--text1)">{ic(k,20)}</div><div class="t3" style="font-size:11px">{k}</div></div>' for k in ICONS)
    body=f'<div class="sheet"><div style="font-size:22px;font-weight:600">Components and states</div><h2>Buttons, 28 px (32 px in dialogs)</h2>{btns}<h2>Inputs, 32 px</h2>{inps}<h2>Switch, checkbox, keycap, chips</h2>{ctl}<h2>Menu rows, 28 px · Tabs, 30 px (32 px active)</h2>{menu}{tabs}<h2>Icon set, 16 px grid, 1.5 px stroke, round caps</h2><div style="display:flex;flex-wrap:wrap;gap:4px">{names}</div></div>'
    save('16-components',page('Components',body,SHEET_CSS))
