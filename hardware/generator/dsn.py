"""Export the placed board to Specctra DSN: signals 0.25mm, power 0.6mm, high-current input/5V 0.8mm."""
import sys, re, pcbnew
out = sys.argv[1]
b = pcbnew.LoadBoard(f"{out}/axe-controller.kicad_pcb")
pcbnew.ExportSpecctraDSN(b, f"{out}/route/board.dsn")
s = open(f"{out}/route/board.dsn").read()
i = s.index('(class kicad_default ""'); j = s.index('(wiring')
nets = re.search(r'\(class kicad_default ""(.*?)\(circuit', s[i:j], re.S).group(1).split()
power = {'+3V3', 'GND', 'LCD_LEDA', 'LCD_LEDK'}
heavy = {'+5V', '+9V', 'PWR_OR', 'PWR_JACK', 'PWR_SNAKE'}
def block(name, ns, w):
    return (f'(class {name} "" ' + ' '.join(ns) + '\n      (circuit\n        (use_via Via[0-1]_600:300_um)\n      )\n'
            f'      (rule\n        (width {w})\n        (clearance 200.1)\n      )\n    )\n    ')
s = s[:i] + block('kicad_default', [n for n in nets if n not in power | heavy], 250) + \
    block('power', [n for n in nets if n in power], 600) + block('heavy', [n for n in nets if n in heavy], 800) + ')\n  ' + s[j:]
open(f"{out}/route/axe-controller.dsn", "w").write(s)
