# ctl-sim: the pedal on your Mac

The Punk Axe controller drawn to scale (500 × 258 mm plate, 35 mm knob strip, 240×64 LCD, 21 footswitches + 4 looper
switches, LEDs, 4 edit knobs, 2 expression pedals), running the **firmware's own code**: `ctl-core` (the state machine,
LCD drawing, LEDs, menu) and `profile-axefx2` (the Axe-Fx II messages). Only the window, mouse and USB MIDI are Mac-specific.

```sh
# from the repo root
cargo run --release -p ctl-sim          # then click "Real Axe (USB)" or "Demo (fake Axe)"
cargo run --release -p ctl-sim -- --connect axe    # connect to the Axe straight away (close Axe-Edit first)
cargo run --release -p ctl-sim -- --connect demo   # no hardware: a fake Axe-Fx II with your preset names
cargo run --release -p ctl-sim -- --connect axe --din --log ~/Desktop/pedal.log   # DIN timing, log every message
```

## Using it
- **Footswitches:** click and hold with the mouse, or the keyboard (hold a key = hold the switch):
  `1`–`7` FX, `Q`–`Y` scenes 1–6, `U` TAP, `A`–`G` presets 1–5, `H` BANK −, `J` BANK +, `Z X C V` looper.
- **Hold functions:** FX = X/Y, SCN 5/6 = scenes 7/8, TAP = tuner, BANK + = settings menu.
  In the menu: preset switches 1 up, 2 down, 3 OK, 4 back; BANK − exits.
- **Edit knobs:** scroll or drag to turn; click to push (back to the amp, then next page of 4 parameters).
  The first turn reads the block's parameters from the Axe.
- **Expression pedals:** sliders in the side panel (EXP 1 = CC16, EXP 2 = CC17 by default).
- **Emulate 5-pin DIN timing:** delays every byte by 0.32 ms each way, so you feel the real pedal's speed over DIN.
- **Your choices:** LED build, DIN / USB host / both, preset saving, which block is on each FX switch.
  "Save my choices" writes `design-choices.txt` at the repo root. Settings-menu values save themselves to `tools/ctl-sim/settings.bin`.

## Things to know
- Close **Axe-Edit** while the pedal is connected. It pauses itself whenever someone else changes something.
- The Axe only talks after it gets a firmware request (0x08). The pedal sends one every second until it answers.
- If the LCD says **AXE NOT ANSWERING**, the Axe is sending tempo beats but ignoring requests. This happened once on
  19 Nov after rapid name requests; power-cycling the Axe (or replugging its USB) is the only fix found so far.
