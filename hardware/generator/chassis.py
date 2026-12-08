"""Chassis prototype: printed sides (STEP/STL), flat patterns (DXF) for the bent aluminium
parts and the MDF base, and a STEP assembly. Reads the board placement from board.json.
Run: python3 chassis.py <outdir>
"""
import sys, os, math, json
import cadquery as cq
import ezdxf
import design as Dn

out = sys.argv[1]
os.makedirs(f"{out}/chassis", exist_ok=True)
B = json.load(open(f"{out}/board.json"))
T, R, K = Dn.T_AL, Dn.BEND_R, Dn.K

def ba(a): return math.radians(a) * (R + K * T)
def ossb(a): return (R + T) * math.tan(math.radians(a) / 2)
def bd(a): return 2 * ossb(a) - ba(a)

INSERT_D, INSERT_DEPTH = 4.0, 6.0      # M3 heat-set insert pilot (check your insert's spec)
log = []

# ------------------------------------------------------------------ sides (printed, identical pair)
D, HF, HB = Dn.D, Dn.H_F, Dn.H_B
side = (cq.Workplane("YZ").polyline([(0, 0), (D, 0), (D, HB), (0, HF)]).close()
        .extrude(Dn.T_SIDE))                              # X = thickness, Y = depth (z), Z = height
# CadQuery YZ workplane: local x -> global Y, local y -> global Z. So global Y = chassis z, global Z = chassis y.
cx = Dn.T_SIDE / 2
side_inserts = dict(bottom=[30.0, D / 2, D - 30.0], top_s=Dn.TOP_SCREW_S, front_y=22.0,
                    rear_y=[20.0, HB - 30.0])
for z in side_inserts["bottom"]:
    side = side.cut(cq.Workplane("XY").center(cx, z).circle(INSERT_D / 2).extrude(INSERT_DEPTH))
for s in side_inserts["top_s"]:
    z = s * Dn.COS - T                       # along the slope from the top sheet's front corner
    zt = HF + z * Dn.TAN
    n = cq.Vector(0, -Dn.TAN, 1).normalized()  # outward normal of the sloped top edge
    hole = (cq.Workplane(cq.Plane(origin=(cx, z, zt), xDir=(1, 0, 0), normal=(0, n.y, n.z)))
            .circle(INSERT_D / 2).extrude(-INSERT_DEPTH))
    side = side.cut(hole)
side = side.cut(cq.Workplane("XZ", origin=(0, 0, 0)).center(cx, side_inserts["front_y"])
                .circle(INSERT_D / 2).extrude(-INSERT_DEPTH))
for y in side_inserts["rear_y"]:
    side = side.cut(cq.Workplane("XZ", origin=(0, D, 0)).center(cx, y).circle(INSERT_D / 2).extrude(INSERT_DEPTH))
cq.exporters.export(side, f"{out}/chassis/side_x2.step")
cq.exporters.export(side, f"{out}/chassis/side_x2.stl", tolerance=0.05)
log.append(f"Side: {D:.1f} deep, {HF:.1f} high at the front, {HB:.1f} at the back, {Dn.T_SIDE:.0f} thick. "
           f"{3 + 4 + 1 + 2} M3 insert holes, all centred in the thickness so one part prints for both sides.")

# ------------------------------------------------------------------ DXF helpers
def new_dxf():
    doc = ezdxf.new("R2010", setup=True)
    doc.units = ezdxf.units.MM
    for name, col in (("CUT", 7), ("HOLES", 1), ("BEND", 5), ("NOTES", 3), ("TBC", 6)):
        doc.layers.add(name, color=col)
    return doc, doc.modelspace()

def circle(msp, x, y, d, layer="HOLES"): msp.add_circle((x, y), d / 2, dxfattribs={"layer": layer})
def rect(msp, x0, y0, x1, y1, layer="CUT", r=0.0):
    if r <= 0:
        msp.add_lwpolyline([(x0, y0), (x1, y0), (x1, y1), (x0, y1)], close=True, dxfattribs={"layer": layer})
    else:
        pts = [(x0 + r, y0, 0), (x1 - r, y0, 0.4142), (x1, y0 + r, 0), (x1, y1 - r, 0.4142),
               (x1 - r, y1, 0), (x0 + r, y1, 0.4142), (x0, y1 - r, 0), (x0, y0 + r, 0.4142)]
        msp.add_lwpolyline(pts, format="xyb", close=True, dxfattribs={"layer": layer})
def bend(msp, x0, x1, y, label):
    msp.add_line((x0, y), (x1, y), dxfattribs={"layer": "BEND", "linetype": "DASHED"})
    msp.add_text(label, height=3, dxfattribs={"layer": "NOTES"}).set_placement((x0 + 2, y + 1.5))
