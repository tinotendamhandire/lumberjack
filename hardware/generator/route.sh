#!/bin/bash
# full board pipeline: footprint -> schematic -> board -> placement -> route -> import + DRC
set -e
cd "$(dirname "$0")"
OUT=${1:-out}
python3 din_fp.py $OUT/axe-controller.pretty/DIN-5_CUI_SDS-50J_Horizontal.kicad_mod
python3 gen.py $OUT > /dev/null
python3 pcb.py $OUT > /dev/null
python3 place.py $OUT
mkdir -p $OUT/route
cp $OUT/axe-controller.kicad_pcb $OUT/route/placed_unrouted.kicad_pcb
python3 dsn.py $OUT
# Freerouting 1.9.0, autoroute only (-mt 0 skips its optimiser). 2.1 can save a stale, incomplete board.
xvfb-run -a java -jar ${FREEROUTING:-/home/claude/fr/freerouting-1.9.0.jar} -de $OUT/route/axe-controller.dsn -do $OUT/route/axe-controller.ses \
  -mp ${PASSES:-60} -mt 0 > $OUT/route/fr.log 2>&1
python3 ses_import.py $OUT $OUT/route/axe-controller.ses
python3 gaps.py $OUT/axe-controller.kicad_pcb | tail -1   # independent check: must say 0 broken nets
