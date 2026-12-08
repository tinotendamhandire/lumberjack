# Axe-Fx II measurements, 19 Nov 2026

Firmware 29.04, USB, axe-desk `--hello --follow --beats --raw` with Axe-Edit closed.
Full log: `captures/2026-11-19-front-panel-follow.log`.

## Preset number byte order: fixed and confirmed
Preset 273 arrives as `14 02 11` = 2×128 + 17 = 273 (high 7 bits first). The old decoder would print 2178.
Every number printed in the session (271–277, 287) matches the Axe.

## Latency: preset change to number + name + blocks + scene
- 27 changes. Time from the Axe's preset-number push until name, blocks and scene were all in: **24–30 ms** (median 28).
  46 ms once at startup, when requests were queued behind the hello.
- Each request gets its reply in **3–5 ms** over USB. Most of the 25 ms is axe-desk's own 20 ms gap between requests.
- **The Axe sends SCENE by itself right after every BLOCKS reply.** So "number push → ask name → ask blocks" is enough; the separate scene request is redundant.
- Not measured: time from your press to the number push (nothing on the Mac sees the press). Many pushes land on a 500 ms grid
  (…393 / …893 ms), so the Axe seems to batch change notifications. Expect up to ~0.5 s from a front-panel press. A MIDI program change from the controller may behave differently; that's untested.
- Turning the wheel fast: the Axe pushed only the presets it landed on (e.g. 277 → 287 with nothing between).
- On 5-pin DIN at 31250 baud, add about 0.32 ms per byte: around 12 ms for a 6-block list, about 50 ms for a 30-block one.

## Front-panel change (0x21) after a firmware request (0x08)
- 0x08 was sent at startup. **Preset changes never produced 0x21.** They produced the 0x14 preset-number push.
- **7 × 0x21 arrived during the scene step (171.9–175.9 s), and no scene message (0x29) came with them.** A front-panel scene change is announced only as 0x21,
  so the controller must ask for the scene (0x29 7F) when 0x21 arrives. Which presses produced which of the 7 wasn't recorded.
- Not tested: whether 0x21 appears *without* a prior 0x08 (`--skip-fw` is there for that).

## Tempo beats (0x10) during preset changes
- The stream never stops and no beat is lost or doubled. The new preset's tempo takes over from the next beat
  (273 = 322 ms ≈ 186 BPM; 274–277 = 500 ms = 120 BPM).
- At each change, one gap is irregular (the beat phase restarts): 527–599 ms, or a short 211–241 ms going into a faster preset.
- A controller BPM display should reset its average on a preset change. axe-desk's 8-beat average smeared it (118.3, 119.2 BPM).

## Also found
- **Nothing comes over USB until a host sends a request.** In listen-only mode, 0 bytes arrived in 10 s, even with presets changing
  (also checked with a separate Core MIDI program). After one request, tempo, pushes and so on all flow.
  Guess, not proven: Axe-Edit sends 0x42 (disconnect) when it quits. The controller should send a request at power-up anyway.
- The looper reports position 0x7F when stopped. The decoder prints it as "127%"; it should mean "no position".

---

# Round 2 (19 Nov, afternoon): stream control, MIDI control, Axe-Edit via proxy

Scripts in `scripts/`, logs in `captures/`. Run with `desk/target/release/axe-desk --script tests/<file>.txt [--beats] [--raw]`.
The Axe was left as found: preset 273, scene 1, Drive 1 bypassed on X, no unsaved edits, disconnected (`captures/2026-11-19-restore.log`).

## What turns the USB stream on and off (`stream-wake.log`)
- **0x42 (disconnect) turns it off** and is answered with `64 42 00` (OK).
- **0x08 (firmware version) turns it on.** Tempo beats, looper status, preset-number pushes and 0x21 only flow after a 0x08.
- 0x14, 0x0F, 0x29 7F, 0x0E and 0x23 are answered normally while disconnected, but **none of them restarts the stream**.
- **Axe-Edit sends 0x42 when it quits** (seen through the proxy). That explains this morning's silence.
- Looper-status notifications (0x23 01) stay enabled across a 0x42/0x08 cycle until 0x23 00 turns them off.

## 0x21 without a prior 0x08
- While disconnected (after 0x42, no 0x08), a scene change by CC34 produced **no 0x21 and no other message**. A program change produced no 0x14 push either.
- After 0x08, scene changes by CC34 *or* by SysEx `0x29 n` each produced one 0x21. So 0x21 is gated by the same connected state.
  It isn't front-panel-only: it means "something changed that I didn't push a specific message for".
