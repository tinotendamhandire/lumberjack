"""Import a Freerouting .ses into the board (KiCad 7 scripting can't), add GND pours on both
layers, fill them and run DRC. Run: python3 ses_import.py <outdir> <ses>
"""
import sys, re
import pcbnew

out, ses = sys.argv[1], sys.argv[2]
board = pcbnew.LoadBoard(f"{out}/axe-controller.kicad_pcb")
mm = pcbnew.FromMM

def parse(text):
    toks = re.findall(r'\(|\)|"[^"]*"|[^\s()]+', text)
    stack = [[]]
    for t in toks:
        if t == "(":
            stack.append([])
        elif t == ")":
            node = stack.pop(); stack[-1].append(node)
        else:
            stack[-1].append(t.strip('"'))
    return stack[0][0]

def find(node, key):
    return [c for c in node if isinstance(c, list) and c and c[0] == key]

tree = parse(open(ses).read())
routes = find(tree, "routes")[0]
res = find(routes, "resolution")[0]           # e.g. ['resolution', 'um', '10']
scale = 1.0 / float(res[2]) / 1000.0          # file units -> mm
def pt(x, y): return pcbnew.VECTOR2I(mm(float(x) * scale), mm(-float(y) * scale))

layers = {"F.Cu": pcbnew.F_Cu, "B.Cu": pcbnew.B_Cu}
# remove any earlier routing
for t in list(board.GetTracks()):
    board.Remove(t)
n_tracks = n_vias = 0
for net in find(find(routes, "network_out")[0], "net"):
    name = net[1]
    ni = board.FindNet(name)
    assert ni, name
    for w in find(net, "wire"):
        path = find(w, "path")[0]
        layer, width = path[1], float(path[2]) * scale
        coords = path[3:]
        pts = [pt(coords[i], coords[i + 1]) for i in range(0, len(coords), 2)]
        for a, b in zip(pts, pts[1:]):
            tr = pcbnew.PCB_TRACK(board)
            tr.SetStart(a); tr.SetEnd(b); tr.SetWidth(mm(width)); tr.SetLayer(layers[layer]); tr.SetNet(ni)
            board.Add(tr); n_tracks += 1
    for v in find(net, "via"):
        via = pcbnew.PCB_VIA(board)
        via.SetPosition(pt(v[2], v[3])); via.SetWidth(mm(0.6)); via.SetDrill(mm(0.3))
        via.SetLayerPair(pcbnew.F_Cu, pcbnew.B_Cu); via.SetNet(ni)
        board.Add(via); n_vias += 1

# remove router stubs: track segments with an end that touches no other copper of their net
def touches(pt, layer, net, me):
    for fp in board.GetFootprints():
        for pd in fp.Pads():
            if pd.GetNetCode() == net and pd.IsOnLayer(layer) and pd.HitTest(pt):
                return True
    for t in board.GetTracks():
        if t.m_Uuid.AsString() == me.m_Uuid.AsString() or t.GetNetCode() != net:
            continue
        if t.GetClass() == "PCB_VIA":
            if t.GetPosition() == pt:
                return True
        elif t.GetLayer() == layer and (t.GetStart() == pt or t.GetEnd() == pt or t.HitTest(pt)):
            return True
    return False
# ---- repair router shorts: if two different nets' tracks touch, drop a segment that its net
#      doesn't need (a redundant loop); the stub pass below then clears what's left of the loop.
import math
def _segs():
    return [t for t in board.GetTracks() if t.GetClass() == "PCB_TRACK"]
def _pt_seg(px, py, ax, ay, bx, by):
    dx, dy = bx - ax, by - ay
    L = dx * dx + dy * dy
    k = 0 if L == 0 else max(0, min(1, ((px - ax) * dx + (py - ay) * dy) / L))
    return math.hypot(px - ax - k * dx, py - ay - k * dy)
def _seg_seg(a, b):
    (ax, ay, bx, by), (cx, cy, dx, dy) = a, b
    def ccw(p, q, r): return (r[1] - p[1]) * (q[0] - p[0]) > (q[1] - p[1]) * (r[0] - p[0])
    if ccw((ax, ay), (cx, cy), (dx, dy)) != ccw((bx, by), (cx, cy), (dx, dy)) and ccw((ax, ay), (bx, by), (cx, cy)) != ccw((ax, ay), (bx, by), (dx, dy)):
        return 0.0
    return min(_pt_seg(ax, ay, cx, cy, dx, dy), _pt_seg(bx, by, cx, cy, dx, dy), _pt_seg(cx, cy, ax, ay, bx, by), _pt_seg(dx, dy, ax, ay, bx, by))
