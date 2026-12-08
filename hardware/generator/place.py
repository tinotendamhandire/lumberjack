"""Functional placement for routing (rev 0.2). Loads the board from pcb.py, keeps the jacks and
holes, and places everything else by circuit block. Coordinates are board-relative:
u = mm from the left edge, v = mm from the rear (jack) edge. Parts are picked by block and value,
never by reference, so adding parts doesn't break it. Run: python3 place.py <outdir>
"""
import sys, json, math, itertools
import pcbnew
import design as Dn

out = sys.argv[1]
board = pcbnew.LoadBoard(f"{out}/axe-controller.kicad_pcb")
parts = json.load(open(f"{out}/parts.json"))
info = json.load(open(f"{out}/board.json"))
F = {fp.GetReference(): fp for fp in board.GetFootprints()}
mm, tomm = pcbnew.FromMM, pcbnew.ToMM
X0 = 50.0 + Dn.PCB_X0          # KiCad x of the board's left edge (pcb.py: OX + PCB_X0)
Y0 = 50.0                      # KiCad y of the rear edge
W, D = info["PCB_W"], info["PCB_D"]

def bbox(fp):
    b = fp.GetBoundingBox(False, False)
    return tomm(b.GetX()) - X0, tomm(b.GetY()) - Y0, tomm(b.GetWidth()), tomm(b.GetHeight())

def place_tl(fp, u, v):
    bu, bv, bw, bh = bbox(fp)
    p = fp.GetPosition()
    fp.SetPosition(pcbnew.VECTOR2I(mm(tomm(p.x) + u - bu), mm(tomm(p.y) + v - bv)))

def landscape(fp, want=True):
    bu, bv, bw, bh = bbox(fp)
    if (bh > bw * 1.2) == want:
        fp.SetOrientationDegrees((fp.GetOrientationDegrees() + 90) % 360)

def sel(block=None, fpkey=None, value=None, tag=None):
    r = []
    for p in parts:
        if p["ref"] not in F or F[p["ref"]].IsLocked():
            continue
        if block and p["block"] != block: continue
        if fpkey and p["fpkey"] not in (fpkey if isinstance(fpkey, (list, tuple)) else [fpkey]): continue
        if value and not p["value"].startswith(value): continue
        if tag is not None and not (p["tag"] or "").startswith(tag): continue
        r.append(p["ref"])
    return r

placed, problems = set(), []
def pack(refs, u0, v0, u1, v1, gap=1.6, name=""):
    u, v, rowh = u0, v0, 0
    for r in refs:
        if r in placed:
            continue
        fp = F[r]; landscape(fp)
        bu, bv, bw, bh = bbox(fp)
        if u + bw > u1 and u > u0:
            u, v, rowh = u0, v + rowh + gap, 0
        place_tl(fp, u, v); placed.add(r)
        if v + bh > v1 + 0.01 or u + bw > u1 + 0.01:
            problems.append(f"{name}: {r} spills out of its zone")
        u += bw + gap; rowh = max(rowh, bh)

def put(ref, u, v, land=True):
    landscape(F[ref], land); place_tl(F[ref], u, v); placed.add(ref)

dec = set(sel(tag="dec:")) | set(sel(tag="lcd"))        # decoupling caps: placed last, at their chips

# ---- DevKit: sockets along the board, USB end at the left next to the USB jack
DK_U, DK_V, ROW = 46.0, 41.0, 25.4
for ref, v in zip(sel(fpkey="SOCK22"), (DK_V, DK_V + ROW)):
    F[ref].SetOrientationDegrees(270)
    F[ref].SetPosition(pcbnew.VECTOR2I(mm(X0 + DK_U + 21 * 2.54), mm(Y0 + v))); placed.add(ref)

# ---- power: behind the DC jack. The buck module sits on foam tape in the marked area, on wires.
_d, _c = sel("POWER", "D201"), sel("POWER", "CP8")   # rows: diode + cap, diode + cap, fuse + buck wires
pack([_d[0], _c[0], _d[1], _c[1]] + sel("POWER", "PTC") + sel("POWER", "WIRE4"), 9.5, 18.5, 42.0, 45.0, gap=1.2, name="power")
BUCK_AREA = (9.5, 43.0, 40.0, 62.0)
put(sel(value="DEBUG")[0], 12.0, 63.5)
# ---- MIDI: behind the three DIN jacks
pack(sel("MIDI", "DIP8") + sel("MIDI", ["R", "D35"]), 42.5, 18.5, 109.0, 38.6, name="midi")
# ---- knob filters under the DevKit, next to its encoder pins
pack(sel("KNOBS", ["SIP9", "C"]), 48.0, 44.5, 100.5, 63.5, name="knob filters")
# ---- pedals: behind the 1/4" jacks
pack(sel("PEDALS", ["R", "C"]), 113.5, 32.5, 201.0, 46.5, name="pedals")
# ---- expanders, stacked with room between them for their capacitors
for i, ref in enumerate(sel("INPUTS", "DIP28")):
    put(ref, 113.5, 49.0 + i * 16.5)
