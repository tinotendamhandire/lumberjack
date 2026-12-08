# Punk Axe: a DIY MIDI foot controller for the Axe-Fx II

A floor controller (21 footswitches, 4 looper switches, a 240×64 LCD, 4 edit knobs, 2 expression pedals) that stays in
sync with an Axe-Fx II. The protocol work was done on a Mac by sitting between Axe-Edit and the Axe and logging every
message; the controller's logic is a hardware-free Rust core that runs both in a Mac simulator and, later, on an ESP32-S3.

## Layout

```
Cargo.toml              workspace (crates/ and tools/)
crates/
  axe-proto/            MIDI byte parser + Axe-Fx II SysEx decoder (no_std)
  ctl-core/             the controller: state machine, request queue, link supervisor, LCD + LED drawing (no_std)
  profile-axefx2/       Axe-Fx II messages for ctl-core, plus a fake Axe for tests and the simulator's demo mode
tools/
  axe-desk/             Mac CLI: listen to the Axe, run timed test scripts, stress tests, and the Axe-Edit proxy
  ctl-sim/              Mac app: the pedal to scale, running ctl-core + profile-axefx2 against the real or fake Axe
hardware/               the pedal's PCB (KiCad, board rev 2.2: order this one) and chassis (STEP, STL, DXF):
  fab/                  JLCPCB-ready Gerber zip
  chassis/              assembly.step, sides, flat patterns for the top sheet, ribs, bracket and MDF base
  generator/            Python scripts that rebuild the schematic, board, routing and chassis
firmware/
  sniffer-c3/           shelved ESP32-C3 sniffer (not in the workspace; own RISC-V toolchain). Has the MIDI circuits
docs/
  MEASUREMENTS.md       what was measured on the real Axe (latencies, stream behaviour, stress results)
  PROTOCOL-NOTES.md     how Axe-Edit talks to the Axe, message by message
  FIRMWARE-DESIGN.md    the controller design and the state of the implementation
  HARDWARE.md           the one-cable (EtherCon) snake: pinout, pedal end, box end
captures/               raw logs from the real Axe; two are replayed by the tests
scripts/                axe-desk test scripts (--script) and mark.sh (drops a marker into a proxy log)
```

## Build and test

```sh
cargo test --workspace                     # 37 tests: decoder, core, controller against the fake Axe, capture replays
cargo run --release -p ctl-sim             # the simulator (see tools/ctl-sim/README.md)
cargo run --release -p axe-desk -- --list  # the desk tool (see tools/axe-desk/README.md)
```

The ESP32-S3 firmware (`fw-s3` in the design) isn't started; it needs the ESP Rust toolchain and the hardware.
