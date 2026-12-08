"""Side section through the chassis at the PCB (left half), drawn from design.py + board.json."""
import sys, json, math
import matplotlib
matplotlib.use("Agg")
import matplotlib.pyplot as plt
from matplotlib.patches import Polygon, Rectangle
import design as Dn

out = sys.argv[1]
B = json.load(open(f"{out}/board.json"))
T = Dn.T_AL; D = Dn.D; HF = Dn.H_F; HB = Dn.H_B
fig, ax = plt.subplots(figsize=(13, 5.2), dpi=150)
INK, QUIET, ACC = "#222222", "#888888", "#c0392b"

def poly(pts, fc, ec=INK, lw=0.8, alpha=1.0, z=1):
    ax.add_patch(Polygon(pts, closed=True, fc=fc, ec=ec, lw=lw, alpha=alpha, zorder=z))

poly([(-T, -Dn.T_MDF), (D + T, -Dn.T_MDF), (D + T, 0), (-T, 0)], "#c8a27a")                     # MDF
poly([(0, 0), (D, 0), (D, HB), (0, HF)], "#3a3a3a", alpha=0.18, ec=QUIET)                       # printed side (behind)
top = [(-T, HF), (D + T, HF + (D + 2 * T) * Dn.TAN)]
poly([(-T, 1), (0, 1), (0, HF), (D + T, HF + (D + T) * Dn.TAN), (D + T, HB - Dn.REAR_FLANGE + T),
      (D + 2 * T, HB - Dn.REAR_FLANGE + T), (D + 2 * T, HB + T + 0.3), (-T, HF + T)], "#b0b6bd")   # top sheet (thin)
poly([(D, 0), (D + T, 0), (D + T, HB), (D, HB)], "#8e959c")                                       # rear panel
poly([(D - Dn.BASE_FLANGE + T, 0), (D, 0), (D, T), (D - Dn.BASE_FLANGE + T, T)], "#8e959c")       # floor flange
pz1 = D - Dn.PCB_EDGE_GAP; pz0 = pz1 - B["PCB_D"]; py = T + Dn.STANDOFF
poly([(pz0, py), (pz1, py), (pz1, py + Dn.PCB_T), (pz0, py + Dn.PCB_T)], "#2e7d4f")              # PCB
for hz in (pz1 - B["holes"][0][1], pz1 - B["holes"][2][1]):
    poly([(hz - 2.5, T), (hz + 2.5, T), (hz + 2.5, py), (hz - 2.5, py)], "#d4af37")              # standoffs
din_h = Dn.JACK_TYPES["DIN"]["h"]
poly([(D - 16, py + Dn.PCB_T), (D, py + Dn.PCB_T), (D, py + Dn.PCB_T + 2 * din_h + 1), (D - 16, py + Dn.PCB_T + 2 * din_h + 1)],
     "#111111", alpha=0.85)                                                                       # MIDI DIN
poly([(pz0 + 30, py + Dn.PCB_T), (pz0 + 92, py + Dn.PCB_T), (pz0 + 92, py + Dn.PCB_T + 22), (pz0 + 30, py + Dn.PCB_T + 22)],
     "#2e7d4f", alpha=0.25, ec="#2e7d4f")                                                         # tallest parts envelope
