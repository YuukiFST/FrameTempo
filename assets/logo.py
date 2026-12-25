# Draws the mark and writes assets/FrameTempo.ico and assets/logo.png. Requires numpy and Pillow: python assets/logo.py
import io, struct
from pathlib import Path
import numpy as np
from PIL import Image
# A lit line and an arrow over a dark plate, by ray marching; the line lights the arrow and the plate.
def render(n,light,blades,radius,spacing,half,glow=1.0,base=(0.0065,0.0072,0.0095)):
    ys,xs=np.mgrid[0:n,0:n]; x=(xs+.5)/n*2-1; y=-((ys+.5)/n*2-1)
    light=np.array(light); base=np.array(base)
    P=np.stack([x,y,np.full_like(x,2.0)],-1); D=np.array([0,0,-1.0])
    bar,arm,top,gap=blades   # half width of the line, arrow opening and height, line height
    def seg(p,a,b,r):
        a=np.array(a);b=np.array(b);ab=b-a;h=np.clip(((p-a)@ab)/(ab@ab),0,1);return np.linalg.norm(p-a-h[...,None]*ab,axis=-1)-r
    z=.17; ay=top-gap
    parts=[lambda p:seg(p,[-bar,top,z],[bar,top,z],radius),
           lambda p:np.minimum(seg(p,[0,ay,z],[-arm[0],ay-arm[1],z],half),seg(p,[0,ay,z],[arm[0],ay-arm[1],z],half))]
    def sd(p):
        d=p[...,2].copy()
        for f in parts: d=np.minimum(d,f(p))
        return d
    t=np.zeros_like(x)
    for _ in range(70): t+=sd(P+D*t[...,None])*.95
    H=P+D*t[...,None]; e=2e-3
    N=np.stack([sd(H+np.eye(3)[i]*e)-sd(H-np.eye(3)[i]*e) for i in range(3)],-1); N/=np.linalg.norm(N,axis=-1,keepdims=True)+1e-9
    ids=np.stack([f(H) for f in parts],-1); near=ids.argmin(-1); on=ids.min(-1)<.006; core=on&(near==0)
    def shadow(L,far):
        s=np.ones_like(x); tt=np.full_like(x,.03)
        for _ in range(28):
            d=sd(H+N*.004+L*tt[...,None]); s=np.minimum(s,np.clip(7*d/tt,0,1)); tt+=np.clip(d,.012,.12)
        return s
    L=np.array([-.45,.75,.62]); L/=np.linalg.norm(L)
    sh=shadow(L,2); dif=np.clip(N@L,0,1)*sh
    ao=np.clip(sum(sd(H+N*a)/a for a in(.05,.12,.24))/3,0,1)
    R=np.clip(2*N[...,2:]*N-np.array([0,0,1.]),-1,1); spec=np.clip(R@L,0,1)**38*sh
    rim=(1-np.clip(N[...,2],0,1))**2.5*np.clip(N[...,1]*.6+.4,0,1)
    col=base*np.where(on,4.,1.)[...,None]*(.55+.45*y[...,None]*.6)*(.35+.65*ao[...,None]) + np.array([.040,.043,.050])*dif[...,None]*np.where(on,5.5,.22)[...,None]
    col+=np.where(on,1,0)[...,None]*(np.array([.75,.78,.84])*spec[...,None]*.42+np.array([.30,.32,.36])*rim[...,None]*.38)
    # light from the lit line
    hx=np.clip(H[...,0],-bar,bar); V=np.stack([hx-H[...,0],top-H[...,1],.20-H[...,2]],-1); r=np.linalg.norm(V,axis=-1)+1e-6
    inc=np.clip((N*(V/r[...,None])).sum(-1),0,1)/(1+22*r*r)
    col+=light*(inc*1.0*glow)[...,None]
    col+=light*(np.exp(-r*8)*.10*glow)[...,None]
    face=np.clip(N[...,2],0,1)
    em=light*(.55+1.1*face[...,None]**2)+np.array([1,1,1.])*face[...,None]**6*.55
    col=np.where(core[...,None],em,col)
    col=col/(1+col*.35); col=np.clip(col,0,1)**(1/2.2)
    # rounded plate, with an edge of light on top
    q=np.abs(np.stack([x,y],-1))-(1-.46); m=np.sqrt((np.clip(q,0,None)**2).sum(-1))+np.minimum(q.max(-1),0)-.46
    edge=np.exp(-((m+.012)/.011)**2)*(.05+.26*np.clip(y,0,1)); col=np.clip(col+edge[...,None],0,1)
    a=np.clip(.5-m*n/2,0,1)
    return Image.fromarray((np.dstack([col,a])*255).astype('uint8'),'RGBA')
def make(px,light):
    n=max(px*4,256) if px<200 else px*2
    if px<=24: im=render(n,light,(.52,(.44,.42),.50,.44),.13,0,.15,1.6,base=(.012,.013,.017))
    elif px<=48: im=render(n,light,(.52,(.44,.44),.48,.40),.095,0,.125,1.3)
    else: im=render(n,light,(.50,(.42,.44),.46,.36),.072,0,.115)
    return im.resize((px,px),Image.LANCZOS)
ICE=(.62,.80,1.0)
SIZES=[16,18,20,24,28,32,36,40,48,64,256]
if __name__=='__main__':
    assets=Path(__file__).parent; images=[]
    for px in SIZES:
        data=io.BytesIO(); make(px,ICE).save(data,'PNG',optimize=True); images.append(data.getvalue())
    offset=6+16*len(SIZES); header=struct.pack('<HHH',0,1,len(SIZES))
    for px,image in zip(SIZES,images):
        header+=struct.pack('<BBBBHHII',px%256,px%256,0,0,1,32,len(image),offset); offset+=len(image)
    (assets/'FrameTempo.ico').write_bytes(header+b''.join(images))
    (assets/'logo.png').write_bytes(images[-1])
