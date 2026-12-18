from lib import *
from pages1 import save
def base(focus=2,scrim=False,**kw):
    w=workspace(focus=focus,**kw)
    if scrim: w+='<div class="scrim"></div>'
    return w
def hlq(label,q):
    i=label.lower().find(q.lower())
    if i<0 or not q: return label
    return label[:i]+f'<b style="color:var(--accent-text);font-weight:600">{label[i:i+len(q)]}</b>'+label[i+len(q):]
def p04_palette():
    q='sp'
    groups=[('Panes',[('split-v','Split right',['Ctrl','Shift','E'],''),('split-h','Split down',['Ctrl','Shift','O'],'sel'),('zoom','Toggle zoom',['Ctrl','Shift','X'],'')]),
            ('Layouts',[('layout','Restore layout “API + logs”',[],'')]),
            ('Plugins',[('plug','Explain selection',['Ctrl','Shift','M'],'')])]
    rows=''
    for g,items in groups:
        rows+=f'<div class="section-l" style="padding:10px 12px 4px">{g}</div>'
        for icon,label,keys,fl in items:
            sel=fl=='sel'
            lab=label
            for a in ['Sp','sp']:
                if a in label: lab=label.replace(a,f'<b style="color:var(--accent-text);font-weight:600">{a}</b>',1); break
            rows+=f'<div class="row g3" style="height:36px;padding:0 12px;margin:0 6px;border-radius:8px;{"background:var(--accent-soft)" if sel else ""}"><span style="color:{"var(--accent-text)" if sel else "var(--text2)"}">{ic(icon)}</span><span class="grow ell">{lab}</span>{kb(*keys) if keys else ""}</div>'
    pal=f'''<div class="float" style="left:340px;top:112px;width:600px;border-radius:14px;overflow:hidden">
<div class="row g3" style="height:52px;padding:0 16px;border-bottom:1px solid var(--line)"><span class="t2">{ic("search",18)}</span><span class="grow" style="font-size:15px">{q}<span class="caret" style="height:18px"></span></span>{kb("Esc")}</div>
<div style="padding:4px 0 6px">{rows}</div>
<div class="row g4" style="height:34px;padding:0 16px;border-top:1px solid var(--line);background:var(--s1)" ><span class="row g1 sub">{kb("↑","↓")}<span class="t3">navigate</span></span><span class="row g1 sub">{kb("↵")}<span class="t3">run</span></span><span class="grow"></span><span class="t3" style="font-size:12px">5 results</span></div></div>'''
    w=base(scrim=False)+'<div class="scrim" style="opacity:.55"></div>'+pal+END
    save('04-command-palette',page('Command palette',w))
def p05_search():
    left=LEFT
    rtop=RTOP.replace('Release 0.5.1','Release 0.5.1').replace('<span class="y">43c8787</span>','<span class="y">43c8787</span>')
    rtop=rtop.replace('Fix selection across wrapped lines','Fix selection across wrapped lines')
    rtop=rtop.replace('Detect agent status from OSC 133 marks','Detect agent status from OSC 133 marks')
    rtop=rtop.replace('Add saved layouts','Add saved layouts')
    # highlight 'agent' matches
    rtop=rtop.replace('agents overview','<span class="hla">agents</span> overview').replace('Detect agent status','Detect <span class="hl">agent</span> status')
    w=workspace(focus=1,rtop=rtop)
    w+=f'''<div class="float pop" style="left:{1280-8-380}px;top:{36+24+8}px;width:380px;height:40px;border-radius:10px;padding:0 6px 0 12px" >
<div class="row g2" style="height:40px"><span class="t2">{ic("search")}</span><span class="grow">agent<span class="caret"></span></span><span class="t2" style="font-size:12px">1 of 2</span>
<span class="ibtn" style="width:24px;height:24px;background:var(--s3)">{ic("chev-u",14)}</span><span class="ibtn" style="width:24px;height:24px">{ic("chev-d",14)}</span><span class="ibtn" style="width:24px;height:24px">{ic("x",14)}</span></div></div>'''
    w+=END
    save('05-search',page('Search',w))
def p06_confirm_toasts():
    w=base(focus=2)+'<div class="scrim"></div>'
    w+=f'''<div class="float" style="left:{(1280-400)//2}px;top:{(800-196)//2}px;width:400px;padding:20px 20px 16px;border-radius:14px">
<div style="font-size:15px;font-weight:600;line-height:20px">Close this pane?</div>
<div class="sub" style="margin-top:6px;font-size:13px;line-height:19px">A command is still running here. Closing the pane will stop <span class="mono" style="font-size:12px;background:var(--s3);padding:1px 5px;border-radius:4px">sleep 300</span>.</div>
<div class="row g2" style="margin-top:14px"><span class="cb on">{ic("check",12)}</span><span class="t2">Don't ask again</span></div>
<div class="row g2" style="margin-top:18px;justify-content:flex-end"><span class="btn lg focus">Cancel {kb("Esc")}</span><span class="btn lg dng">Close pane</span></div></div>'''
    w+=END
    save('06-confirm-close',page('Confirm close',w))
    # toasts
    w=base(focus=2)
    def toast(icn,col,title,body,action=''):
        return f'''<div class="float pop toast" style="position:relative;right:auto;left:auto"><span style="color:{col};margin-top:1px">{ic(icn)}</span><div class="grow"><div class="med">{title}</div><div class="sub" style="margin-top:2px">{body}</div>{action}</div><span class="t3" style="margin-top:1px">{ic("x",14)}</span></div>'''
    stack=toast('warn','var(--warning)','Config problem','Line 14 of monkeyshell.toml could not be read. Your file was kept as monkeyshell.toml.broken.','<div class="row g3" style="margin-top:8px"><span class="med" style="color:var(--accent-text)">Reveal file</span><span class="t3">Dismiss</span></div>')
    stack+=toast('bell','var(--info)','cargo build finished','exit 0 · 2 min 14 s · api-server','<div class="row g3" style="margin-top:8px"><span class="med" style="color:var(--accent-text)">Jump to pane</span></div>')
    stack+=toast('check','var(--success)','Copied 3 lines','')
    w+=f'<div style="position:absolute;right:12px;bottom:12px;display:flex;flex-direction:column;gap:8px">{stack}</div>'
    w+=END
    save('07-toasts',page('Toasts',w))
