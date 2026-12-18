from lib import *
OUT=__import__("os").environ.get("MOCK_OUT","docs/design/mockups")
def save(name,html): open(f"{OUT}/{name}.html","w").write(html)

def menu_items(items):
    o=''
    for it in items:
        if it=='-': o+='<div class="hair"></div>'; continue
        icon,label,keys,flags=it
        cls='mi '+flags.replace('acc','')
        icn=ic(icon,16,'acc' if 'acc' in flags else '')
        o+=f'<div class="{cls}">{icn}<span>{label}</span>{kt(keys) if keys else ""}</div>'
    return o

def p01():
    items=[('copy','Copy','Ctrl+Shift+C','dis'),('paste','Paste','Ctrl+Shift+V',''),('select','Select all','Ctrl+Shift+A',''),'-',
     ('split-v','Split right','Ctrl+Shift+E','hov'),('split-h','Split down','Ctrl+Shift+O',''),('zoom','Zoom pane','Ctrl+Shift+X',''),'-',
     ('sparkle','Ask Claude…','Ctrl+Shift+Y','acc'),('rename','Rename pane…','',''),('worktree','New agent worktree…','',''),('broadcast','Add to broadcast group','',''),'-',
     ('trash','Clear scrollback','Ctrl+Shift+K',''),('x','Close pane','Ctrl+Shift+W','dng')]
    w=workspace(focus=0)
    w+=f'<div class="float pop menu" style="left:330px;top:150px">{menu_items(items)}</div>'
    w+=END
    save('01-chrome-and-context-menu',page('Chrome and context menu',w))
def p02():
    items=[('rename','Rename tab…','Ctrl+Shift+R',''),('copy','Duplicate tab','',''),'-',('arrow-up','Move left','Ctrl+Shift+PgUp','dis'),('arrow-down','Move right','Ctrl+Shift+PgDn',''),'-',('x','Close tab','',''),('x','Close other tabs','','dng hov')]
    tabs=[tab('monkeyshell',True,dot='blocked'),tab('api-server',dot='work',hov=True),tab('logs · prod')]
    w=workspace(focus=2,tabs=tabs)
    w+=f'<div class="float pop menu" style="left:224px;top:40px;width:232px">{menu_items(items)}</div>'
    w+=END
    save('02-tab-menu',page('Tab menu',w))
def p03():
    tabs=[tab('monkeyshell',True,dot='blocked'),tab('api-server',dot='work'),tab('logs · prod')]
    w=workspace(focus=2,tabs=tabs)
    w=w.replace('<span class="lbl">monkeyshell</span>','<span class="lbl" style="overflow:visible"><span class="inp focus" style="height:22px;margin:0 -4px;padding:0 6px;background:var(--s1);display:flex"><span class="sel">monkeyshell</span><span class="caret"></span></span></span>',1)
    w+=f'<div class="float pop" style="left:12px;top:44px;width:236px;padding:8px 10px;border-radius:8px"><div class="row g2 sub"><span>Rename tab</span><span class="grow"></span>{kb("↵")}<span class="t3">save</span>{kb("Esc")}<span class="t3">cancel</span></div></div>'
    w+=f'''<div class="float pop" style="left:664px;top:452px;width:340px;padding:12px">
<div class="med" style="margin-bottom:8px">Rename pane</div>
<div class="inp focus"><span class="sel">git status</span><span class="caret"></span></div>
<div class="sub" style="margin-top:8px">Leave empty to follow the running command.</div>
<div class="row g2" style="margin-top:12px;justify-content:flex-end"><span class="btn ghost">Cancel</span><span class="btn pri">Rename</span></div></div>'''
    w+=END
    save('03-rename',page('Rename',w))
if __name__=='__main__':
    p01();p02();p03()