def note(msp, x, y, text, h=3.5, layer="NOTES"):
    msp.add_text(text, height=h, dxfattribs={"layer": layer}).set_placement((x, y))

# ------------------------------------------------------------------ top sheet
A1, A2 = 90 - Dn.THETA, 90 + Dn.THETA
L1 = HF + T - 1.0                    # front lip, OML, stops 1mm above the MDF
L2 = Dn.TOP_LEN
L3 = Dn.REAR_FLANGE
flat = L1 + L2 + L3 - bd(A1) - bd(A2)
def v_top(s): return L1 - bd(A1) + s           # flat position of a point s along the top from its front corner
W = Dn.W
doc, msp = new_dxf()
rect(msp, 0, 0, W, flat)
bend(msp, 0, W, L1 - ossb(A1) + ba(A1) / 2, f"BEND UP {A1:.0f} deg (front lip), R{R:.0f} inside")
bend(msp, 0, W, v_top(L2 - ossb(A2)) + ba(A2) / 2, f"BEND DOWN {A2:.0f} deg (rear flange)")
xi = lambda x_in: x_in + Dn.T_SIDE
for name, x, s in Dn.switches():
    circle(msp, xi(x), v_top(s), Dn.HOLE_SW)
    circle(msp, xi(x), v_top(s + Dn.LED_DS), Dn.HOLE_LED)
for x, s in Dn.KNOBS:
    circle(msp, xi(x), v_top(s), Dn.HOLE_KNOB, "TBC")
mx, ms, mw, mh = Dn.LCD_MODULE
ww, wh = Dn.LCD_WINDOW
cxl, csl = mx + mw / 2, ms + mh / 2
rect(msp, xi(cxl - ww / 2), v_top(csl - wh / 2), xi(cxl + ww / 2), v_top(csl + wh / 2), "TBC", r=2.0)
for x, s in Dn.LCD_FRAME_HOLES:
    circle(msp, xi(x), v_top(s), Dn.HOLE_M3)
for s in Dn.TOP_SCREW_S:                         # countersunk M3 into the side inserts
    for x in (Dn.T_SIDE / 2, W - Dn.T_SIDE / 2):
        circle(msp, x, v_top(s), Dn.HOLE_M3); circle(msp, x, v_top(s), 6.5, "NOTES")
for x in (Dn.T_SIDE / 2, W - Dn.T_SIDE / 2):     # front lip into the side front inserts
    circle(msp, x, side_inserts["front_y"] - 1.0, Dn.HOLE_M3)
RIVNUT_X = [100.0, W / 2, W - 100.0]
for x in RIVNUT_X:                               # rear flange into rivnuts in the rear panel
    circle(msp, x, flat - L3 / 2 + 0.5, Dn.HOLE_M3)
note(msp, 5, -10, f"TOP SHEET  {W:.0f} x {flat:.1f}  2mm 5052-H32, K={K}, R{R:.0f}. Viewed from the top (outside). "
     "Magenta = TBC, check against real parts before cutting.")
doc.saveas(f"{out}/chassis/top_sheet_flat.dxf")
log.append(f"Top sheet flat: {W:.0f} x {flat:.1f}. Lip {L1:.0f}, top {L2:.0f}, rear flange {L3:.0f} (outside mould lines).")

# ------------------------------------------------------------------ rear bracket (rear panel + floor flange for the PCB)
HV = HB                                   # vertical OML height, MDF top to the underside of the top sheet
F = Dn.BASE_FLANGE
flatR = HV + F - bd(90)
doc, msp = new_dxf()
# outline: vertical full width, floor flange only between the sides, relief notches at the bend.
# Drawing is the OUTSIDE view: x_flat = W - X, y_flat = height above the bottom (flange hangs below y=0).
vb = HV - ossb(90)                        # bend zone starts this far down from the top edge
relief = Dn.T_SIDE
def fy(v): return HV - v                  # v measured down from the top edge -> drawing y
pts = [(0, fy(0)), (W, fy(0)), (W, fy(vb + ba(90) + 0.5)), (W - relief, fy(vb + ba(90) + 0.5)),
       (W - relief, fy(flatR)), (relief, fy(flatR)), (relief, fy(vb + ba(90) + 0.5)), (0, fy(vb + ba(90) + 0.5))]
msp.add_lwpolyline(pts, close=True, dxfattribs={"layer": "CUT"})
bend(msp, relief, W - relief, fy(vb + ba(90) / 2), "BEND 90 deg (floor flange goes forward, inside)")
def xr(x_chassis): return W - x_chassis
def v_vert(y): return fy(HV - y)                  # height above the MDF -> drawing y (= y)
for j in B["jacks"]:
    X = xi(j["x_in"])
    hole = j["hole"]; yv = v_vert(j["hole_h"])
    if hole[0] == "round":
        circle(msp, xr(X), yv, hole[1], "TBC" if j["kind"] != "DIN" else "HOLES")
    else:
        rect(msp, xr(X) - hole[1] / 2, yv - hole[2] / 2, xr(X) + hole[1] / 2, yv + hole[2] / 2, "TBC", r=1.5)
    note(msp, xr(X) - 6, yv + 10, j["label"], 2.5)
