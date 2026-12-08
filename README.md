# Axe-Fx II MIDI sniffer (ESP32-C3 SuperMini)

Step one of the Punk Axe controller: a breadboard gadget that listens to your Axe-Fx II and prints, in plain English, everything it sends: preset names and numbers, the effect blocks in each preset and whether they're on, scenes, tempo, tuner readings and looper status. It proves the MIDI link and the Axe's message formats work before the real controller is built.

```
axe-sniffer/
  axe-proto/   message parser + Axe-Fx II decoder (shared with the real firmware later; has tests)
  sniffer/     the ESP32-C3 program
```

## Parts

| Part | Notes |
| --- | --- |
| ESP32-C3 SuperMini | One of yours |
| 6N138 optocoupler | Jaycar or Altronics. Keeps the Axe and the ESP32 electrically separate |
| 1N4148 diode | Small signal diode, protects the 6N138 |
| Resistors | 220Ω, 1kΩ, 33Ω, 10Ω (and 10kΩ, optional) |
| 2× 5-pin DIN sockets | The ones you salvaged from the S4 |
| Breadboard, jumper wires, 2 MIDI cables | |

## Wiring

DIN socket pins are numbered **1, 4, 2, 5, 3 from left to right** looking at the back (solder side) of the socket, with the gap at the top. Pin 2 is the middle one. Check against your socket's markings; some have the numbers moulded in.

### MIDI IN (Axe MIDI OUT → this socket → GPIO20)

```
 DIN pin 4 ──[220Ω]──┬───────── 6N138 pin 2 (anode)
                     │
                  1N4148     (stripe/cathode towards pin 2)
                     │
 DIN pin 5 ──────────┴───────── 6N138 pin 3 (cathode)
 DIN pin 2: not connected on the input

 6N138 pin 8 ── 5V   (SuperMini "5V" pin, powered from USB)
 6N138 pin 5 ── GND
 6N138 pin 6 ──┬── GPIO20
               └──[1kΩ]── 3V3
 6N138 pin 7 ──[10kΩ]── GND   (optional: makes the output switch faster)
 6N138 pins 1 and 4: not connected
```

The 6N138 runs from 5V, which it's designed for, but its output is pulled up to **3.3V**, so GPIO20 never sees more than 3.3V. Don't pull pin 6 up to 5V: that would damage the ESP32.

6N138 pin 1 is marked with a dot or notch. Pins go 1-4 down one side and 5-8 back up the other.

### MIDI OUT (GPIO21 → this socket → Axe MIDI IN)

This is optional for a first test: without it you'll still see tempo and tuner messages. With it, the sniffer can ask the Axe for preset names and block lists.

```
 3V3 ────[33Ω]──── DIN pin 4
 GPIO21 ─[10Ω]──── DIN pin 5
 GND ───────────── DIN pin 2 (cable shield)
```

These are the MIDI spec's resistor values for 3.3V senders.

### Cables

- Axe **MIDI OUT** → your MIDI IN socket
- Your MIDI OUT socket → Axe **MIDI IN**

## The final pedal: one cable (EtherCon)

One shielded Cat5e/Cat6 cable from the pedal to a small box next to the Axe carries **both MIDI directions and the pedal's
power**. The box plugs into the Axe's MIDI IN and MIDI OUT with two short DIN leads, and the plug-pack plugs into the box.
Nothing else runs to the pedal.

```
 PEDAL                          one Cat5e/Cat6 cable                  BOX (next to the Axe)
 EtherCon jack  ═══════════════════════════════════════════════════  EtherCon/RJ45 jack ──┬── DIN lead → Axe MIDI IN
 (MIDI in/out circuits,                                                                    ├── DIN lead ← Axe MIDI OUT
  5 V regulator)                                                                           └── DC socket ← plug-pack
```

### Pin use (T568B colours; same at both ends)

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

### Inside the pedal

The MIDI circuits are the same as above; only the socket changes.

```
 MIDI IN (from the Axe):   RJ45 pin 3 ──[220Ω]──┬── 6N138 pin 2      (1N4148 across pins 2-3, stripe to pin 2)
                           RJ45 pin 6 ──────────┴── 6N138 pin 3      6N138 output to the S3's UART RX, as above

 MIDI OUT (to the Axe):    3V3 ──[33Ω]── RJ45 pin 4
                           UART TX ─[10Ω]── RJ45 pin 5

 POWER:   RJ45 pins 1+7 ──[1.5 A polyfuse]──[Schottky diode, e.g. SS34]──┬── 100 µF ── GND
                                                                          └── 5 V buck module (2.5 A, e.g. Pololu D24V22F5)
          RJ45 pins 2+8 ── GND                                              └── 5 V to the S3 board, LEDs, LCD, 6N138 pin 8
```