def _xy(t): return (t.GetStart().x, t.GetStart().y, t.GetEnd().x, t.GetEnd().y)
def _violations():
    S = _segs(); out = []
    info = [(t, _xy(t), t.GetLayer(), t.GetNetCode(), t.GetWidth() / 2) for t in S]
    info.sort(key=lambda i: min(i[1][0], i[1][2]))
    CL = mm(0.2)
    for i, (t, c, lay, net, hw) in enumerate(info):
        xmax = max(c[0], c[2]) + hw + CL + mm(0.4)
        for (u, d, lay2, net2, hw2) in info[i + 1:]:
            if min(d[0], d[2]) > xmax: break
            if lay2 != lay or net2 == net: continue
            if _seg_seg(c, d) < hw + hw2 + CL - 1000:
                out.append((t, u))
    return out
def _connected_without(net, drop_uuid):
    pads = [p for fp in board.GetFootprints() for p in fp.Pads() if p.GetNetCode() == net]
    items = [t for t in board.GetTracks() if t.GetNetCode() == net and t.m_Uuid.AsString() != drop_uuid]
    n = len(pads) + len(items); par = list(range(n))
    def find(i):
        while par[i] != i: par[i] = par[par[i]]; i = par[i]
        return i
    def uni(i, j): par[find(i)] = find(j)
    for k, t in enumerate(items):
        ki = len(pads) + k
        pts = [t.GetPosition()] if t.GetClass() == "PCB_VIA" else [t.GetStart(), t.GetEnd()]
        for pt in pts:
            for pi, p in enumerate(pads):
                if p.HitTest(pt): uni(ki, pi)
            for k2, t2 in enumerate(items):
                if k2 == k: continue
                if t2.GetClass() == "PCB_VIA":
                    if math.hypot(pt.x - t2.GetPosition().x, pt.y - t2.GetPosition().y) < t2.GetWidth() / 2: uni(ki, len(pads) + k2)
                elif t.GetClass() == "PCB_VIA" or t2.GetLayer() == t.GetLayer():
                    c = _xy(t2)
                    if _pt_seg(pt.x, pt.y, *c) < t2.GetWidth() / 2: uni(ki, len(pads) + k2)
    return len({find(i) for i in range(len(pads))}) <= 1
repaired = 0
for _round in range(40):
    v = _violations()
    if not v: break
    done = False
    cand = {}
    for a, b in v:
        for t in (a, b): cand[t.m_Uuid.AsString()] = t
    for uid_, t in sorted(cand.items(), key=lambda kv: kv[1].GetLength()):
        if _connected_without(t.GetNetCode(), uid_):
            board.Remove(t); repaired += 1; done = True; break
    if not done:
        print("UNRESOLVED shorts:", [(a.GetNetname(), b.GetNetname()) for a, b in v][:5]); break
print("crossing segments removed:", repaired)

seen = set(); dups = 0
for t in [t for t in board.GetTracks() if t.GetClass() == "PCB_TRACK"]:
    a, b = (t.GetStart().x, t.GetStart().y), (t.GetEnd().x, t.GetEnd().y)
    key = (t.GetLayer(), t.GetNetCode(), min(a, b), max(a, b))
    if key in seen or a == b:
        board.Remove(t); dups += 1
    else:
        seen.add(key)
print("duplicate or zero-length segments removed:", dups)
def _junctions_on(t):
    """Points where other copper of the same net lands on t between its ends."""
    c = _xy(t); pts = []
    for o in board.GetTracks():
        if o.GetNetCode() != t.GetNetCode() or o.m_Uuid.AsString() == t.m_Uuid.AsString():
            continue
        if o.GetClass() == "PCB_VIA":
            cand = [o.GetPosition()]
        elif o.GetLayer() == t.GetLayer():
            cand = [o.GetStart(), o.GetEnd()]
        else:
            continue
        for p in cand:
            if _pt_seg(p.x, p.y, *c) < t.GetWidth() / 2:
                pts.append(p)
    return pts
def stub_pass():
    stubs = trimmed = 0
    while True:
        changed = False
        for t in [t for t in board.GetTracks() if t.GetClass() == "PCB_TRACK"]:
            s_ok = touches(t.GetStart(), t.GetLayer(), t.GetNetCode(), t)
            e_ok = touches(t.GetEnd(), t.GetLayer(), t.GetNetCode(), t)
            if s_ok and e_ok:
                continue
            if s_ok != e_ok:                      # one loose end: trim back to the nearest junction if there is one
                loose = t.GetEnd() if s_ok else t.GetStart()
                fixed = t.GetStart() if s_ok else t.GetEnd()
                js = [p for p in _junctions_on(t) if math.hypot(p.x - fixed.x, p.y - fixed.y) > 1000]
                if js:
                    j = min(js, key=lambda p: math.hypot(p.x - loose.x, p.y - loose.y))
                    if math.hypot(j.x - loose.x, j.y - loose.y) > 1000:
                        (t.SetEnd if s_ok else t.SetStart)(pcbnew.VECTOR2I(j.x, j.y)); trimmed += 1; changed = True
                        continue
            board.Remove(t); stubs += 1; changed = True
        if not changed:
            break
    return stubs, trimmed