E = Dn.ETHERCON                                   # EtherCON feedthrough (NE8FDP), patched to the board's RJ45
EX, EY = xr(xi(E["x_in"])), v_vert(E["y"])
circle(msp, EX, EY, E["d"], "TBC")
circle(msp, EX - E["dx"], EY + E["dy"], E["hole"], "TBC"); circle(msp, EX + E["dx"], EY - E["dy"], E["hole"], "TBC")
note(msp, EX - 12, EY + 20, "ETHERCON NE8FDP", 2.5)
for y in side_inserts["rear_y"]:
    for X in (Dn.T_SIDE / 2, W - Dn.T_SIDE / 2):
        circle(msp, xr(X), v_vert(y), Dn.HOLE_M3)
for x in RIVNUT_X:
    circle(msp, xr(x), fy(L3 / 2 - 0.5), Dn.HOLE_RIVNUT_M3)
def v_floor(dist_from_rear_outer):                 # forward distance from the rear panel's outer face
    return fy(HV - bd(90) + dist_from_rear_outer)
rear_outer_z = D + T
board_rear_z = D - Dn.PCB_EDGE_GAP
for hx, hy in B["holes"]:                          # PCB standoffs
    X = xi(hx); z = board_rear_z - hy
    circle(msp, xr(X), v_floor(rear_outer_z - z), Dn.HOLE_M3)
for X in (240.0, 375.0, W - 25.0):                  # screws down into the MDF, clear of the PCB
    circle(msp, xr(X), v_floor(F - 25), 4.5)
note(msp, 5, fy(flatR) - 10, f"REAR BRACKET  {W:.0f} x {flatR:.1f}  2mm 5052. Viewed from OUTSIDE (behind). "
     "Rivnut holes M3 (5.0). Magenta = jack holes TBC: hold the real jacks to the panel first.")
doc.saveas(f"{out}/chassis/rear_bracket_flat.dxf")
log.append(f"Rear bracket flat: {W:.0f} x {flatR:.1f}. Panel {HV:.1f} high, floor flange {F:.0f} carries the PCB on {Dn.STANDOFF:.0f}mm standoffs.")

# ------------------------------------------------------------------ ribs (x2, identical)
z0, z1 = Dn.RIB_Z
RF = 15.0                                          # floor flange of the rib
doc, msp = new_dxf()
top_y = lambda z: Dn.underside(z) - 0.5            # 0.5 below the top sheet so it never props it up
# flat: y=0 at the flange's free edge; bend zone, then the web whose OML height is top_y(z)
fs = RF - ossb(90)                                 # straight part of the flange
def wy(z): return RF + top_y(z) - bd(90)           # web top edge in the flat
msp.add_lwpolyline([(z0, 0), (z1, 0), (z1, wy(z1)), (z0, wy(z0))], close=True, dxfattribs={"layer": "CUT"})
bend(msp, z0, z1, fs + ba(90) / 2, "BEND 90 deg")
RIB_HOLES = (z0 + 20, (z0 + z1) / 2, z1 - 20)
for z in RIB_HOLES:
    circle(msp, z, fs / 2, 4.5)
note(msp, z0, -12, f"RIB x2  2mm 5052. Web runs front to back at x_in {Dn.RIB_X_IN}; top edge follows the {Dn.THETA:.0f} deg slope.")
doc.saveas(f"{out}/chassis/rib_flat_x2.dxf")

# ------------------------------------------------------------------ MDF base
DB = D + 2 * T
doc, msp = new_dxf()
rect(msp, 0, 0, W, DB)
def zb(z): return DB - (z + T)                     # drawing y: front edge at the bottom of the sheet
for z in side_inserts["bottom"]:
    for X in (Dn.T_SIDE / 2, W - Dn.T_SIDE / 2):
        circle(msp, X, z + T, Dn.HOLE_M3); circle(msp, X, z + T, 6.5, "NOTES")
for x_in in Dn.RIB_X_IN:
    for z in (z0 + 20, (z0 + z1) / 2, z1 - 20):
        circle(msp, xi(x_in) + 7.5, z + T, 2.5, "NOTES")   # pilot for wood screws through the rib flange
for X in (25.0, W - 25.0):
    for z in (25.0, DB - 25.0):
        circle(msp, X, z, 20.0, "NOTES")                    # rubber feet
note(msp, 5, -10, f"MDF BASE  {W:.0f} x {DB:.1f} x {Dn.T_MDF:.0f}. Viewed from the TOP, front edge at the bottom. "
     "Countersink the side screws from underneath. Seal or paint all faces.")
