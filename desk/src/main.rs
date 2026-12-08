//! axe-desk: watch what an Axe-Fx II says over USB MIDI, decoded with the controller's own
//! `axe-proto` crate.
//!
//! Listen-only by default, so it can run alongside Axe-Edit (Core MIDI on macOS lets several
//! apps open the same port). With `--hello` it also sends the same requests as the ESP32
//! sniffer; only use that with Axe-Edit closed, so the two don't talk over each other.
//!
//!   cargo run --release -- --list
//!   cargo run --release                 # listen on the first port whose name contains "Axe"
//!   cargo run --release -- --port "Axe-Fx II" --hello
//!   cargo run --release -- --raw        # also print every message as hex

mod proxy;
mod stress;

use std::io::{self, BufRead};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use axe_proto::axe::{self, func, Describe, Model, Msg, REQUEST_MAX};
use axe_proto::midi::{Event, Parser};
use midir::{MidiInput, MidiOutput, MidiOutputConnection};

const TUNER_PRINT_EVERY: Duration = Duration::from_millis(250);
const BPM_PRINT_EVERY_BEATS: u32 = 8;

struct Opts {
    list: bool,
    port: String,
    hello: bool,
    raw: bool,
    model: Model,
    /// Print every tempo beat with the gap since the previous one.
    beats: bool,
    /// After each preset change, ask for name, blocks and scene, and time how long they take.
    follow: bool,
    /// With --hello, don't send the firmware-version request (to test 0x21 behaviour).
    skip_fw: bool,
    proxy: bool,
    /// Run a test script (see run_script) and exit instead of waiting for Enter.
    script: Option<String>,
}

fn parse_args() -> Opts {
    let mut o = Opts { list: false, port: "Axe".into(), hello: false, raw: false, model: Model::AxeFxII,
                      beats: false, follow: false, skip_fw: false, proxy: false, script: None };
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        match a.as_str() {
            "--list" => o.list = true,
            "--hello" => o.hello = true,
            "--raw" => o.raw = true,
            "--beats" => o.beats = true,
            "--follow" => o.follow = true,
            "--skip-fw" => o.skip_fw = true,
            "--proxy" => o.proxy = true,
            "--script" => o.script = Some(args.next().expect("--script needs a file")),
            "--port" => o.port = args.next().expect("--port needs a name"),
            "--xl" => o.model = Model::AxeFxIIXL,
            "--xl-plus" => o.model = Model::AxeFxIIXLPlus,
            "-h" | "--help" => {
                println!("axe-desk [--list] [--port NAME] [--hello [--skip-fw]] [--follow] [--beats] [--proxy] [--script FILE] [--raw] [--xl | --xl-plus]");
                std::process::exit(0);
            }
            other => {
                eprintln!("unknown option {other}; try --help");
                std::process::exit(2);
            }
        }
    }
    o
}

#[derive(Default)]
struct State {
    parser: Option<Parser>,
    last_tuner: Option<Instant>,
    last_beat: Option<Instant>,
    beat_ms_sum: u64,
    beats: u32,
    counts: std::collections::BTreeMap<&'static str, u32>,
    beats_flag: bool,
    follow_tx: Option<std::sync::mpsc::Sender<()>>,
    /// Set when a preset number arrives in --follow mode: (when, got name, got blocks, got scene).
    pending: Option<(Instant, bool, bool, bool)>,
}

pub(crate) fn stamp(start: Instant) -> String {
    let ms = start.elapsed().as_millis();
    format!("[{:5}.{:03}]", ms / 1000, ms % 1000)
}

pub(crate) fn hex(bytes: &[u8]) -> String {
    let mut s: String = bytes.iter().take(48).map(|b| format!(" {b:02X}")).collect();
    if bytes.len() > 48 {
        s.push_str(&format!(" ... ({} bytes)", bytes.len()));
    }
    s
}

fn kind(msg: &Msg) -> &'static str {
    match msg {
        Msg::Tuner { .. } => "tuner",
        Msg::TempoBeat => "tempo beat",
        Msg::Blocks(_) => "blocks",
        Msg::PresetName(_) => "preset name",
        Msg::PresetNumber(_) => "preset number",
        Msg::Scene(_) => "scene",
        Msg::FrontPanelChange => "front panel change",
        Msg::Multipurpose { .. } => "multipurpose",
        Msg::Firmware { .. } => "firmware",
        Msg::Looper { .. } => "looper",
        Msg::Other { .. } => "other",
    }
}

