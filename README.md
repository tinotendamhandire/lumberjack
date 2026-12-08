# Lumberjack

A DIY MIDI foot controller for the Fractal Axe-Fx II that stays in sync with the Axe instead of just firing commands:
preset names, which blocks are on, scenes, tempo, tuner and looper all show on the pedal.

- 21 footswitches (FX 1–7, scenes, tap/tuner, presets, banks) + 4 looper switches, an LED on each
- 240×64 LCD, 4 endless edit knobs, 2 expression pedals
- ESP32-S3, 5-pin DIN to the Axe, or one Cat5e "snake" cable that carries both MIDI directions and power

![The simulator running the firmware's code against a fake Axe](docs/images/ctl-sim.png)

*The Mac simulator (`tools/ctl-sim`) runs the same controller code the pedal will run. Here it's in demo mode against a
fake Axe that uses the preset names read from the real one: the LCD shows the preset, scene, tempo and blocks, the LEDs
show which blocks are on, and the panel on the right shows the link to the Axe.*

## Status

| Part | State |
| --- | --- |
| Protocol | Measured on a real Axe-Fx II Mark II: see [MEASUREMENTS](docs/MEASUREMENTS.md) and [PROTOCOL-NOTES](docs/PROTOCOL-NOTES.md) |
| Controller logic | Written and tested (`ctl-core` + `profile-axefx2`, 37 tests). After a preset press, the new preset's number, name, blocks and scene are all known 158–165 ms later (real Axe, over USB) |
| Mac simulator | Works against the real Axe or a fake one (`tools/ctl-sim`) |
| PCB | Rev 2.2 from JLCPCB, arriving 8 Dec 2026. Not tested on hardware yet |
| Chassis | Drawn (STEP, STL, DXF). Not cut yet |
| ESP32-S3 firmware | Not started. It needs the board |

## Hardware

![Board rev 2.2, routed](docs/images/pcb-rev2.2.png)

Two-layer board, 204 × 110 mm, 91 parts. Design notes, parts changes and the checks to do before power-up are in
[hardware/README.md](hardware/README.md).

<p>
  <img src="hardware/chassis/section.png" width="49%" alt="Wedge chassis, side section">
  <img src="hardware/chassis/top_sheet_flat.png" width="49%" alt="Top sheet flat pattern">
</p>

The chassis is a wedge with an 8° top: a 2 mm aluminium top sheet bent into a front lip and rear flange, printed sides,
two ribs and a 12 mm MDF base. The snake cable's pinout and the box at the Axe end are in [docs/HARDWARE.md](docs/HARDWARE.md).

## How the protocol was worked out

`axe-desk --proxy` sits between Axe-Edit and the Axe as a virtual MIDI port and logs every message in both directions.
The controller syncs the way Axe-Edit does: it turns on the Axe's push stream (0x08), loads presets by number (0x3C), and
re-reads the block list after anything changes. The raw logs are in `captures/`, and the tests replay two of them.

## Repository

```
crates/      libraries that go into the firmware (no_std)
  axe-proto/         MIDI byte parser + Axe-Fx II SysEx decoder
  ctl-core/          the controller: state machine, request queue, link supervisor, LCD + LED drawing
  profile-axefx2/    Axe-Fx II messages, plus a fake Axe for tests and the simulator
tools/       Mac programs
  axe-desk/          CLI: listen to the Axe, run test scripts, stress tests, the Axe-Edit proxy
  ctl-sim/           the pedal to scale on screen, running the firmware's own code
hardware/    KiCad project (rev 2.2), JLCPCB Gerbers in fab/, chassis in chassis/, generator scripts
docs/        measurements, protocol notes, firmware design, snake wiring
captures/    raw logs from the real Axe
scripts/     axe-desk test scripts
firmware/    sniffer-c3: the first ESP32-C3 sniffer (shelved; kept for its MIDI circuits)
```

## Build

Needs Rust (stable). From the repo root:

```sh
cargo test --workspace                     # decoder, controller against the fake Axe, capture replays
cargo run --release -p ctl-sim             # the simulator: see tools/ctl-sim/README.md
cargo run --release -p axe-desk -- --list  # the desk tool: see tools/axe-desk/README.md
```

Close Axe-Edit before connecting the simulator or axe-desk to the Axe. Axe-Edit pauses itself whenever something else
changes the Axe.