doc.saveas(f"{out}/chassis/mdf_base.dxf")

# ------------------------------------------------------------------ 3D assembly (simple solids, for checking fit)
def box(x0, y0, z0, x1, y1, z1):      # chassis coords (X across, Y up, Z back) -> CQ (X, Y=z, Z=y)
    return cq.Workplane("XY").box(x1 - x0, z1 - z0, y1 - y0, centered=False).translate((x0, z0, y0))
asm = cq.Assembly()
asm.add(box(0, -Dn.T_MDF, -T, W, 0, D + T), name="mdf", color=cq.Color(0.55, 0.42, 0.3))
asm.add(side, name="side_L", color=cq.Color(0.15, 0.15, 0.15))
asm.add(side.translate((W - Dn.T_SIDE, 0, 0)), name="side_R", color=cq.Color(0.15, 0.15, 0.15))
# top: sloped plate + lip + flange
top = (cq.Workplane("YZ").polyline([(-T, HF), (D + T, HF + (D + 2 * T) * Dn.TAN), (D + T, HF + (D + 2 * T) * Dn.TAN + T),
                                    (-T, HF + T)]).close().extrude(W))
lip = box(0, 1.0, -T, W, HF + T, 0)
flg = box(0, HB - L3 + T, D + T, W, HB + T, D + 2 * T)
top = top.union(lip).union(flg)
for name, x, s in Dn.switches():
    z = s * Dn.COS - T
    top = top.cut(cq.Workplane("XY").center(xi(x), z).circle(Dn.HOLE_SW / 2).extrude(200))
asm.add(top, name="top", color=cq.Color(0.75, 0.75, 0.78, 0.55))
rear = box(0, 0, D, W, HV, D + T).union(box(Dn.T_SIDE, 0, D - F + T, W - Dn.T_SIDE, T, D))
asm.add(rear, name="rear_bracket", color=cq.Color(0.7, 0.7, 0.72))
for x_in in Dn.RIB_X_IN:
    rib = (cq.Workplane("YZ").polyline([(z0, 0), (z1, 0), (z1, top_y(z1)), (z0, top_y(z0))]).close()
           .extrude(T).translate((xi(x_in), 0, 0)))
    asm.add(rib, name=f"rib_{int(x_in)}", color=cq.Color(0.7, 0.7, 0.72))
pcb_y = T + Dn.STANDOFF
px0 = xi(B["PCB_X0"]); pz1 = board_rear_z; pz0 = pz1 - B["PCB_D"]
asm.add(box(px0, pcb_y, pz0, px0 + B["PCB_W"], pcb_y + Dn.PCB_T, pz1), name="pcb", color=cq.Color(0.1, 0.45, 0.2))
for j in B["jacks"]:
    w = Dn.JACK_TYPES[j["kind"]]["width"]; hh = 2 * Dn.JACK_TYPES[j["kind"]]["h"]
    X = xi(j["x_in"])
    asm.add(box(X - w / 2, pcb_y + Dn.PCB_T, D - 28, X + w / 2, pcb_y + Dn.PCB_T + hh, D),
            name=f"jack_{j['ref']}", color=cq.Color(0.2, 0.2, 0.2))
# footswitch bodies (30mm below the top) to check clearance
clear = []
for name, x, s in Dn.switches():
    z = s * Dn.COS - T
    yt = Dn.underside(z)
    asm.add(cq.Workplane("XY").center(xi(x), z).circle(6).extrude(35).translate((0, 0, yt - 35)),
            name=f"sw_{name}", color=cq.Color(0.8, 0.8, 0.8))
    clear.append((name, round(yt - 35, 1)))
asm.save(f"{out}/chassis/assembly.step")

# clearance checks: switch bodies vs the PCB's tallest parts (assume 22mm above the PCB top)
pcb_top_parts = pcb_y + Dn.PCB_T + 22.0
over_pcb = []
for name, x, s in Dn.switches():
    z = s * Dn.COS - T
    X = xi(x)
    if px0 - 8 < X < px0 + B["PCB_W"] + 8 and pz0 - 8 < z < pz1:
        over_pcb.append((name, round(Dn.underside(z) - 35 - pcb_top_parts, 1)))
log.append(f"Lowest switch body bottom: {min(c[1] for c in clear):.1f}mm above the MDF (front row).")
log.append("Switches above the PCB, clearance to 22mm-tall parts: " + (", ".join(f"{n} {c}mm" for n, c in over_pcb) or "none"))
json.dump(dict(log=log, D=D, HF=HF, HB=HB, top_flat=flat, rear_flat=flatR, base=(W, DB)),
          open(f"{out}/chassis/summary.json", "w"), indent=1)
print("\n".join(log))