def via_pass():
    """Drop vias (not GND) whose net's copper reaches them on fewer than two layers and that aren't on a pad."""
    dropped = 0
    pads = [pd for fp in board.GetFootprints() for pd in fp.Pads()]
    for v in [t for t in board.GetTracks() if t.GetClass() == "PCB_VIA"]:
        if v.GetNetname() == "GND":
            continue
        p = v.GetPosition(); layers = set()
        for t in board.GetTracks():
            if t.GetClass() == "PCB_TRACK" and t.GetNetCode() == v.GetNetCode():
                if _pt_seg(p.x, p.y, *_xy(t)) < t.GetWidth() / 2 + v.GetWidth() / 2 - 1000:
                    layers.add(t.GetLayer())
        if len(layers) < 2 and not any(pd.GetNetCode() == v.GetNetCode() and pd.HitTest(p) for pd in pads):
            board.Remove(v); dropped += 1
    return dropped

stubs = trimmed = vdrop = 0
import os
for _ in range(0 if os.environ.get("NOCLEAN") else 6):
    a_, b_ = stub_pass(); c_ = via_pass()
    stubs += a_; trimmed += b_; vdrop += c_
    if a_ + b_ + c_ == 0:
        break
print("dangling vias dropped:", vdrop)
print("loose ends trimmed:", trimmed)
print("stub segments removed:", stubs)

# library ids, so KiCad can match footprints to its libraries
import json
fpid = {p["ref"]: p["fp"] for p in json.load(open(f"{out}/parts.json"))}
for fp in board.GetFootprints():
    lib = fpid.get(fp.GetReference(), "MountingHole:MountingHole_3.2mm_M3_Pad")
    ln, nm = lib.split(":")
    fp.SetFPID(pcbnew.LIB_ID(ln, nm))
# GND pours on both layers, inset 0.5mm from the edge
edge = [d for d in board.GetDrawings() if d.GetLayer() == pcbnew.Edge_Cuts][0].GetBoundingBox()
x0, y0, x1, y1 = edge.GetLeft(), edge.GetTop(), edge.GetRight(), edge.GetBottom()
inset = mm(0.5)
gnd = board.FindNet("GND")
for z in list(board.Zones()):
    board.Remove(z)
for layer in (pcbnew.B_Cu, pcbnew.F_Cu):
    z = pcbnew.ZONE(board)
    z.SetLayer(layer); z.SetNetCode(gnd.GetNetCode())
    ol = z.Outline(); ol.NewOutline()
    for x, y in ((x0 + inset, y0 + inset), (x1 - inset, y0 + inset), (x1 - inset, y1 - inset), (x0 + inset, y1 - inset)):
        ol.Append(x, y)
    z.SetLocalClearance(mm(0.3)); z.SetMinThickness(mm(0.25))
    z.SetPadConnection(pcbnew.ZONE_CONNECTION_THERMAL)
    z.SetThermalReliefGap(mm(0.4)); z.SetThermalReliefSpokeWidth(mm(0.5))
    z.SetIslandRemovalMode(pcbnew.ISLAND_REMOVAL_MODE_ALWAYS)
    z.SetAssignedPriority(0)
    board.Add(z)

# JLCPCB-friendly rules
ds = board.GetDesignSettings()
ds.m_MinClearance = mm(0.2); ds.m_TrackMinWidth = mm(0.2)
ds.m_ViasMinSize = mm(0.6); ds.m_MinThroughDrill = mm(0.3); ds.m_CopperEdgeClearance = mm(0.5)
ds.m_HoleClearance = mm(0.25); ds.m_HoleToHoleMin = mm(0.25)

filler = pcbnew.ZONE_FILLER(board)
filler.Fill(board.Zones())
pcbnew.SaveBoard(f"{out}/axe-controller.kicad_pcb", board)
print(f"tracks {n_tracks}, vias {n_vias}")
board = pcbnew.LoadBoard(f"{out}/axe-controller.kicad_pcb")      # fresh load, so connectivity is rebuilt
ok = pcbnew.WriteDRCReport(board, f"{out}/route/drc.rpt", pcbnew.EDA_UNITS_MILLIMETRES, True)
print("drc report written:", ok)