fn handle_sysex(st: &mut State, start: Instant, sx: &[u8], raw: bool) {
    match axe::decode(sx) {
        Ok(d) => {
            *st.counts.entry(kind(&d.msg)).or_default() += 1;
            match d.msg {
                Msg::Tuner { .. } => {
                    let due = st.last_tuner.map_or(true, |t| t.elapsed() >= TUNER_PRINT_EVERY);
                    if !due {
                        return;
                    }
                    st.last_tuner = Some(Instant::now());
                }
                Msg::TempoBeat => {
                    let now = Instant::now();
                    if st.beats_flag {
                        let gap = st.last_beat.map(|p| now.duration_since(p).as_millis());
                        match gap {
                            Some(g) => println!("{} < beat  (+{} ms)", stamp(start), g),
                            None => println!("{} < beat", stamp(start)),
                        }
                    }
                    if let Some(prev) = st.last_beat {
                        st.beat_ms_sum += now.duration_since(prev).as_millis() as u64;
                        st.beats += 1;
                    }
                    st.last_beat = Some(now);
                    if st.beats >= BPM_PRINT_EVERY_BEATS {
                        let avg = st.beat_ms_sum as f64 / st.beats as f64;
                        println!("{} < tempo ~{:.1} BPM (from {} beats)", stamp(start), 60_000.0 / avg, st.beats);
                        st.beats = 0;
                        st.beat_ms_sum = 0;
                    }
                    return;
                }
                _ => {}
            }
            println!("{} < {}", stamp(start), Describe(&d));
            if raw {
                println!("              {}", hex(sx));
            }
            follow_update(st, start, &d.msg);
        }
        Err(e) => {
            *st.counts.entry("not decoded").or_default() += 1;
            println!("{} < SysEx ({e:?}){}", stamp(start), hex(sx));
        }
    }
}

fn follow_update(st: &mut State, start: Instant, msg: &Msg) {
    let Some(tx) = st.follow_tx.clone() else { return };
    match msg {
        Msg::PresetNumber(_) => {
            st.pending = Some((Instant::now(), false, false, false));
            let _ = tx.send(());
            return;
        }
        _ => {}
    }
    let Some((t0, mut name, mut blocks, mut scene)) = st.pending else { return };
    match msg {
        Msg::PresetName(_) => name = true,
        Msg::Blocks(_) => blocks = true,
        Msg::Scene(_) => scene = true,
        _ => return,
    }
    if name && blocks && scene {
        println!("{} = all of number, name, blocks, scene in {} ms after the preset number arrived",
                 stamp(start), t0.elapsed().as_millis());
        st.pending = None;
    } else {
        st.pending = Some((t0, name, blocks, scene));
    }
}

/// Test scripts, one command per line:
///   wait MS            sleep
///   mark TEXT          print a marker line
///   sx FN [HEX..]      send an Axe request (function FN, data bytes) with header and checksum
///   raw HEX..          send raw MIDI bytes (program change, CC, ...)
///   # ...              comment
fn run_script(path: &str, port: &str, model: Model, start: Instant) {
    let text = std::fs::read_to_string(path).expect("couldn't read script");
    let mo = MidiOutput::new("axe-desk-script").expect("Core MIDI output");
    let needle = port.to_lowercase();
    let p = mo
        .ports()
        .into_iter()
        .find(|p| mo.port_name(p).map_or(false, |n| n.to_lowercase().contains(&needle)))
        .expect("no matching MIDI output for the script");
    let mut c = mo.connect(&p, "axe-desk-script").expect("open MIDI output");
    let hexb = |w: &str| u8::from_str_radix(w, 16).unwrap_or_else(|_| panic!("bad hex byte {w} in script"));
    for line in text.lines() {
        let line = line.trim();
        let mut w = line.split_whitespace();
        match w.next() {
            None => {}
            Some(c0) if c0.starts_with('#') => {}
            Some("wait") => std::thread::sleep(Duration::from_millis(w.next().unwrap().parse().unwrap())),
            Some("mark") => println!("{} ==== {}", stamp(start), line[4..].trim()),
            Some("sx") => {
                let f = hexb(w.next().unwrap());
                let data: Vec<u8> = w.map(hexb).collect();
                let mut out = [0u8; REQUEST_MAX];
                let n = axe::build(model, f, &data, &mut out);
                match c.send(&out[..n]) {
                    Ok(()) => println!("{} > sx 0x{f:02X}{}", stamp(start), hex(&out[..n])),
                    Err(e) => println!("{} ! send failed: {e}", stamp(start)),
                }
            }
            Some("raw") => {
                let b: Vec<u8> = w.map(hexb).collect();
                match c.send(&b) {
                    Ok(()) => println!("{} > raw{}", stamp(start), hex(&b)),
                    Err(e) => println!("{} ! send failed: {e}", stamp(start)),
                }
            }
            Some(other) => println!("! unknown script command {other}"),
        }
    }
}

