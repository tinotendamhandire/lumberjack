# Punk Axe controller firmware: design (draft for review)

Status: **draft implementation exists** (`ctl-core`, `profile-axefx2`, `ctl-sim`; 20 Nov 2026 section at the end). Originally: Based on `MEASUREMENTS.md` and `PROTOCOL-NOTES.md` (19 Nov 2026).
Target: ESP32-S3, 5-pin DIN MIDI to the Axe-Fx II, 240×64 LCD, footswitches, 4 looper switches, 4 endless edit encoders.

## Goals
1. Footswitch control of presets, scenes, block bypass, X/Y, tuner, tap tempo and the looper, with the LCD and LEDs always showing the Axe's real state.
2. **A pure state-machine core** with no hardware, no clock reads and no allocation, so all of it is unit-tested on the Mac,
   including replaying the captures in `captures/`.
3. **A device-profile layer**, so the same core can drive other devices later. Axe-Fx II is the first profile.
4. Recovers on its own from cable pulls, Axe reboots and Axe-Edit connecting or quitting.

## Layers

```
┌──────────────────────────── fw-s3 (esp-hal) ─────────────────────────────┐
│ UART 31250 (DIN in/out) · footswitch GPIO + debounce · encoders · LCD    │
│ LEDs · timer → feeds Inputs to the core, carries out its Outputs          │
└──────────────┬───────────────────────────────────────────────▲───────────┘
               │ Input                                         │ Output
┌──────────────▼───────────────── ctl-core (no_std) ───────────┴───────────┐
│ Controller<P: Profile>                                                    │
│   ui state (pages, modes, held switches)   device model (DeviceState)     │
│   request queue (one outstanding, timeout, retry)   link supervisor       │
└──────────────┬───────────────────────────────────────────────▲───────────┘
               │ Command / bytes                               │ DeviceEvent
┌──────────────▼──────────── profile-axefx2 (uses axe-proto) ──┴───────────┐
│ encode(Command) → SysEx/CC bytes   decode(bytes) → DeviceEvent            │
│ sync plans: on_link_up, after_preset, after_scene, on_change_notice       │
└───────────────────────────────────────────────────────────────────────────┘
```

Crates in this repo: `axe-proto` (exists), `ctl-core`, `profile-axefx2`, `fw-s3`, and `ctl-sim`.
`ctl-sim` is a Mac build of the core plus the Axe profile over USB (midir), with the keyboard as footswitches and the
terminal as the LCD. It lets the whole controller be tested against the real Axe before any hardware exists.

## The core as a state machine

```rust
pub enum Input<'a> {
    Tick { now_ms: u32 },                 // from a 1–10 ms timer; the core never reads a clock itself
    Switch { id: u8, edge: Edge },        // Press / Release (debounced in fw); core derives tap/hold/double
    Encoder { id: u8, delta: i8 },
    MidiIn(&'a [u8]),                     // raw bytes; the core's MIDI parser (axe-proto::midi) frames them
}
pub enum Output<'a> {
    MidiOut(&'a [u8]),
    Led { id: u8, color: Rgb, blink: Blink },
    Lcd(&'a Screen),                      // whole-screen model; fw diffs and draws
}
impl<P: Profile> Controller<P> {
    pub fn step(&mut self, input: Input, out: &mut impl FnMut(Output));
}
```

Everything is fixed-size (`heapless`). Time comes only from `Tick`. Given the same inputs, it always produces the same outputs,
so a capture plus scripted switch presses makes a repeatable test.

### Device model (`DeviceState`, kept by the core, filled by the profile's events)
`link: Down | Syncing | Up`, `preset: Option<u16>`, `preset_name`, `scene: Option<u8>`, `blocks: Vec<Block, 32>`
(id, engaged, x/y, bypass CC), `tempo_bpm`, `beat_phase`, `tuner: Option<TunerReading>`, `looper: LooperState`,
`edited: bool`, `cpu_pct`. Each field is `Option`/"unknown" until read, and the LCD shows "–" rather than a stale value.

### Link supervisor
- **Down → Syncing:** at boot, and whenever **no tempo beat (0x10) has arrived for max(2 s, 3 beat periods)**. At 120 BPM a beat
  comes every 500 ms, at 30 BPM every 2 s, so the threshold has to follow the tempo. A 0x14 probe can confirm before re-syncing. Axe-Edit quitting sends 0x42, which silences the Axe,
  and this is how we notice and re-enable it.
- **Syncing:** run the profile's `on_link_up` plan. For the Axe that's 0x08 (stream on), 0x14, 0x0F, 0x0E (scene comes with it),
  0x2F (tempo), 0x23 01 (looper). 10 kB+ preset-name list is *not* part of link-up (see below).
