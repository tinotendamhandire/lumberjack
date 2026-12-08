import sys, cadquery as cq, ezdxf
from ezdxf.addons.drawing import matplotlib as dxfmpl
out = sys.argv[1]
for name in ["top_sheet_flat", "rear_bracket_flat", "rib_flat_x2", "mdf_base"]:
    doc = ezdxf.readfile(f"{out}/chassis/{name}.dxf")
    dxfmpl.qsave(doc.modelspace(), f"{out}/chassis/{name}.png", bg="#ffffff", dpi=200)
asm = cq.importers.importStep(f"{out}/chassis/assembly.step")
for nm, d in [("iso", (-1.2, -1.6, 1.0)), ("side", (1, 0, 0)), ("rear", (0, 1, 0.15))]:
    cq.exporters.export(asm, f"{out}/chassis/view_{nm}.svg",
        opt={"width": 1400, "height": 900, "projectionDir": d, "showHidden": False, "strokeWidth": 0.4})
