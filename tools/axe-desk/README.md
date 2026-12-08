# axe-desk

Watch what your Axe-Fx II says over USB, decoded by the same `axe-proto` crate the controller firmware uses.
It runs on your Mac. No ESP32, no MIDI interface.

## Run it

```sh
# from the repo root
cargo run --release -p axe-desk -- --list        # find the Axe's port name
cargo run --release -p axe-desk      # listen on the first port with "Axe" in its name
cargo run --release -p axe-desk -- --raw         # also show every message as hex
cargo run --release -p axe-desk -- --hello       # send the ESP32 sniffer's requests (close Axe-Edit first)
cargo run --release -p axe-desk -- --hello --follow --beats   # time name/blocks/scene after each preset change, print every beat
cargo run --release -p axe-desk -- --hello --skip-fw          # same, but without the firmware request (0x21 test)
cargo run --release -p axe-desk -- --proxy       # sit between Axe-Edit and the Axe and log both directions
cargo run --release -p axe-desk -- --script scripts/stream-wake.txt --beats --raw   # run a timed test script, then exit
```

Script commands (one per line): `wait MS`, `mark TEXT`, `sx FN [HEX..]` (Axe request with header and checksum),
`raw HEX..` (any MIDI bytes, e.g. `raw B0 22 01`), `# comment`. Scripts used so far are in `scripts/` at the repo root.
`scripts/mark.sh N` drops a marker `F0 7D N F7` into a running proxy log (the proxy logs it and drops it).

Note: listening alone shows nothing until something sends the Axe a firmware request (0x08). `--hello` and Axe-Edit both do;
Axe-Edit sends 0x42 (disconnect) when it quits, which stops the stream again.

## Proxy

`--proxy` creates a MIDI port pair called "Axe Proxy". In Axe-Edit's MIDI port settings, pick "Axe Proxy" for both input
and output. Everything is passed through unchanged and logged: `>` is Axe-Edit to Axe, `<` is Axe to Axe-Edit.
Tempo beats are counted, not printed. SysEx from other apps (Logic probes new ports for Mackie Control) is dropped, not passed to the Axe.

Press Enter to quit. It prints a count of each message type on the way out.

## Alongside Axe-Edit

On macOS, Core MIDI lets several apps open the same port. By default axe-desk only listens, so leave Axe-Edit open and watch the Axe's replies as you click around:

- **Change a preset:** preset number, then name, then block list.
- **Change a scene:** scene.
- **Toggle a block:** the new block states.
- **Open the tuner:** tuner messages, rate-limited to 4 lines a second.

Use `--hello` only with Axe-Edit closed. Otherwise both apps send requests at once and the replies get tangled.

To see the tuner and tempo messages, set I/O → MIDI → "Send Realtime SysEx" on the Axe.
