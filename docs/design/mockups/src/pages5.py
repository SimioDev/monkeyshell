from lib import *
from pages1 import save
NAV=[('sliders','Global'),('drop','Appearance'),('terminal','Terminal'),('sparkle','Features'),('user','Profiles'),('layout','Layouts'),('pulse','Agents'),('kbd','Keybindings'),('plug','Plugins'),('info','About')]
def shell(active,content,w=840,h=620,search=''):
    nav=''
    for icn,name in NAV:
        on=name==active
        nav+=f'<div class="row g3" style="height:32px;padding:0 10px;margin:1px 8px;border-radius:7px;{"background:var(--accent-soft);color:var(--text1)" if on else "color:var(--text2)"}"><span style="color:{"var(--accent-text)" if on else "var(--text3)"}">{ic(icn)}</span><span class="{"med" if on else ""}">{name}</span></div>'
    return f'''<div class="scrim"></div><div class="float" style="left:{(1280-w)//2}px;top:{(800-h)//2}px;width:{w}px;height:{h}px;border-radius:14px;overflow:hidden;display:flex">
<div style="width:208px;background:var(--s1);border-right:1px solid var(--line);display:flex;flex-direction:column;flex:none"><div style="padding:12px 10px 8px"><div class="inp" style="height:30px;background:var(--bg)"><span class="t3">{ic("search",14)}</span><span class="ph">Search settings</span></div></div><div style="flex:1;padding-top:4px">{nav}</div><div class="t3" style="padding:12px 18px;font-size:12px;border-top:1px solid var(--line)">v0.5.1</div></div>
<div style="flex:1;min-width:0;display:flex;flex-direction:column"><div class="row" style="height:48px;padding:0 10px 0 28px;flex:none"><span class="grow"></span><span class="ibtn">{ic("x")}</span></div><div style="flex:1;overflow:hidden;padding:0 32px 24px 28px;margin-top:-18px">{content}</div></div></div>'''
def row(label,desc,ctl,last=False):
    return f'<div class="row g4" style="min-height:{56 if desc else 44}px;padding:8px 16px;{"" if last else "border-bottom:1px solid var(--line);"}"><div class="grow"><div style="font-size:13.5px">{label}</div>{f"<div class=sub style=margin-top:1px>{desc}</div>" if desc else ""}</div>{ctl}</div>'
def group(title,rows):
    return f'<div class="section-l" style="margin:22px 0 8px 2px">{title}</div><div style="border-radius:10px;box-shadow:inset 0 0 0 1px var(--line);background:var(--s1)">{"".join(rows)}</div>'
def sel(text,w=132): return f'<span class="inp" style="height:28px;width:{w}px;background:var(--s3)"><span class="grow">{text}</span><span class="t3">{ic("chev-d",14)}</span></span>'
def sw(on=True): return f'<span class="sw{" on" if on else ""}"></span>'
def head(t,d): return f'<div style="font-size:20px;font-weight:600;line-height:26px">{t}</div><div class="sub" style="margin-top:3px;font-size:13px">{d}</div>'
def swatch(c): return f'<span style="width:24px;height:24px;border-radius:12px;background:{c};box-shadow:inset 0 0 0 1px rgba(255,255,255,.18)"></span>'
def p12_appearance():
    pal=['#1d1f21','#cc6666','#b5bd68','#f0c674','#81a2be','#b294bb','#8abeb7','#c5c8c6']
    palb=['#666666','#d54e53','#b9ca4a','#e7c547','#7aa6da','#c397d8','#70c0b1','#eaeaea']
    sw_row=lambda cs:'<div class="row" style="gap:6px">'+''.join(swatch(c) for c in cs)+'</div>'
    c=head('Appearance','Palette, text and cursor. Changes apply immediately.')
    c+=group('Palette',[row('Preset','Applies a full 16-color palette.',sel('One Dark (current)',176)),
      row('Normal colors','',sw_row(pal)),row('Bright colors','',sw_row(palb),True)])
    c+=group('Text',[row('Bold uses bright colors','',sw(False)),row('Allow bold text','',sw(True),True)])
    c+=group('Cursor',[row('Shape','',sel('Block',112)),row('Blink','',sw(False)),row('Custom color','',sw(False)),row('When unfocused','Shown when the pane or window has no focus.',sel('Hollow outline',148),True)])
    w=workspace(focus=2)+shell('Appearance',c)+END
    save('12-prefs-appearance',page('Preferences · Appearance',w))
