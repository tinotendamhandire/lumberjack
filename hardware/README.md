# Axe-FX II foot controller: board rev 2.2 (24 Nov 2026)

Rev 2.2 replaces rev 2.1 in `axe-controller-v0.4`. **Order this one.**

## What changed from rev 2.1

| Change | Detail |
| --- | --- |
| DC jack footprint | Now KiCad's `BarrelJack_Horizontal`: plated 1.0 x 3.0mm slots for the generic **DC-005** jack sold on AliExpress (blade pins). Rev 2.1 had CUI PJ-102AH round 1.6mm holes, which the DC-005 blades won't go through. Same position, centre height (6.5mm) and rear-panel hole. |
| Jacks checked against listings | DIN: the JCD "DS-5-01" listing shows the same drawing the footprint was built from. USB-B: standard 12.1 x 16.5mm right-angle body. DC: DC-005 drawing (6.2mm pin pitch, side pin 4.7mm) fits the slots. |
| Re-routed | 100% routed, 114 vias, 0 broken nets. |

## What changed from rev 2 (in rev 2.1)

| Change | Detail |
| --- | --- |
| Snake pinout | Now matches `docs/HARDWARE.md` in this repo: RJ45 1+7 = +V in, 2+8 = GND, 3/6 = MIDI in (shared with the DIN IN jack: use one or the other), 4/5 = MIDI out (33R from 3V3 on 4, 10R from TX on 5). Shield to GND at the pedal end. |
| Power over the snake | The pedal can now be powered from the snake box. The DC jack stays as a backup. Each input has its own 1N5822 (3A Schottky), both feed one 1.0A-hold polyfuse, then the buck. Still one 5V rail. |
| Snake spare header | Removed (pins 4/5/7/8 are now used). |
| Input cap | 100uF 25V on the buck input. |
| Wider power tracks | Input, 9V and 5V tracks are 0.8mm (were 0.6mm). 3V3 and GND stay 0.6mm. |
| Buck area | 30 x 19mm, big enough for a Pololu D24V22F5 (17.8mm square). |
| Silkscreen | "SNAKE: NOT ETHERNET, POWER ON 1 2 7 8" beside the RJ45; DC jack label says "or via snake". |

## Board

- 203.9 x 110mm, two layers, 91 parts, 116 nets.
- Routed with Freerouting 1.9.0 (autoroute only, 120 passes). 100% routed, 114 vias, ground pour on both layers.
- KiCad 7 DRC: 0 unconnected, 0 clearance errors. `generator/gaps.py` also finds 0 broken nets. Left over: library-path,
  silkscreen and thermal-relief warnings only.
- Rules: signals 0.25mm, 3V3/GND 0.6mm, input/9V/5V 0.8mm, clearance 0.2mm, vias 0.6/0.3, copper to edge 0.5mm.
- The snake's +V runs 238mm of 0.8mm track to the diodes: about 0.15V drop at 1A.
- Run DRC in KiCad 10 before ordering. Nothing here has been tested on hardware.

`fab/axe-controller-rev2.2-jlcpcb.zip` is ready to upload: 2 layers, 1.6mm, 1oz, HASL lead-free. The DC jack uses 3 plated slots (1.0mm wide); JLCPCB handles these at no extra cost, but check the slots show in their Gerber viewer.

## Parts list changes from rev 2

| Qty | Part | Note |
| --- | --- | --- |
| -1 | 1N5819 | Replaced by two 1N5822 |
| +2 | 1N5822 (3A Schottky, DO-201AD) | One per input |
| -1 / +1 | Polyfuse 500mA hold -> Bourns MF-RHT100 (1.0A hold) | |
| +1 | 100uF 25V electrolytic, 8mm | Buck input |
| -1 | JST-XH 5-pin | Snake spare header gone |
| | Buck module | 2.5A recommended now (e.g. Pololu D24V22F5); set to 5.0V |

## Differences from the sniffer README (on purpose)

- The README suggests a 1.5A polyfuse. The board uses **1.0A hold**: the +V side of the snake is two 24 AWG Cat5e conductors,
  and 1A keeps them comfortable. After the diode and the buck, that is about 1.5A at 5V from a 9V supply and about 2A from 12V.
- The README has one diode; the board has two (one per input), so the DC jack and the snake can't feed each other.

## Check before ordering or cutting

1. **Power budget.** From a 9V supply the fuse allows about 1.5A at 5V, so 25 RGB LEDs at full white (~1.5A) plus the
   rest is too much. Keep the firmware's LED brightness cap on. Use a 12V isolated supply of at least 1.5A for headroom.
2. **Set the buck module to 5.0V** before any chip goes in.
3. **Jack heights** on the rear panel are still estimates, except the DINs (9.7mm from the seller's drawing).
4. **RJ45 jack.** Buy one that matches the RJHSE-5380 footprint, with no magnetics (stage 2).
7. **DC-005 jack.** The drawing gives 6.2mm between the two in-line pins; the slots are at 6.0mm and 1mm wide, so blades fit, but check one jack drops in before soldering.
5. **Snake safety.** Label both ends. Power is on pins 1/2/7/8: never plug either end into a network switch, a computer or
   the Axe's MFC port. Wire the snake box exactly as in `docs/HARDWARE.md` in this repo.
6. **S4 knob board pinout** is still a 5-pin placeholder.

The chassis drawings are unchanged from rev 2 (the RJ45 and every rear-panel jack are in the same place).

## Rebuilding

`PASSES=120 generator/route.sh out` rebuilds everything: footprint, schematic, board, placement, routing, import, DRC and the
connectivity check. It needs KiCad 7's Python, Java, xvfb and Freerouting 1.9.0.
