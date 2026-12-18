def h2r(h):
    h=h.lstrip('#'); return tuple(int(h[i:i+2],16) for i in (0,2,4))
def r2h(c): return '#%02x%02x%02x'%tuple(max(0,min(255,round(v))) for v in c)
def lin(v):
    v/=255; return v/12.92 if v<=0.04045 else ((v+0.055)/1.055)**2.4
def lum(c): return 0.2126*lin(c[0])+0.7152*lin(c[1])+0.0722*lin(c[2])
def cr(a,b):
    la,lb=lum(a),lum(b)
    if la<lb: la,lb=lb,la
    return (la+0.05)/(lb+0.05)
def mix(a,b,t): return tuple(a[i]+(b[i]-a[i])*t for i in range(3))
def ensure(c,against,minr,toward):
    t=0.0; out=c
    while cr(out,against)<minr and t<1:
        t+=0.02; out=mix(c,toward,t)
    return out
def hue(c):
    import colorsys
    r,g,b=[v/255 for v in c]; h,l,s=colorsys.rgb_to_hls(r,g,b); return h*360,s
THEMES={
 'dark':dict(bg='#282c34',fg='#ffffff',focus='#5e9eff',ansi=dict(red='#cc6666',green='#b5bd68',yellow='#f0c674',blue='#81a2be',purple='#b294bb',cyan='#8abeb7')),
 'light':dict(bg='#fafafa',fg='#1f2328',focus='#0969da',ansi=dict(red='#cf222e',green='#1a7f37',yellow='#9a6700',blue='#0969da',purple='#8250df',cyan='#1b7c83')),
 'owner':dict(bg='#000000',fg='#ffffff',focus='#cc0000',ansi=dict(red='#cc6666',green='#b5bd68',yellow='#f0c674',blue='#81a2be',purple='#b294bb',cyan='#8abeb7')),
}
def derive(name):
    t=THEMES[name]; B=h2r(t['bg']); F=h2r(t['fg']); dark=lum(B)<0.35
    A=h2r(t['focus']); red=h2r(t['ansi']['red'])
    hd=abs(hue(A)[0]-hue(red)[0]); hd=min(hd,360-hd)
    collide=hd<30 and hue(A)[1]>0.3
    if collide: A=h2r(t['ansi']['blue'])
    W=(255,255,255)
    if dark:
        s1=mix(B,F,.035); s2=mix(B,F,.065); s3=mix(B,F,.10); s4=mix(B,F,.15); line=mix(B,F,.10); line2=mix(B,F,.19)
    else:
        s1=mix(B,F,.04); s2=mix(B,W,.7); s3=mix(B,F,.07); s4=mix(B,F,.11); line=mix(B,F,.13); line2=mix(B,F,.26)
    scrim=(0,0,0)
    text1=F
    text2=ensure(mix(F,B,.30),s2,7.0,F)
    text3=ensure(mix(F,B,.50),s2,4.5,F)
    toward = W if dark else (0,0,0)
    acc=ensure(A,s2,3.0,toward)
    acc_text=ensure(A,s2,4.5,toward)
    acc_soft=mix(s2,A,.18 if dark else .12)
    on_acc=(0,0,0) if cr((0,0,0),acc)>cr(W,acc) else W
    def stat(n): return ensure(h2r(t['ansi'][n]),s2,4.5,toward)
    line3=ensure(line2,s2,3.0,F)
    dfill=h2r(t['ansi']['red'])
    while cr(W,dfill)<4.5 and lum(dfill)>0.02: dfill=mix(dfill,(0,0,0),.04)
    d=dict(line3=line3,danger_fill=dfill,bg=B,fg=F,s1=s1,s2=s2,s3=s3,s4=s4,line=line,line2=line2,text1=text1,text2=text2,text3=text3,
      accent=acc,accent_text=acc_text,accent_soft=acc_soft,on_accent=on_acc,danger=stat('red'),success=stat('green'),warning=stat('yellow'),info=stat('blue'),
      purple=stat('purple'),cyan=stat('cyan'))
    out={k:r2h(v) for k,v in d.items()}
    out['dark']=dark; out['collide']=collide; out['accent_raw']=t['focus']
    out['_ratios']=dict(text1=cr(text1,s2),text2=cr(text2,s2),text3=cr(text3,s2),acc_ui=cr(acc,s2),acc_text=cr(acc_text,s2),on_accent=cr(on_acc,acc),danger=cr(h2r(out['danger']),s2),success=cr(h2r(out['success']),s2),line_s2=cr(h2r(out['line2']),s2),line3=cr(line3,s2),danger_fill=cr(W,dfill),text1_bg=cr(text1,B),text3_s1=cr(text3,s1),text3_s3=cr(text3,s3))
    return out
if __name__=='__main__':
    for n in THEMES:
        d=derive(n); print(n,{k:v for k,v in d.items() if k!='_ratios'}); print({k:round(v,2) for k,v in d['_ratios'].items()})