pack(sel("INPUTS", "SIP9") + sel("INPUTS", "R") + sel("INPUTS", "HDR10") + sel("INPUTS", "XH5"),
     153.0, 49.0, 184.0, 91.5, name="expander passives")
# ---- knob plugs and the snake header down the right edge
for i, ref in enumerate(sel("KNOBS", "XH5")):
    put(ref, 186.5, 49.0 + i * 8.6)
# ---- level shifters between the DevKit and the LCD header
hct = sel("LEVEL SHIFT", "DIP20")
put(hct[0], 47.0, 72.5); put(hct[1], 80.5, 72.5)
pack(sel("LEVEL SHIFT", "R"), 47.0, 89.0, 111.0, 93.0, name="level shift pulls")
# ---- LCD + LED passives
pack(sel("LEDS", "CP10") + sel("LCD", ["TRIM", "R", "SJ3", "SOT23"]) + sel("LEDS", "R"), 9.5, 70.0, 43.0, 94.0, name="lcd + led")
# ---- front edge: cables to the top plate, bottom-aligned
u = 9.5
for ref in sel("LCD", "IDC20") + sel("LCD", "XH2") + sel("LEDS", "XH3") + sel("SWITCHES"):
    fp = F[ref]; landscape(fp); bu, bv, bw, bh = bbox(fp)
    place_tl(fp, u, D - 1.2 - bh); placed.add(ref); u += bw + 2.2
if u > 173: problems.append("front row too long")
# ---- snake RJ45 at the front right, opening toward the front edge
rj = F[sel("MIDI", "RJ45")[0]]
def opening_dir(fp):
    pads = [p.GetPosition() for p in fp.Pads() if p.GetNumber() not in ("", "SH")]
    pc = (sum(p.x for p in pads) / len(pads), sum(p.y for p in pads) / len(pads))
    b = fp.GetBoundingBox(False, False); c = b.Centre()
    return (c.x - pc[0], c.y - pc[1])
for deg in (0, 90, 180, 270):
    rj.SetOrientationDegrees(deg)
    dx, dy = opening_dir(rj)
    if dy > abs(dx): break
bu, bv, bw, bh = bbox(rj)
place_tl(rj, 174.5, D - 0.6 - bh); placed.add(rj.GetReference())

# ---- decoupling: nearest free spot to each chip's supply pin
def pad_pos(fp, num):
    for p in fp.Pads():
        if p.GetNumber() == num:
            return tomm(p.GetPosition().x) - X0, tomm(p.GetPosition().y) - Y0
by_tag = {p["tag"]: p["ref"] for p in parts if p["tag"]}
def chip_pins(tag):
    key = tag.split(":", 1)[1] if ":" in tag else tag
    if key == "lcd":
        fp = F[sel("LCD", "IDC20")[0]]; return pad_pos(fp, "3"), pad_pos(fp, "2")
    fp = F[by_tag["ic:" + key]]
    v, g = {"opto": ("8", "5"), "hct_data": ("20", "10"), "hct_ctl": ("20", "10")}.get(key, ("9", "10"))
    return pad_pos(fp, v), pad_pos(fp, g)

def boxes(skip):
    return [(bu - 0.4, bv - 0.4, bu + bw + 0.4, bv + bh + 0.4) for r, fp in F.items() if r != skip and (r in placed or fp.IsLocked() or r.startswith("H"))
            for bu, bv, bw, bh in [bbox(fp)]] + [(BUCK_AREA[0], BUCK_AREA[1], BUCK_AREA[2], BUCK_AREA[3])]
dec_report = []
for ref in sorted(dec, key=lambda r: int(r[1:])):
    fp = F[ref]; tag = next(p["tag"] for p in parts if p["ref"] == ref)
    tv, tg = chip_pins(tag)
    obst = boxes(ref); best = None
    for deg in (0, 90, 180, 270):
        fp.SetOrientationDegrees(deg); fp.SetPosition(pcbnew.VECTOR2I(mm(X0), mm(Y0)))
        bu, bv, bw, bh = bbox(fp); p1 = pad_pos(fp, "1"); p2 = pad_pos(fp, "2")
        for i in range(-28, 29):
            for j in range(-28, 29):
                cu, cv = tv[0] + i * 0.5, tv[1] + j * 0.5
                a = (cu + bu, cv + bv, cu + bu + bw, cv + bv + bh)
                if a[0] < 1 or a[1] < 1 or a[2] > W - 1 or a[3] > D - 1: continue
                if any(a[0] < o[2] and o[0] < a[2] and a[1] < o[3] and o[1] < a[3] for o in obst): continue
                dv = math.hypot(cu + p1[0] - tv[0], cv + p1[1] - tv[1]); dg = math.hypot(cu + p2[0] - tg[0], cv + p2[1] - tg[1])
                cost = dv + 0.3 * dg
                if best is None or cost < best[0]: best = (cost, deg, cu, cv, dv, dg)
    assert best, f"no room for {ref}"
    fp.SetOrientationDegrees(best[1]); fp.SetPosition(pcbnew.VECTOR2I(mm(X0 + best[2]), mm(Y0 + best[3]))); placed.add(ref)
    dec_report.append((ref, tag, round(best[4], 1), round(best[5], 1)))