ax.text(pz0 + 61, py + 14, "parts ≤ 22mm\n(DevKit, caps)", ha="center", va="center", fontsize=7, color="#1d5236")
# LCD module under the window (s = 190..255 along the slope)
ms0, ms1 = Dn.LCD_MODULE[1], Dn.LCD_MODULE[1] + Dn.LCD_MODULE[3]
def zs(s): return s * Dn.COS - T
def ys(s): return Dn.underside(zs(s))
lcd = [(zs(ms0), ys(ms0) - 3), (zs(ms1), ys(ms1) - 3), (zs(ms1), ys(ms1) - 14), (zs(ms0), ys(ms0) - 14)]
poly(lcd, "#9bbf3a", alpha=0.9)
ax.text((zs(ms0) + zs(ms1)) / 2, ys((ms0 + ms1) / 2) - 9, "LCD", ha="center", va="center", fontsize=7)
# switch bodies (35mm below the top) for each row + looper
for label, s in (("row 3", Dn.ROWS_S[3]), ("row 2", Dn.ROWS_S[2]), ("row 1", Dn.ROWS_S[1]), ("looper*", Dn.LOOPER[0][1])):
    z = zs(s); yt = Dn.underside(z)
    lp = label.startswith("looper")
    ax.add_patch(Polygon([(z - 6, yt - 35), (z + 6, yt - 35), (z + 6, yt), (z - 6, yt)], closed=True,
                         fc="none" if lp else "#d9d9d9", ec=QUIET if lp else INK, ls="--" if lp else "-", lw=0.8, zorder=4 if lp else 1))
    ax.text(z, yt - 39, label, ha="center", va="top", fontsize=7, color=QUIET)
    ax.add_patch(plt.Circle((z, yt + T + 6), 6, fc="#cfcfcf", ec=INK, lw=0.6, zorder=3))
# rib (dashed outline)
z0, z1 = Dn.RIB_Z
ax.plot([z0, z0, z1, z1], [0, Dn.underside(z0) - 0.5, Dn.underside(z1) - 0.5, 0], ls="--", lw=0.8, color=ACC)
ax.text((z0 + z1) / 2, 8, "rib (x2, between switch columns)", ha="center", fontsize=7, color=ACC)

def dim(x0, y0, x1, y1, text, off=(0, 0), rot=0):
    ax.annotate("", (x0, y0), (x1, y1), arrowprops=dict(arrowstyle="<->", lw=0.6, color=INK))
    ax.text((x0 + x1) / 2 + off[0], (y0 + y1) / 2 + off[1], text, ha="center", va="center", fontsize=7.5,
            rotation=rot, bbox=dict(fc="white", ec="none", pad=0.6))
dim(-14, 0, -14, HF, f"{HF:.0f}", rot=90)
dim(D + 14, 0, D + 14, HB, f"{HB:.1f}", rot=90)
dim(0, -Dn.T_MDF - 21, D, -Dn.T_MDF - 21, f"{D:.1f} side depth")
dim(-T, HF + 22, D + T, HF + 22 + (D + 2 * T) * Dn.TAN, f"{Dn.TOP_LEN:.0f} along the top, {Dn.THETA:.0f}°", off=(0, 7), rot=Dn.THETA)
dim(pz0, -Dn.T_MDF - 7, pz1, -Dn.T_MDF - 7, f"PCB {B['PCB_D']:.1f} deep x {B['PCB_W']:.0f} wide")
ax.text(D + 4, py + Dn.PCB_T + din_h + 30, "jacks through\nthe rear panel", fontsize=7, ha="left")
ax.text(D * 0.02, HF + 40, "front", fontsize=8, color=QUIET); ax.text(D * 0.9, HB + 30, "back", fontsize=8, color=QUIET)
ax.text(-T, -Dn.T_MDF - 31,
        "Section at the PCB side. Grey = 2mm aluminium (top + lip + rear flange; rear panel + floor flange). "
        "Brown = 12mm MDF. Light grey = printed side behind.\n*Looper switches (dashed) sit beside the LCD and right of the board, "
        "so neither clashes with them.",
        fontsize=7, color=QUIET, va="top")
ax.set_xlim(-30, D + 40); ax.set_ylim(-Dn.T_MDF - 52, HB + 45)
ax.set_aspect("equal"); ax.axis("off")
ax.set_title("Wedge chassis, side section: every part fits under the 8° top", fontsize=11, loc="left", color=INK)
plt.tight_layout()
plt.savefig(f"{out}/chassis/section.png", bbox_inches="tight", facecolor="white")