fn send(conn: &mut MidiOutputConnection, model: Model, start: Instant, function: u8, data: &[u8], what: &str) {
    let mut out = [0u8; REQUEST_MAX];
    let n = axe::build(model, function, data, &mut out);
    match conn.send(&out[..n]) {
        Ok(()) => println!("{} > {:<20}{}", stamp(start), what, hex(&out[..n])),
        Err(e) => println!("{} ! couldn't send {what}: {e}", stamp(start)),
    }
    std::thread::sleep(Duration::from_millis(20));
}

fn main() {
    let all: Vec<String> = std::env::args().collect();
    if all.get(1).map(String::as_str) == Some("--stress") { return stress::run(&all); }
    let o = parse_args();
    let midi_in = MidiInput::new("axe-desk").expect("Core MIDI input");
    let midi_out = MidiOutput::new("axe-desk").expect("Core MIDI output");

    if o.list {
        println!("Inputs:");
        for p in midi_in.ports() {
            println!("  {}", midi_in.port_name(&p).unwrap_or_default());
        }
        println!("Outputs:");
        for p in midi_out.ports() {
            println!("  {}", midi_out.port_name(&p).unwrap_or_default());
        }
        return;
    }

    if o.proxy {
        drop((midi_in, midi_out));
        proxy::run(&o.port);
        return;
    }

    let needle = o.port.to_lowercase();
    let in_port = midi_in
        .ports()
        .into_iter()
        .find(|p| midi_in.port_name(p).map_or(false, |n| n.to_lowercase().contains(&needle)))
        .unwrap_or_else(|| {
            eprintln!("No MIDI input matching \"{}\". Run with --list to see the ports.", o.port);
            std::process::exit(1);
        });
    let in_name = midi_in.port_name(&in_port).unwrap_or_default();

    let start = Instant::now();
    let (follow_tx, follow_rx) = std::sync::mpsc::channel::<()>();
    let state = Arc::new(Mutex::new(State {
        parser: Some(Parser::new()),
        beats_flag: o.beats,
        follow_tx: if o.follow { Some(follow_tx) } else { None },
        ..Default::default()
    }));
    let st_cb = Arc::clone(&state);
    let raw = o.raw;
    let mut midi_in = midi_in;
    midi_in.ignore(midir::Ignore::None); // keep SysEx, clock and active sensing
    let _conn_in = midi_in
        .connect(
            &in_port,
            "axe-desk-in",
            move |_ts, bytes, _| {
                let mut st = st_cb.lock().unwrap();
                let mut parser = st.parser.take().unwrap();
                for &b in bytes {
                    match parser.feed(b) {
                        Some(Event::SysEx(sx)) => {
                            let sx = sx.to_vec();
                            handle_sysex(&mut st, start, &sx, raw);
                        }
                        Some(Event::SysExOverflow) => println!("{} < SysEx too long, dropped", stamp(start)),
                        Some(Event::Channel { status, data1, data2 }) => {
                            println!("{} < channel {:02X} {:02X} {:02X}", stamp(start), status, data1, data2)
                        }
                        Some(Event::RealTime(_)) | None => {}
                    }
                }
                st.parser = Some(parser);
            },
            (),
        )
        .expect("couldn't open the MIDI input");
    println!("==== axe-desk: listening on \"{in_name}\" ====");

    if o.hello || o.follow {
        let out_port = midi_out
            .ports()
            .into_iter()
            .find(|p| midi_out.port_name(p).map_or(false, |n| n.to_lowercase().contains(&needle)));
        match out_port {
            Some(p) => {
                println!("Sending hello requests. Close Axe-Edit first so the two don't talk over each other.");
                let mut c = midi_out.connect(&p, "axe-desk-out").expect("couldn't open the MIDI output");
                if o.hello {
                    if !o.skip_fw {
                        send(&mut c, o.model, start, func::FIRMWARE_VERSION, &[], "firmware version");
                    }
                    send(&mut c, o.model, start, func::LOOPER_STATUS, &[1], "looper status on");
                    send(&mut c, o.model, start, func::PRESET_NUMBER, &[], "preset number");
                    send(&mut c, o.model, start, func::PRESET_NAME, &[], "preset name");
                    send(&mut c, o.model, start, func::PRESET_BLOCKS, &[], "preset blocks");
                    send(&mut c, o.model, start, func::SCENE, &[0x7F], "current scene");
                }
                if o.follow {
                    let model = o.model;
                    std::thread::spawn(move || {
                        while follow_rx.recv().is_ok() {
                            while follow_rx.try_recv().is_ok() {} // collapse bursts
                            send(&mut c, model, start, func::PRESET_NAME, &[], "preset name");
                            send(&mut c, model, start, func::PRESET_BLOCKS, &[], "preset blocks");
                            send(&mut c, model, start, func::SCENE, &[0x7F], "current scene");
                        }
                    });
                } else {
                    std::mem::forget(c); // keep the port open for the session
                }
            }
            None => println!("No MIDI output matching \"{}\"; listening only.", o.port),
        }
    } else {
        println!("Listen-only. Use Axe-Edit or the Axe's front panel and watch the replies.");
    }
    if let Some(path) = &o.script {
        run_script(path, &o.port, o.model, start);
    } else {
        println!("Press Enter to quit.");
        let _ = io::stdin().lock().lines().next();
    }

    let st = state.lock().unwrap();
    println!("---- message counts ----");
    for (k, v) in &st.counts {
        println!("  {k:<20} {v}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn with_cs(mut v: Vec<u8>) -> Vec<u8> {
        let cs = axe::checksum(&v);
        v.push(cs);
        v.push(0xF7);
        v
    }

    #[test]
    fn decodes_a_realistic_stream() {
        let start = Instant::now();
        let mut st = State { parser: Some(Parser::new()), ..Default::default() };
        let mut stream = Vec::new();
        let mut name = vec![0xF0, 0x00, 0x01, 0x74, 0x03, 0x0F];
        name.extend_from_slice(b"PUNK RHY");
        name.push(0x00);
        stream.extend(with_cs(name));
        stream.extend(with_cs(vec![0xF0, 0x00, 0x01, 0x74, 0x03, 0x29, 0x02]));
        for _ in 0..3 {
            stream.extend([0xF0, 0x00, 0x01, 0x74, 0x03, 0x0D, 0x07, 0x05, 0x3F, 0xF7]);
        }
        stream.extend([0xF8, 0xF8]); // clock bytes interleaved
        let mut bad = with_cs(vec![0xF0, 0x00, 0x01, 0x74, 0x03, 0x29, 0x01]);
        let n = bad.len();
        bad[n - 2] ^= 0x01;
        stream.extend(bad);
        // split into small packets the way Core MIDI can
        let mut parser = st.parser.take().unwrap();
        for chunk in stream.chunks(5) {
            for &b in chunk {
                if let Some(Event::SysEx(sx)) = parser.feed(b) {
                    let sx = sx.to_vec();
                    handle_sysex(&mut st, start, &sx, true);
                }
            }
        }
        assert_eq!(st.counts.get("preset name"), Some(&1));
        assert_eq!(st.counts.get("scene"), Some(&2));
        assert_eq!(st.counts.get("tuner"), Some(&3));
    }
}