# ---- silkscreen: buck module area and short labels on the hand-wired connectors
def silk_rect(u0, v0, u1, v1):
    s = pcbnew.PCB_SHAPE(board); s.SetShape(pcbnew.SHAPE_T_RECT)
    s.SetStart(pcbnew.VECTOR2I(mm(X0 + u0), mm(Y0 + v0))); s.SetEnd(pcbnew.VECTOR2I(mm(X0 + u1), mm(Y0 + v1)))
    s.SetLayer(pcbnew.F_SilkS); s.SetWidth(mm(0.15)); board.Add(s)
def silk_text(t, u, v, size=1.0):
    x = pcbnew.PCB_TEXT(board); x.SetText(t); x.SetLayer(pcbnew.F_SilkS)
    x.SetTextSize(pcbnew.VECTOR2I(mm(size), mm(size))); x.SetTextThickness(mm(0.15))
    x.SetHorizJustify(pcbnew.GR_TEXT_H_ALIGN_LEFT)
    x.SetPosition(pcbnew.VECTOR2I(mm(X0 + u), mm(Y0 + v))); board.Add(x)
silk_rect(*BUCK_AREA)
silk_text("BUCK MODULE on foam tape", BUCK_AREA[0] + 1.5, BUCK_AREA[1] + 3)
silk_text("wires: IN+  GND  5V  GND", BUCK_AREA[0] + 1.5, BUCK_AREA[1] + 6)
silk_text("set to 5.0V BEFORE fitting chips", BUCK_AREA[0] + 1.5, BUCK_AREA[1] + 9, 0.9)
silk_text("DC 9-18V CENTRE NEG (or via snake)", 9.0, 18.0, 0.9)
LABELS = [("DEBUG", "3V3 GND EN IO0 TX RX"), ("LCD 240x64", "LCD"), ("LCD backlight", "BL A K"), ("LED chain", "LED 5V D G"),
          ("Row 1", "ROW1"), ("Row 2", "ROW2"), ("Row 3", "ROW3"), ("Looper", "LOOP"), ("GAIN knob 1", "KNOB1"),
          ("GAIN knob 2", "KNOB2"), ("GAIN knob 3", "KNOB3"), ("GAIN knob 4", "KNOB4"), ("SNAKE RJ45", "SNAKE: NOT ETHERNET, POWER ON 1 2 7 8"),
("I2C", "I2C 5V 3V3 G SDA SCL"), ("SPARE IO", "SPARE 3V3 G A4-7 B4-7"),
          ("Buck module", "IN+ G 5V G")]
for p in parts:
    for prefix, label in LABELS:
        if p["value"].startswith(prefix) and p["ref"] in F:
            val = F[p["ref"]].Value(); val.SetText(label); val.SetLayer(pcbnew.F_SilkS); val.SetVisible(True)
            val.SetTextSize(pcbnew.VECTOR2I(mm(0.8), mm(0.8))); val.SetTextThickness(mm(0.12))
            bu, bv, bw, bh = bbox(F[p["ref"]])
            val.SetPosition(pcbnew.VECTOR2I(mm(X0 + bu + bw / 2), mm(Y0 + bv - 0.9)))
            val.SetTextAngleDegrees(0)

missing = [r for r in F if r not in placed and not F[r].IsLocked() and not r.startswith("H")]
bx = [(r, *bbox(fp)) for r, fp in F.items()]
ov = [(a[0], b[0]) for a, b in itertools.combinations(bx, 2)
      if a[1] < b[1] + b[3] - 0.05 and b[1] < a[1] + a[3] - 0.05 and a[2] < b[2] + b[4] - 0.05 and b[2] < a[2] + a[4] - 0.05]
outside = [r for r, u, v, w, h in bx if not r.startswith("J") and (u < 0.5 or v < 0.5 or u + w > W - 0.5 or v + h > D - 0.5)]
pcbnew.SaveBoard(f"{out}/axe-controller.kicad_pcb", board)
print("problems:", problems, "| not placed:", missing, "| outside:", outside)
print("overlaps:", ov)
print("decoupling (ref, chip, mm to supply pin, mm to ground pin):", dec_report)
