"""Start the rear board: outline sized to the jack row, jacks locked to the rear panel,
everything else packed behind them, cable connectors along the front edge.
Run after gen.py:  python3 pcb.py <outdir>
"""
import sys, os, json, math
import pcbnew
import design as Dn

out = sys.argv[1]
parts = json.load(open(f"{out}/parts.json"))
SYSLIB = "/usr/share/kicad/footprints"
PROJLIB = f"{out}/axe-controller.pretty"
OX, OY = 50.0, 50.0                 # page offset; KiCad x = OX + x_in, y = OY + (distance forward of board rear edge)

def libpath(fp):
    lib, name = fp.split(":")
    return (PROJLIB if lib == "axe-controller" else f"{SYSLIB}/{lib}.pretty"), name

board = pcbnew.BOARD()
nets = {}
def net(name):
    if name not in nets:
        n = pcbnew.NETINFO_ITEM(board, name)
        board.Add(n)
        nets[name] = n
    return nets[name]

def mm(v): return pcbnew.FromMM(v)

fps = {}
for p in parts:
    if not p["fp"]:
        continue
    lp, name = libpath(p["fp"])
    fp = pcbnew.FootprintLoad(lp, name)
    assert fp, p["fp"]
    fp.SetReference(p["ref"]); fp.SetValue(p["value"])
    fp.SetPath(pcbnew.KIID_PATH("/" + p["uuid"]))
    for pad in fp.Pads():
        n = p["pins"].get(pad.GetNumber())
        if n:
            pad.SetNet(net(n))
    board.Add(fp)
    fps[p["ref"]] = (fp, p)

# ---------------------------------------------------------------- jacks
y_panel = OY - Dn.PCB_EDGE_GAP          # inner face of the rear panel
by_value = {p["value"].split(" (")[0].split(" PJ")[0]: ref for ref, (fp, p) in fps.items()}
ref_for = {"DC": by_value["DC in 9-18V"], "USB": by_value["USB-B"],
           "MIDI OUT": by_value["MIDI OUT"], "MIDI IN": by_value["MIDI IN"], "MIDI THRU": by_value["MIDI THRU"],
           "EXP 1": by_value["EXP 1"], "EXP 2": by_value["EXP 2"],
           "AUX 3": by_value["AUX 3"], "AUX 4": by_value["AUX 4"]}

def rot(x, y, deg):            # KiCad: positive angle turns counter-clockwise on screen (y down)
    a = math.radians(deg)
    return (x * math.cos(a) + y * math.sin(a), -x * math.sin(a) + y * math.cos(a))

jack_report = []
for label, kind, x_in in Dn.jack_positions():
    t = Dn.JACK_TYPES[kind]
    fx, fy = t["front"]
    deg = {(-1, 0): 270, (0, 1): 180, (1, 0): 90, (0, -1): 0}[(fx, fy)]
    local = (t["front_off"], t["axis_off"]) if fx else (t["axis_off"], t["front_off"])
    gx, gy = rot(*local, deg)
    fp, p = fps[ref_for[label]]
    fp.SetOrientationDegrees(deg)
    fp.SetPosition(pcbnew.VECTOR2I(mm(OX + x_in - gx), mm(y_panel - gy)))
    fp.SetLocked(True)
    jack_report.append(dict(label=label, ref=p["ref"], kind=kind, x_in=x_in,
                            hole_h=Dn.jack_hole_height(kind), hole=t["hole"]))

# check: each jack's front (min y of its Fab outline) sits on the panel line
def fab_bbox(fp):
    xs, ys = [], []
    for g in fp.GraphicalItems():
        if g.GetLayer() == pcbnew.F_Fab and isinstance(g, pcbnew.PCB_SHAPE):
            for pt in (g.GetStart(), g.GetEnd()):
                xs.append(pcbnew.ToMM(pt.x)); ys.append(pcbnew.ToMM(pt.y))
    return min(xs), min(ys), max(xs), max(ys)

jack_depth = 0
for j in jack_report:
    fp = fps[j["ref"]][0]
    x0, y0, x1, y1 = fab_bbox(fp)
    j["front_y"] = round(y0 - y_panel, 2)
    j["axis_x"] = round((x0 + x1) / 2 - OX, 2)
    jack_depth = max(jack_depth, y1 - OY)

