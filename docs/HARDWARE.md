# Final pedal hardware: one cable (EtherCon)

One shielded Cat5e/Cat6 cable from the pedal to a small box next to the Axe carries **both MIDI directions and the pedal's
power**. The box plugs into the Axe's MIDI IN and MIDI OUT with two short DIN leads, and the plug-pack plugs into the box.
Nothing else runs to the pedal.

The pedal's board and chassis are in `hardware/` (see `hardware/README.md`); its RJ45 uses this pinout.

```
 PEDAL                          one Cat5e/Cat6 cable                  BOX (next to the Axe)
 EtherCon jack  ═══════════════════════════════════════════════════  EtherCon/RJ45 jack ──┬── DIN lead → Axe MIDI IN
 (MIDI in/out circuits,                                                                    ├── DIN lead ← Axe MIDI OUT
  5 V regulator)                                                                           └── DC socket ← plug-pack
```

## Pin use (T568B colours; same at both ends)

| RJ45 pin | Wire | Carries |
|---|---|---|
| 1 | orange/white | +V (power) |
| 2 | orange | GND (power) |
| 3 | green/white | MIDI **from** the Axe: DIN pin 4 side |
| 6 | green | MIDI **from** the Axe: DIN pin 5 side |
| 4 | blue | MIDI **to** the Axe: DIN pin 4 side |
| 5 | blue/white | MIDI **to** the Axe: DIN pin 5 side |
| 7 | brown/white | +V (power, second pair) |
| 8 | brown | GND (power, second pair) |
| shell | shield | pedal chassis/GND at the **pedal end only** |

Each MIDI direction has its own twisted pair, and the power uses the other two pairs (go and return in each pair).

## Inside the pedal

The MIDI IN/OUT circuits are the sniffer's (`firmware/sniffer-c3/README.md`, "Wiring"); only the socket changes.

```
 MIDI IN (from the Axe):   RJ45 pin 3 ──[220Ω]──┬── 6N138 pin 2      (1N4148 across pins 2-3, stripe to pin 2)
                           RJ45 pin 6 ──────────┴── 6N138 pin 3      6N138 output to the S3's UART RX (sniffer circuit)

 MIDI OUT (to the Axe):    3V3 ──[33Ω]── RJ45 pin 4
                           UART TX ─[10Ω]── RJ45 pin 5

 POWER:   RJ45 pins 1+7 ──[1.5 A polyfuse]──[Schottky diode, e.g. SS34]──┬── 100 µF ── GND
                                                                          └── 5 V buck module (2.5 A, e.g. Pololu D24V22F5)
          RJ45 pins 2+8 ── GND                                              └── 5 V to the S3 board, LEDs, LCD, 6N138 pin 8
```

- The diode protects against a reversed plug-pack; the polyfuse protects the cable if something shorts.
- The 6N138 still keeps the pedal electrically separate from the Axe's MIDI OUT.

## Inside the box

```
 RJ45 pin 4 ──── DIN plug pin 4  ┐  lead labelled "TO AXE MIDI IN"
 RJ45 pin 5 ──── DIN plug pin 5  ┘  (DIN pin 2 not connected)

 RJ45 pin 3 ──── DIN plug pin 4  ┐  lead labelled "FROM AXE MIDI OUT"
 RJ45 pin 6 ──── DIN plug pin 5  ┘  (DIN pin 2 not connected: no ground path to the pedal)

 DC socket + ──── RJ45 pins 1 and 7
 DC socket − ──── RJ45 pins 2 and 8
 Cable shield: not connected in the box (it's grounded at the pedal end)
```

No other parts. A 2.1 mm DC socket wired **centre-negative** takes a normal guitar-pedal power supply.

## Power supply and cable
- **Plug-pack:** 9 V (or 12 V) DC, **isolated output**, at least 1.5 A. An isolated output on a pedalboard supply is ideal.
  Isolation and grounding the shield at one end only keep the Axe and the pedal out of a ground loop.
- **Budget:** ESP32-S3 ~0.25 A, LCD backlight ~0.2 A, 25 RGB LEDs up to ~1.5 A at full white. The firmware's LED brightness
  setting caps that, and only a few LEDs are fully lit at once.
- **Cable drop:** with both power pairs, a 10 m Cat5e loses ~0.4 V at 0.5 A (~0.8 V at 1 A); the 5 V regulator doesn't care.
  Cat6 (23 AWG) is a little better. Use shielded cable (STP/FTP) with EtherCon on the pedal end.

## Warnings
- **This is not Ethernet.** There's power on pins 1/2/7/8. Never plug either end into a network switch, router or computer,
  and label both jacks.
- It's **not compatible with Fractal's MFC-101 / XA-1 adapters** unless you rewire it to their pinout (not checked here).
- The Axe doesn't supply power through its MIDI sockets for this; the plug-pack in the box does.