- Not tested: front-panel button presses while disconnected (needs someone at the Axe).

## Program change (channel 1)
- **Mapping is off by one on this Axe:** bank select CC0 = 2 plus PC 16 loads preset **273** (= 2×128 + 16 + 1). Probably a MIDI mapping setting; not changed.
  PC without CC0 stays in the current bank.
- **PC → 0x14 push: 130–460 ms** (16 samples). Pushes land either about 130 ms after the PC or on the Axe's 500 ms notification tick, whichever comes later.
- **Requests sent right after a PC are held by the Axe until the new preset has loaded, then answered:** reply after **113–147 ms**.
  So "send PC, immediately ask 0x14/0x0F/0x0E" gets the new preset's data in about 130–150 ms, with no need to wait for the push.
- Axe-Edit changes preset with **SysEx `0x3C <hi> <lo>`** instead. It gets an OK (`64 3C 00`) once the preset has loaded (131–147 ms), with no off-by-one and no bank select.

## Bypass and X/Y by CC
- CC49 (Drive 1 bypass) 127 = engaged, 0 = bypassed. CC108 (Drive 1 X/Y) 0 = Y, 127 = X. Both work, as confirmed by reading 0x0E afterwards.
- **Neither is announced:** no 0x21, no block push. A bypass CC does mark the preset as edited (0x2A then returns 01).

## Through the proxy with Axe-Edit (`captures/2026-11-19-proxy-axe-edit.log`)
- **Connect + full sync: 3.5 s** (16.58 → 20.04 s): 384 preset names in 1.0 s, 232 cab names in 0.6 s, then state.
- **Idle: Axe-Edit sends nothing.** It relies on pushes.
- **Outside changes:** when a PC or scene CC came from the Mac (standing in for a foot controller), Axe-Edit **paused itself**
  ("Communications paused. Click to resume…", mentions the MFC-101) and sent nothing more. Clicking resume ran the full 3.5 s sync again.
- Request spacing: Axe-Edit waits for each reply, then about 30 ms before the next request.
- Tuner: about 22 0x0D messages a second while on.

## Bugs fixed
- Looper position 0x7F now prints as "pos -" (`axe_proto::axe::looper_position`, test added). All tests pass (axe-proto 10, axe-desk 1).
- Proxy function labels: removed guessed names. 0x2A had been labelled "store preset", but it is a read-only "is the preset edited?" query.


# Round 3 (19 Nov, evening): probes for the firmware draft

Logs: `captures/2026-11-19-fw-probes.log`, `-scan-blocks.log`, `-looper-ccs.log`, `-looper-ccs-2.log`. Scripts in `scripts/`.

- **One preset name at a time:** `0x15 <hi> <lo>` returns `15 hi lo <32 chars>`. So names can be read in the background between user actions.
- **Bypass via param 255:** value 0 = engaged, 1 = bypassed. *Confirmed* with a block-list read after each.
- **X/Y via `0x11 <blk lo> <blk hi> <0|1>`:** echoed back.
- **Tap tempo CC14:** 4 taps at 500 ms read back as 119 BPM (0x2F). It also produced a 0x21.
- **Single parameter read:** `02 <blk> <param> 00 00 00 00` (last byte 00 = get) → value + text ("4.13").
- **Block scan, all 384 presets:** most common blocks are Amp 1 (379), Cab 1 (377), Reverb 1 (320), Delay 1 (231), Compressor 1 (178),
  Drive 1 (113), Chorus 1 (106), Multi Delay 1 (98), Pitch 1 (90), Wah 1 (75). **Only preset 21 has a Looper block.**
- **Looper CCs (on preset 21):** CC32 = reverse and CC120 = half speed (both follow the value: ≥ 64 on, < 64 off), CC121 = undo. *Confirmed* by looper status.
  CC28/29/30/31 (record/play/once/overdub in the Axe's defaults) **did nothing**, as 127 alone or 127 then 0.
  They're probably set differently in I/O → CTRL on this Axe. The pedal's menu has them as settings. Reverse and half were turned back off.
- **Axe stopped listening (unresolved):** the first simulator run against the real Axe read ~32 preset names with requests 8 ms apart,
  and then the Axe **stopped processing USB MIDI input** (no answers, even 0x42 was ignored) while it kept sending beats and looper status.
  A lone F7 didn't help. Needs a power cycle or a USB replug. Name reads now wait 30 ms (Axe-Edit's pace). Cause not proven.
