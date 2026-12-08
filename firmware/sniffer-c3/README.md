# Axe-Fx II MIDI sniffer (ESP32-C3 SuperMini) — shelved

**Status:** shelved and never compiled. The Mac proxy in `tools/axe-desk --proxy` replaced it as the way to watch the
Axe's traffic. Kept for its MIDI IN/OUT circuits, which the final pedal reuses (see `docs/HARDWARE.md`).

Originally step one of the Punk Axe controller: a breadboard gadget that listens to your Axe-Fx II and prints, in plain English, everything it sends: preset names and numbers, the effect blocks in each preset and whether they're on, scenes, tempo, tuner readings and looper status. It proves the MIDI link and the Axe's message formats work before the real controller is built.

It uses the shared decoder in `crates/axe-proto`. It isn't part of the Cargo workspace because it builds for RISC-V
with its own toolchain (`rust-toolchain.toml`, `.cargo/config.toml`).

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

# then, from this folder, with the SuperMini plugged in by USB-C
cd firmware/sniffer-c3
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
cargo test -p axe-proto     # from the repo root
```

Ten tests check the checksum against Fractal's documented example, the request bytes against ones known to work with the Axe, and the decoding of block lists, names, numbers, scenes, tuner and looper messages.

## Source of the message formats

Fractal Audio wiki, "MIDI SysEx" page, Axe-Fx II section: https://wiki.fractalaudio.com/wiki/index.php?title=MIDI_SysEx