def p13_keys():
    def kr(label,keys,state=''):
        if state=='rec': ctl=f'<span class="inp focus" style="height:26px;width:190px;background:var(--bg)"><span class="t2" style="font-size:12.5px">Press a shortcut…</span><span class="grow"></span>{kb("Esc")}</span>'
        else: ctl=kb(*keys)
        return label,ctl
    items=[('Copy selection',['Ctrl','Shift','C']),('Paste from clipboard',['Ctrl','Shift','V']),('Split right',['Ctrl','Shift','E']),('Split down',['Ctrl','Shift','O']),('Toggle zoom',['Ctrl','Shift','X']),('New tab',['Ctrl','Shift','T']),('Rename tab',None),('Next tab',['Ctrl','PgDn']),('Previous tab',['Ctrl','PgUp']),('Search scrollback',['Ctrl','Shift','F']),('Ask Claude',['Ctrl','Shift','Y']),('Command palette',['Ctrl','Shift','Space'])]
    rows=[]
    for i,(l,k) in enumerate(items):
        if k is None: l,ctl=kr(l,None,'rec')
        else: l,ctl=kr(l,k)
        rows.append(row(l,'',ctl,i==len(items)-1))
    c=head('Keybindings','Click a shortcut, then press the new combination.')
    c+=f'<div style="margin-top:14px" class="row g2"><span class="inp grow" style="height:30px"><span class="t3">{ic("search",14)}</span><span class="ph">Filter actions</span></span><span class="btn">Reset all</span></div>'
    c+=group('Panes and tabs',rows)
    w=workspace(focus=2)+shell('Keybindings',c)+END
    save('13-prefs-keybindings',page('Preferences · Keybindings',w))
def p14_plugins():
    def card(name,ver,desc,perms,status,btn,last=False):
        pc=''.join(f'<span class="chip line">{p}</span>' for p in perms)
        stc={'needs':'<span class="chip warn">Needs review</span>','on':'<span class="chip ok">Enabled</span>'}[status]
        return f'''<div style="padding:14px 16px;{"" if last else "border-bottom:1px solid var(--line);"}"><div class="row g2"><span class="med" style="font-size:13.5px">{name}</span><span class="t3" style="font-size:12px">{ver}</span>{stc}<span class="grow"></span>{btn}</div><div class="sub" style="margin-top:3px">{desc}</div><div class="row g1" style="margin-top:8px;gap:6px">{pc}</div></div>'''
    c=head('Plugins','Plugins add actions to the right-click menu. They run with your own permissions.')
    c+=f'''<div class="row g3" style="margin-top:18px;height:64px;border-radius:10px;box-shadow:inset 0 0 0 1.5px var(--line3);box-shadow:inset 0 0 0 1px var(--line2);border:1.5px dashed var(--line3);padding:0 16px"><span class="t2">{ic("upload",18)}</span><div class="grow"><div style="font-size:13.5px">Drop a <span class="mono" style="font-size:12px">.mcplugin</span> file or a plugin folder here</div><div class="sub">Nothing runs until you review what it asks for.</div></div><span class="btn">Import…</span></div>'''
    c+=group('Installed',[card('Copy as Markdown','1.0.0','Wraps the selected text in a fenced code block and copies it.',['read selection','write clipboard'],'needs','<span class="btn pri">Review and enable</span>'),
       card('Explain selection','1.0.0','Asks the claude CLI to explain the selected text and shows the answer in a panel.',['read selection'],'on','<span class="btn ghost">Export</span><span class="btn ghost">Remove</span>',True)])
    w=workspace(focus=2)+shell('Plugins',c)+END
    save('14-prefs-plugins',page('Preferences · Plugins',w))