- **After the power cycle**, the simulator downloaded all 384 names at 30 ms per request in 13.3 s without trouble, then ran the full
  tour (preset changes, scene, knob edit, tuner, menu) with one hello and no link drop (`ctl-sim --log`).
- **Pedal code against the real Axe (USB):** press → new preset's number, name, blocks and scene all known in **158–165 ms**
  (the Axe takes 123–129 ms to load and ack 0x3C). Left on 273 / scene 1 / not edited.


# Round 4 (19 Nov, afternoon): why the Axe stops listening

Logs: `captures/stress/`. Tool: `axe-desk --stress <names|preset|blocks|scenes|watch> --gap MS --count N [--no-wait] --log FILE`.

**Symptom (3 times today):** the Axe keeps sending (tempo beats, looper status), but nothing from the Mac reaches it any more.
No answers, and 0x42 and 0x23 00 are ignored. **The MIDI IN light stays dark while the Mac sends** (it flashes for USB MIDI normally).
Only a power cycle has cleared it so far.

**Not the trigger.** Each was followed by a check that the Axe still answered:
| Test | Result |
|---|---|
| 1,600 name requests at 30 ms / 8 ms / 0 ms gaps, and fired every 2 ms without waiting | fine (1 dropped reply, no hang) |
| Two programs sending at once (1,200 requests) | fine |
| 48 pedal-style scene changes with all follow-up reads; 440 back-to-back scene changes | fine |
| Tuner ×5, amp parameter dump + 20 writes, EXP sweeps, 8 taps, looper presses | fine |
| `ctl-sim` startup + tour, ×2 | fine |
| **Exact replay of the edits that hung it** (288 Drive/Tone writes, each with a 0x2A read, 200 ms apart) | fine |
| A CC and a SysEx in one USB packet (what ctl-sim sent for tuner-on) | fine |

**Caught in the act (`20-watch.log`):** 13:40:52.518, during edit-knob writes to Drive 1 from ctl-sim, after tuner use and scene changes.
The last write was echoed; nothing was answered after it.

**What it is (best evidence, cause inside it not proven):**
- The Axe-Fx II Mark II's USB goes through a Cypress **FX2LP** chip. Its firmware (`axefx2load.hex`, Oct 2019) is loaded into
  the chip's RAM by Fractal's `axefx2load` service each time the Axe appears on USB (an Intel binary, running under Rosetta on this Mac).
- One direction stalling while the other works, the dark MIDI IN light, and power cycling as the only fix all point at that USB
  path, not at the MIDI content. No message pattern reproduces it on demand.
- Other Axe-Fx II owners on macOS report the same thing (USB MIDI into the Axe stops after a while; reboot to fix), with no confirmed cause:
  [Pro Tools/macOS: stops after 5-6 PC/CC](https://forum.fractalaudio.com/threads/simultaneous-reamping-and-midi-control-from-daw.127941/post-1524492),
  [Ableton: stops receiving mid-song](https://forum.fractalaudio.com/threads/axefx2-aborts-midi-communication.198360/latest),
  [Axe-Edit times out minutes after start](https://forum.fractalaudio.com/threads/axe-fx-2-stops-responding-to-axe-edit-midi.145485/latest),
  [old drivers, Catalina-era](https://discussions.apple.com/thread/256131762).
- Every hang happened with `ctl-sim` connected, but its traffic replayed by `axe-desk` doesn't hang it. That points to chance and
  time in use, not to something specific in the pedal code.

**Consequences for the pedal:**
- **5-pin DIN doesn't go through the FX2 chip**, so this USB fault can't happen there. The pedal should talk DIN to an Axe-Fx II.
- **USB host from the ESP32-S3 to a Mark II would have to load Fractal's FX2 firmware itself** (the Axe isn't a plain USB MIDI
  device until that's done) and would inherit this fault. That makes "both"/"USB host" a poor fit for this Axe.
- ctl-sim now sends every MIDI message in its own packet (a CoreMIDI rule it broke for tuner-on; not the cause, but fixed),
  and shows AXE NOT ANSWERING on the LCD when it happens. **Replugging the Axe's USB** should also clear it (the loader runs again). Untested.
