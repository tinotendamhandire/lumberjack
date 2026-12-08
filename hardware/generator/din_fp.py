"""5-pin DIN (generic SDS-50J clone; this layout from the seller drawing, 8 Nov 2026)
Old note: CUI SDS-50J 5-pin DIN, right angle, from the SDS-J datasheet (rev 02/13/2020), page 3.

Local frame: the mating face points -Y and sits on Y=0. Earth tabs 2.5 behind the face,
plastic pegs 7.5, pins 3-2-1 at 12.5 and 5/4 at 15.0 (datasheet chain 2.5 / 5.0 / 10.0 / 12.5).
Socket centre is 10.0 above the board.
"""
import sys

def pad(num, x, y, drill, size, kind="thru_hole", shape="circle"):
    layers = '"*.Cu" "*.Mask"' if kind == "thru_hole" else '"*.Cu" "*.Mask"'
    return f'  (pad "{num}" {kind} {shape} (at {x} {y}) (size {size} {size}) (drill {drill}) (layers {layers}))'

def line(x1, y1, x2, y2, layer, w):
    return f'  (fp_line (start {x1} {y1}) (end {x2} {y2}) (stroke (width {w}) (type solid)) (layer "{layer}"))'

def rect(x1, y1, x2, y2, layer, w):
    return "\n".join([line(x1, y1, x2, y1, layer, w), line(x2, y1, x2, y2, layer, w),
                      line(x2, y2, x1, y2, layer, w), line(x1, y2, x1, y1, layer, w)])

out = ['(footprint "DIN-5_CUI_SDS-50J_Horizontal" (version 20221018) (generator axe_controller)',
       '  (layer "F.Cu")',
       '  (descr "5-pin 180deg DIN, right angle, generic SDS-50J clone (AliExpress drawing 8 Nov 2026). Face on Y=0 pointing -Y, socket centre 9.7mm above PCB, 15.2 deep")',
       '  (tags "DIN MIDI SDS-50J")',
       '  (attr through_hole)',
       '  (fp_text reference "REF**" (at 0 -2) (layer "F.SilkS") (effects (font (size 1 1) (thickness 0.15))))',
       '  (fp_text value "DIN-5" (at 0 17.5) (layer "F.Fab") (effects (font (size 1 1) (thickness 0.15))))',
       rect(-10.0, 0.0, 10.0, 3.2, "F.Fab", 0.1),          # front plate 20 wide
       rect(-8.5, 3.2, 8.5, 15.2, "F.Fab", 0.1),           # body, 15.2 deep overall
       rect(-10.5, -0.5, 10.5, 16.3, "F.CrtYd", 0.05),
       line(-10.1, -0.1, 10.1, -0.1, "F.SilkS", 0.12),
       pad("1", -7.5, 12.5, 1.5, 2.2), pad("2", 0, 12.5, 1.5, 2.2), pad("3", 7.5, 12.5, 1.5, 2.2),
       pad("4", -5.0, 14.7, 1.5, 2.2), pad("5", 5.0, 14.7, 1.5, 2.2),
       pad("SH", -5.0, 2.5, 1.5, 2.2), pad("SH", 5.0, 2.5, 1.5, 2.2),
       ')']
open(sys.argv[1], "w").write("\n".join(out) + "\n")