- **Up:** follow pushes; re-sync parts of the state as events come in.

### Request queue
- At most **one request outstanding** (that's how Axe-Edit works too), next one about 10 ms after the reply. Timeout 250 ms, 2 retries, then drop
  and mark that field unknown.
- Duplicates are merged: a pending "read blocks" isn't queued twice.
- User actions jump the queue ahead of background reads.

## Axe-Fx II profile: behaviour from the measurements

| Situation | Plan |
|---|---|
| Preset switch (footswitch) | send `0x3C hi lo` (exact, no PC mapping, acked when loaded ~130–150 ms) → then 0x0F, 0x0E |
| Scene switch | send `0x29 n` (immediate ack) → 0x0E (bypass states differ per scene) |
| Block bypass toggle | send `0x02 blk 7F 01 v 01` (acked) → update the model from the echo; no full re-read |
| X/Y toggle | send `0x11 blk 0/1` → 0x0E |
| Pushed 0x14 (someone else changed preset) | 0x0F, 0x0E |
| Pushed 0x21 (scene or something else changed) | 0x29 7F, 0x0E |
| Tuner | CC15 127 + `0x38 00` on, CC15 0 off; show 0x0D readings, display throttled to ~10 Hz |
| Tap tempo | the Axe's tap CC (to be confirmed), read back with 0x2F |
| Looper | the Axe's looper CCs (to be confirmed); state from 0x23 pushes |
| Fallback (CC-only setups) | PC/CC are supported, but PC numbering is configurable on the Axe (it's off by one on this unit), so it's a profile setting |

Preset names for a browser page: `0x15 7F 7F` returns 384 × 40-byte messages, about 15 kB. That takes ~1 s over USB and **~5 s over DIN**,
so do it once in the background after link-up, store it in flash, and refresh only when the Axe reports a different preset-count/firmware.

### DIN timing budget (31250 baud ≈ 0.32 ms/byte)
Preset switch: 0x3C request 9 B (3 ms) + load ~140 ms + ack 10 B (3 ms) + 0x0F reply ~40 B (13 ms) + 0x0E reply up to ~160 B for 30 blocks (51 ms)
≈ **210 ms worst case** until the LCD shows the full block list. The name appears at ~160 ms. Switching itself is instant from the player's point of view.

## Coexistence with Axe-Edit
- Axe-Edit **pauses itself** when it sees changes it didn't make. That's expected, not a fault.
- When Axe-Edit quits, it sends 0x42 and the stream stops. The beat watchdog notices within 2 s and re-sends 0x08.
- **Untested:** whether the Axe sends replies to Axe-Edit's USB requests out of the DIN port too. Either way, the core treats any
  0x0F/0x0E/0x29 reply as fresh data, even one it didn't ask for, which is harmless.

## Testing plan
1. **ctl-core unit tests** on the Mac: switch gestures, queue/timeout/retry, link watchdog, model updates.
2. **Replay tests:** every `captures/*.log` turned into `Input::MidiIn` sequences. Assert the model ends at the state the log shows
   (e.g. `proxy-axe-edit.log` ends on 273 / scene 1 / Drive off).
3. **ctl-sim against the real Axe over USB**: same core and profile, footswitches on the keyboard.
4. **fw-s3 on hardware**: only the glue left to prove (UART, GPIO, LCD, LEDs).

## Profile trait (sketch)

```rust
pub trait Profile {
    type Cmd;                                    // device-specific command set (SelectPreset(u16), Bypass(blk, bool), …)
    fn decode(&mut self, sysex_or_msg: Event) -> Option<DeviceEvent>;
    fn encode(&self, cmd: &Self::Cmd, out: &mut Bytes) ;
    fn on_link_up(&self, plan: &mut Plan<Self::Cmd>);
    fn after(&self, ev: &DeviceEvent, plan: &mut Plan<Self::Cmd>);   // what to re-read after an event
    fn liveness(&self) -> Liveness;                                  // e.g. Beats { max_gap_ms: 2000 }
    fn capabilities(&self) -> Caps;                                   // scenes: 8, blocks: true, tuner: true, …
}
```

`DeviceEvent` is device-neutral (`PresetChanged{num,name?}`, `SceneChanged`, `BlocksChanged`, `Tempo`, `Beat`, `Tuner`, `Looper`, `Ack`, `ChangedSomething`),
so the UI layer never touches SysEx.

## Open questions for you
1. How many footswitches, and what's the default layout (e.g. 4 scenes + 4 block toggles, bank up/down)?
2. LED type: plain, bi-colour, or RGB (WS2812)? That decides how block colours and the beat flash work.
3. DIN only, or also USB-host to the Axe? The S3 can be a USB host, but Axe-Fx II USB-host compatibility is untested.
4. Should the controller ever save presets? (The current design never does.)
5. Which tap-tempo and looper CCs is your Axe set to (I/O → MIDI / CTRL)? I didn't change or read stored settings.

## Not done yet / known gaps
- Front-panel 0x21 behaviour while disconnected (needs someone at the Axe).
- What 0x47, 0x17, 0x35, 0x18, 0x1A and 0x1F/0x74–76 mean. The controller doesn't need any of them.
- Exact meaning of the 0x02 bypass value (0 = engaged is inferred from one example).


---

## Draft implementation (19 Nov 2026, afternoon)

The hardware layout was already designed in the earlier chat (the "Axe Control Simulator" artifact): 21 footswitches in a
7 × 3 grid (FX 1–7, SCN 1–6 + TAP, presets 1–5 + BANK −/+), 4 looper switches beside a 240×64 LCD, a 35 mm knob strip with
4 endless edit encoders, 2 expression pedals, an LED per switch. The code follows that layout (`crates/ctl-core/src/hw.rs`).

| Crate | What | Tests |
|---|---|---|
| `ctl-core` | no_std state machine: switch gestures (tap/hold), banks (wait/instant), scenes, FX bypass + X/Y, tap tempo, tuner, looper, edit knobs, settings menu, request queue (one outstanding, user actions first, merging), link supervisor (hello every 1 s, silence watchdog), 240×64 renderer with its own 5×7 font, LED colours (RGB, bicolour mapping) | queue and settings unit tests |
| `profile-axefx2` | Axe-Fx II encode/decode and sync plans from the measurements; `FakeAxe` that answers like the real one (140 ms load, stream after 0x08, SCENE after 0x0E, 0x21 after scene changes) | 18 controller-vs-fake tests (USB and DIN timing), 2 replays of real captures |
| `ctl-sim` | Mac app: the pedal to scale, same core + profile, real Axe over USB or the fake; DIN timing emulation; choice panel | run by hand, screenshots |

Preset switch, press to number + name + blocks + scene known: **158–165 ms on the real Axe over USB**; with the fake Axe, 169 ms USB and 213 ms with DIN timing.
Background name reads go at Axe-Edit's pace (30 ms) and only when nothing else is waiting; footswitch actions never wait behind them.

### Answers to the open questions (from the earlier layout and the user)
1. Footswitches: 21 + 4 looper, layout above. 2. LEDs: RGB in the earlier design; the simulator can show a bicolour build too.
3. DIN and USB host: **both** wanted. But an Axe-Fx II Mark II's USB only works after a host loads Fractal's FX2 chip firmware, and that USB path
   stalls one-way at random (MEASUREMENTS round 4). Recommendation: **DIN to the Axe-Fx II**; keep USB host for later devices that are plain USB MIDI.
4. Saving presets: not implemented (simulator choice "never" / "hold-to-save"). 5. Tap = CC14 (confirmed). Looper: see MEASUREMENTS.md.

### Not done
- `fw-s3` (esp-hal glue: UART, GPIO, encoders, LCD driver, WS2812). Needs the ESP Rust toolchain (a download) and hardware.
- Settings for FX-slot assignment live in the simulator only (the pedal's menu can't pick blocks yet).
- Expression pedal calibration, hold-to-save, scene names (the Axe-Fx II has none).

---

## Review (8 Dec 2026)

Checked against the captures and PROTOCOL-NOTES: the profile's encodings (0x3C high-first, block IDs and params
low-first, 3×7-bit values, the PC offset) match what Axe-Edit sends; tempo beats keep coming while the tuner is on, so the
silence watchdog is safe. Fixed, each with a test that fails without the fix:

- **Clock wrap.** Times are u32 ms (wrap after 49.7 days) but deadlines were compared with `>=`, so a deadline that
  straddled the wrap stalled the queue or the hello timer. Now `controller::reached()` compares by difference, the first
  input sets every deadline from the clock (it needn't start at 0), and `tick` keeps old deadlines pinned to `now`.
- **Stamping through presets** sent every press as a 140 ms load. Waiting preset and scene changes now merge into the
  latest press (5 presses in 75 ms: 2 loads instead of 5).
- **Same-preset reload** (front panel discards edits): the pushed 0x14 carried the same number and name, so nothing was
  re-read. It now re-reads blocks and the edited flag.
- **Settings from flash** took any byte; an out-of-range value now falls back to that key's default.
- **TUNER REF A** had no menu entry (now under DISPLAY); a test checks every setting is in the menu.

Still open (not bugs today):
- `Device::names` is 768 slots × about 34 bytes inside `Controller` (about 26 KB). On the S3 the controller must live in a `static`,
  not on the main task's stack.
- After our own 0x3C, a late 0x14 push now costs one extra 0x0E read (a few ms).

