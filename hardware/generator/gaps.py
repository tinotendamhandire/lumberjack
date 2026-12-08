import pcbnew, math, sys, collections
b=pcbnew.LoadBoard(sys.argv[1]); mm=pcbnew.ToMM
def ptseg(px,py,ax,ay,bx,by):
    dx,dy=bx-ax,by-ay; L=dx*dx+dy*dy
    k=0 if L==0 else max(0,min(1,((px-ax)*dx+(py-ay)*dy)/L)); return math.hypot(px-ax-k*dx,py-ay-k*dy)
nets=collections.defaultdict(lambda: dict(pads=[],items=[]))
for f in b.GetFootprints():
    for p in f.Pads():
        if p.GetNetname() and p.GetNetname()!='GND': nets[p.GetNetname()]['pads'].append((f.GetReference()+'-'+p.GetNumber(),p))
for t in b.GetTracks():
    if t.GetNetname()!='GND': nets[t.GetNetname()]['items'].append(t)
out=[]
for name,n in nets.items():
    pads=n['pads']; items=n['items']; N=len(pads)+len(items); par=list(range(N))
    def find(i):
        while par[i]!=i: par[i]=par[par[i]]; i=par[i]
        return i
    for k,t in enumerate(items):
        ki=len(pads)+k
        pts=[t.GetPosition()] if t.GetClass()=='PCB_VIA' else [t.GetStart(),t.GetEnd()]
        for pt in pts:
            for pi,(nm,p) in enumerate(pads):
                if p.HitTest(pt): par[find(ki)]=find(pi)
            for k2,t2 in enumerate(items):
                if k2==k: continue
                if t2.GetClass()=='PCB_VIA':
                    if math.hypot(pt.x-t2.GetPosition().x,pt.y-t2.GetPosition().y)<t2.GetWidth()/2: par[find(ki)]=find(len(pads)+k2)
                elif t.GetClass()=='PCB_VIA' or t2.GetLayer()==t.GetLayer():
                    if ptseg(pt.x,pt.y,t2.GetStart().x,t2.GetStart().y,t2.GetEnd().x,t2.GetEnd().y)<t2.GetWidth()/2: par[find(ki)]=find(len(pads)+k2)
    comps=collections.defaultdict(list)
    for i in range(N): comps[find(i)].append(i)
    padcomps=[c for c in comps.values() if any(i<len(pads) for i in c)]
    if len(padcomps)>1:
        # endpoints per component with layer
        def pts(c):
            r=[]
            for i in c:
                if i<len(pads): r.append((pads[i][1].GetPosition(),None,pads[i][0]))
                else:
                    t=items[i-len(pads)]
                    if t.GetClass()=='PCB_VIA': r.append((t.GetPosition(),None,'via'))
                    else: r+= [(t.GetStart(),t.GetLayerName(),'trk'),(t.GetEnd(),t.GetLayerName(),'trk')]
            return r
        allc=[pts(c) for c in comps.values()]
        best=[]
        for i in range(len(allc)):
            for j in range(i+1,len(allc)):
                cands=[(math.hypot(a[0].x-c[0].x,a[0].y-c[0].y),a,c) for a in allc[i] for c in allc[j] if a[1] is None or c[1] is None or a[1]==c[1]]
                if not cands: continue
                d=min(cands,key=lambda x:x[0])
                best.append(d)
        best.sort(key=lambda x:x[0])
        out.append((name,len(padcomps),[(round(mm(d),2),a[2],a[1],c[2],c[1],(round(mm(a[0].x),2),round(mm(a[0].y),2))) for d,a,c in best[:2]]))
for o in out: print(o)
print(len(out),'broken nets')
