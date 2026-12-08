# Axe-Fx II protocol notes: how Axe-Edit syncs and tracks state

Seen on 19 Nov 2026 through `axe-desk --proxy` (Axe-Edit 2.x ↔ Axe-Fx II Mark II, firmware reports 29.04 over 0x08;
Axe-Edit's title bar says "Quantum 9.04"). Source log: `captures/2026-11-19-proxy-axe-edit.log`.
All messages are `F0 00 01 74 03 <fn> <data> <cs> F7` unless noted.

**Confidence:** *confirmed* = seen and checked against what Axe-Edit or the Axe showed;
*inferred* = consistent with every example but not proven; *unknown* = seen, meaning unclear.

## Conventions
- **14-bit numbers are sent high 7 bits first** (preset numbers, preset-name index): `02 11` = 2×128 + 17 = 273. *confirmed*
- **Block IDs and parameter numbers are sent low 7 bits first**: block 133 (Drive 1) = `05 01`, param 255 = `7F 01`. *confirmed*
- **Parameter values are 16-bit, sent as 3 × 7 bits, low first**: `21 2B 03` = 0x21 + 0x2B·128 + 3·16384 = 54689 ≈ 0.834 of full scale,
  shown as "8.35" on a 0–10 knob. *confirmed*
- **Bulk replies are framed**: `0x32 <fn> <count lo> <count hi>` … items … `0x33 <fn>`. E.g. `32 12 68 01` = 232 cab names follow. *confirmed*
- Request spacing used by Axe-Edit: wait for the reply, then about 30 ms. Bulk lists arrive at about 2.5 ms per item over USB.

## Connect sequence (3.5 s in total)

| # | Axe-Edit sends | Axe replies | Meaning |
|---|---|---|---|
| 1 | `F0 00 01 74 7F 00 7A F7` (model 7F, fn 0x00) | `64 00 00` OK | "anyone there?" (model wildcard) *inferred* |
| 2 | `08` | firmware 29.04 | **turns the push stream on** *confirmed* |
| 3 | `47` | `03 02 04 01 64 00 04 00` | device/hardware info *unknown* |
| 4 | `15 7F 7F` | 384 × `15 <idx hi> <idx lo> <32-char name>` in 1.0 s | all preset names *confirmed* |
| 5 | `12 7F 7F` | `32 12 68 01`, 232 × `12 <idx lo> <idx hi> <name>`, `33 12` | factory cab names *confirmed* |
| 6 | `12 68 01` … `12 6B 01` | one empty name each | user cab slots 232–235 (empty here) *inferred* |
| 7 | `14` | preset number | *confirmed* |
| 8 | `29 7F` | scene | *confirmed* |
| 9 | `17` → `00`; `35 7E 05` → `00 00 00` | | *unknown* |
| 10 | `0E` | block list, then **an unrequested SCENE** | *confirmed* |
| 11 | `20` | 192 bytes = 4×12 grid cells × 4 bytes (block id lo/hi, routing) | grid layout *inferred* |
| 12 | `02 6A 00 00 00 …00` / `02 6B 00 …` | value + text "BRIT 800 #34" / "PLEXI 50W HI 1" | Amp 1/2 type (param get) *confirmed* |
| 13 | `13` | `3F` (63) | **CPU %** (matches Axe-Edit's "CPU 63%") *confirmed* |
| 14 | `2A` | `00`/`01` | **preset edited flag** (01 after any unsaved change) *confirmed* |
| 15 | `0F` | name | *confirmed* |
| 16 | `2F` | `3A 01` (186) / `78 00` (120) | **tempo BPM**, low 7 bits first *confirmed* |
| 17 | several `02` gets | levels, etc. | output/mixer params *inferred* |
| 18 | `18 64 00` … `18 7B 00` (blocks 100–123) | 8 zero bytes each | per-block info, maybe modifiers *unknown* |

## Live actions in Axe-Edit

| Action | Sent | Reply / follow-up |
|---|---|---|
| Select a block | `37 <blk>` (OK), `01 <blk>` (all params: `32 01 15 00`, 21 × `01 <blk> <param> <value3> … <text>`, `33 01`), `1F <blk>` (bulk `74/75/76` dump), `1A …` | *confirmed* sequence; 0x1F/0x74–76/0x1A *unknown* detail |
| Bypass/engage | `02 <blk> 7F 01 00 00 00 01` engaged a bypassed Drive (param 255, value 0, last byte 01 = set; so value 0 = engaged *inferred*) | echo; then `2A` → 01 |
| Toggle X/Y | `11 <blk> 01` (01 = Y, 00 = X *inferred*) | echo `11 <blk> 01`; then re-reads `0E` and all params of the block |
| Turn a knob | `02 <blk> <param> <value3> 01` | echo with value + display text; then `2A`, `13` |
| Change scene | `29 <n>` | immediate `SCENE n`, then `0E` (bypass states change per scene), amp-type gets, and a pushed `21` |
| Change preset | **`3C <hi> <lo>`** | `64 3C 00` OK after ~130–150 ms (load time), pushed `14`, then a 1.5 s resync (no name list) |
| Tuner on/off | **CC15 = 127 + `38 00`** / CC15 = 1 | 0x0D tuner messages at about 22 a second while on |
| Quit | **`42`** | `64 42 00`: the stream stops until someone sends 0x08 |

Axe-Edit never sends a store/save command unless Save is pressed (not tested).

## How Axe-Edit tracks state
1. **On connect:** sends 0x08 (stream on), reads all names, then reads the current preset in full.
2. **Its own changes:** sends a change, uses the echo/ack, then re-reads what the change affects (scene → 0x0E; X/Y → 0x0E + params).
3. **Pushes from the Axe:** 0x14 (preset number), 0x21 (something else changed), 0x10 tempo beats, 0x0D tuner, 0x23 looper.
4. **Changes it didn't make** (a foot controller's PC or CC): it **pauses itself** rather than trying to follow,
   and does a full resync (names included) when the user clicks resume.
5. **Not announced at all:** bypass/X/Y changes by CC. Only a fresh 0x0E shows them.

## Implications for the controller
- Send **0x08 at power-up**, and again whenever tempo beats stop for more than about 2 s
  (for example Axe-Edit quit and sent 0x42).
- Change presets with **`0x3C`** (exact number, ack when loaded), not program change (mapping is configurable; off by one here).
- After any preset or scene change, read **0x0F + 0x0E**. The scene comes free after 0x0E.
- On **0x21**, re-read **0x29 7F + 0x0E**.
- Bypass with **`0x02 … 7F 01 … 01`** (acked) rather than CC (silent), or follow a CC with a 0x0E read.
- Tempo: **0x2F** for the BPM value, 0x10 beats for the flashing LED.
- Expect Axe-Edit to pause whenever the controller does something. That's normal.