- The diode protects against a reversed plug-pack; the polyfuse protects the cable if something shorts.
- The 6N138 still keeps the pedal electrically separate from the Axe's MIDI OUT.

### Inside the box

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

### Power supply and cable
- **Plug-pack:** 9 V (or 12 V) DC, **isolated output**, at least 1.5 A. An isolated output on a pedalboard supply is ideal.
  Isolation and grounding the shield at one end only keep the Axe and the pedal out of a ground loop.
- **Budget:** ESP32-S3 ~0.25 A, LCD backlight ~0.2 A, 25 RGB LEDs up to ~1.5 A at full white. The firmware's LED brightness
  setting caps that, and only a few LEDs are fully lit at once.
- **Cable drop:** with both power pairs, a 10 m Cat5e loses ~0.4 V at 0.5 A (~0.8 V at 1 A); the 5 V regulator doesn't care.
  Cat6 (23 AWG) is a little better. Use shielded cable (STP/FTP) with EtherCon on the pedal end.

### Warnings
- **This is not Ethernet.** There's power on pins 1/2/7/8. Never plug either end into a network switch, router or computer,
  and label both jacks.
- It's **not compatible with Fractal's MFC-101 / XA-1 adapters** unless you rewire it to their pinout (not checked here).
- The Axe doesn't supply power through its MIDI sockets for this; the plug-pack in the box does.

## Axe-Fx II settings

1. **Back up your presets with Axe-Edit first.**
2. On the Axe, go to **I/O → MIDI**. Set the realtime SysEx option to send **all** (tuner and tempo). The exact label depends on your firmware version.
3. Note your Axe's **firmware version** (it's shown on boot) so we can compare with what the sniffer reports.

## Flashing

On your computer:

```bash
# one-time setup
rustup target add riscv32imc-unknown-none-elf
cargo install espflash

# then, from the sniffer folder, with the SuperMini plugged in by USB-C
cd sniffer
cargo run --release
```

`cargo run` builds, flashes and opens the serial monitor. Quit the monitor with Ctrl+C. To watch again later without reflashing: `espflash monitor`.

If flashing fails, hold **BOOT**, tap **RESET**, release BOOT, then try again.

## What you should see

```
==== Axe-Fx II MIDI sniffer ====
[    1.500] > firmware version           F0 00 01 74 03 08 0E F7
[    1.503] > looper status on           ...
[    1.531] < FIRMWARE 18.08
[    1.560] < PRESET NUMBER 13
[    1.590] < PRESET NAME "PLEXI CRUNCH" (12 chars)
[    1.640] < BLOCKS 9 in preset
    [ON ] Amp 1                  id 106  X  bypass CC  37  X/Y CC 100
    [off] Delay 1                id 112  X  bypass CC  47  X/Y CC  -
    ...
[    1.660] < SCENE 1 (raw 0)
[    2.012] < TEMPO beat, about 120 BPM
```

Every Axe message is also printed as raw hex (`< raw F0 00 ...`). Turn that off with `PRINT_RAW_HEX` in `src/main.rs`.

**Things to try:**

- Change presets on the Axe's front panel: you should get a front-panel-change message, then a fresh name and block list.
- Bypass a block or change scene on the Axe.
- Turn on the tuner and play: tuner lines appear about 4 times a second (the Axe sends far more; the totals line counts them all).
- Press **BOOT** on the SuperMini to resend all the requests.

**Please send me** a copy of the log after doing those things, especially the tuner lines (with notes you know are in tune, sharp and flat) and anything marked `OTHER`, `BAD CHECKSUM` or `!`. The Fractal docs don't explain the tuner's scale, so your log is how we'll calibrate the needle.

## Troubleshooting

| You see | Likely cause |
| --- | --- |
| `No MIDI bytes yet` | Cables swapped (Axe OUT must go to your IN), DIN pins 4 and 5 swapped, 6N138 orientation, or missing pull-up on pin 6 |
| `UART receive error` | Noise or a loose wire on the MIDI IN side |
| Tempo but no replies to requests | MIDI OUT side: check the 33Ω/10Ω wiring and the cable into the Axe's MIDI IN |
| `The Axe says it's model 0x06` | It's an XL. Change `MODEL` in `src/main.rs` |
| `BAD CHECKSUM` now and then on tuner lines | Normal; other builders report the odd corrupt tuner message. Constant bad checksums mean a wiring problem |

## Testing the decoder without hardware

```bash
cd axe-proto
cargo test
```

Ten tests check the checksum against Fractal's documented example, the request bytes against ones known to work with the Axe, and the decoding of block lists, names, numbers, scenes, tuner and looper messages.

## Source of the message formats

Fractal Audio wiki, "MIDI SysEx" page, Axe-Fx II section: https://wiki.fractalaudio.com/wiki/index.php?title=MIDI_SysEx
