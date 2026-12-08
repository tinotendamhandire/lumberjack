import re
LIBDIR='/usr/share/kicad/symbols'
_cache={}
def block(text,start):
    d=0
    for i in range(start,len(text)):
        c=text[i]
        if c=='(':d+=1
        elif c==')':
            d-=1
            if d==0:return text[start:i+1]
    raise ValueError
def get(libid):
    lib,name=libid.split(':')
    if lib not in _cache:_cache[lib]=open(f'{LIBDIR}/{lib}.kicad_sym').read()
    t=_cache[lib]
    i=t.index(f'(symbol "{name}"')
    b=block(t,i)
    assert 'extends' not in b[:200], libid
    return b
PINRE=re.compile(r'\(pin (\w+) (\w+)\s+\(at ([-\d.]+) ([-\d.]+) (\d+)\)\s+\(length ([-\d.]+)\)( hide)?\s*\(name "([^"]*)"',re.S)
def pins(libid):
    b=get(libid)
    out=[]
    # split by subsymbols to know unit
    for m in re.finditer(r'\(pin (\w+) (\w+)\s+\(at ([-\d.]+) ([-\d.]+) (\d+)\)\s+\(length ([-\d.]+)\)( hide)?\s*\(name "([^"]*)"(.*?)\(number "([^"]*)"',b,re.S):
        t,st,x,y,a,L,hid,nm,_,num=m.groups()
        out.append(dict(type=t,x=float(x),y=float(y),a=int(a),hidden=bool(hid),name=nm,num=num))
    return out