# ---------------------------------------------------------------- pack the rest
last = jack_report[-1]
PCB_W = round(last["x_in"] + Dn.JACK_TYPES[last["kind"]]["width"] / 2 + Dn.PCB_MARGIN - Dn.PCB_X0, 1)
x_edge_l = OX + Dn.PCB_X0
x_edge_r = x_edge_l + PCB_W
x_left = x_edge_l + Dn.PCB_MARGIN - 1.5
x_right = x_edge_r - Dn.PCB_MARGIN + 1.5
GAP = 2.5

def bbox(fp):
    b = fp.GetBoundingBox(False, False)
    return pcbnew.ToMM(b.GetX()), pcbnew.ToMM(b.GetY()), pcbnew.ToMM(b.GetWidth()), pcbnew.ToMM(b.GetHeight())

def place(fp, x, y):               # put bbox top-left at (x, y)
    bx, by, bw, bh = bbox(fp)
    pos = fp.GetPosition()
    fp.SetPosition(pcbnew.VECTOR2I(mm(pcbnew.ToMM(pos.x) + x - bx), mm(pcbnew.ToMM(pos.y) + y - by)))

jack_refs = {j["ref"] for j in jack_report}
PCB_D = Dn.PCB_D
# park everything else below the board; place.py arranges it
px, py = x_edge_l, OY + PCB_D + 20
for ref, (fp, p) in fps.items():
    if ref not in jack_refs:
        place(fp, px, py); px += bbox(fp)[2] + 2
        if px > x_edge_l + 400: px, py = x_edge_l, py + 30

# outline + mounting holes
edge = pcbnew.PCB_SHAPE(board)
edge.SetShape(pcbnew.SHAPE_T_RECT)
edge.SetStart(pcbnew.VECTOR2I(mm(x_edge_l), mm(OY)))
edge.SetEnd(pcbnew.VECTOR2I(mm(x_edge_r), mm(OY + PCB_D)))
edge.SetLayer(pcbnew.Edge_Cuts); edge.SetWidth(mm(0.1))
board.Add(edge)
holes = []
mh_lp, mh_name = f"{SYSLIB}/MountingHole.pretty", "MountingHole_3.2mm_M3_Pad"
for i, (hx, hy) in enumerate([(x_edge_l + 4.2, OY + 19.5), (x_edge_r - 4.2, OY + 6.0),
                               (x_edge_l + 4.2, OY + PCB_D - 4.2), (x_edge_r - 4.2, OY + PCB_D - 4.2)]):
    mh = pcbnew.FootprintLoad(mh_lp, mh_name)
    mh.SetReference(f"H{i + 1}"); mh.SetValue("M3 standoff")
    mh.SetPosition(pcbnew.VECTOR2I(mm(hx), mm(hy)))
    for pad in mh.Pads():
        pad.SetNet(net("GND"))
    board.Add(mh)
    holes.append((round(hx - OX, 2), round(hy - OY, 2)))

# text note on the board
txt = pcbnew.PCB_TEXT(board)
txt.SetText("Rev 0.22: DC-005 jack or power over snake, MIDI thru, snake RJ45 (not Ethernet).")
txt.SetPosition(pcbnew.VECTOR2I(mm(x_edge_l), mm(OY + PCB_D + 6))); txt.SetLayer(pcbnew.Cmts_User)
board.Add(txt)

pcbnew.SaveBoard(f"{out}/axe-controller.kicad_pcb", board)
info = dict(PCB_W=PCB_W, PCB_D=PCB_D, PCB_X0=Dn.PCB_X0, holes=holes, jacks=jack_report,
            jack_depth=round(jack_depth, 2), devkit_row=25.4)
json.dump(info, open(f"{out}/board.json", "w"), indent=1)
print(json.dumps({k: v for k, v in info.items() if k != "jacks"}))
for j in jack_report:
    print(f'{j["label"]:9s} {j["ref"]:4s} x_in={j["x_in"]:6.2f} axis_x={j["axis_x"]:6.2f} front_y={j["front_y"]:5.2f} hole_h={j["hole_h"]:.1f}')
