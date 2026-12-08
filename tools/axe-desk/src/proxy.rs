//! `--proxy`: sit between Axe-Edit and the Axe and log both directions.
//!
//! Creates two virtual Core MIDI ports named "Axe Proxy". Point Axe-Edit's MIDI input and
//! output at them. Everything Axe-Edit sends is passed to the real Axe (logged as `>`), and
//! everything the Axe sends is passed back to Axe-Edit (logged as `<`). Bytes are forwarded
//! untouched, before any decoding, so logging can't change what either side sees.

use std::io::{self, BufRead, Write};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use axe_proto::axe::{self, Describe};
use axe_proto::midi::{Event, Parser};
use midir::os::unix::{VirtualInput, VirtualOutput};
use midir::{MidiInput, MidiOutput, MidiOutputConnection};

use crate::{hex, stamp};

pub const PROXY_NAME: &str = "Axe Proxy";

fn func_name(f: u8) -> &'static str {
    match f {
        // Only names confirmed by the Fractal wiki or by our own captures. Everything else is
        // "?" on purpose: a guessed label (an earlier one called 0x2A "store preset") misleads.
        0x02 => "block parameter (seen in captures)",
        0x08 => "firmware version",
        0x0D => "tuner",
        0x0E => "preset blocks",
        0x0F => "preset name",
        0x10 => "tempo beat",
        0x12 => "cab name list",
        0x14 => "preset number",
        0x15 => "preset name list",
        0x20 => "grid layout (seen in captures)",
        0x21 => "front panel change",
        0x23 => "looper",
        0x29 => "scene",
        0x42 => "disconnect",
        0x64 => "multipurpose response",
        _ => "?",
    }
}

/// One line per message. Tempo beats are counted but not printed (they swamp the log).
fn log_msg(dir: char, start: Instant, sx: &[u8], counts: &mut std::collections::BTreeMap<String, u32>) {
    let f = if sx.len() > 5 && sx[1..4] == axe::MANUFACTURER_ID { Some(sx[5]) } else { None };
    let key = match f {
        Some(f) => format!("{dir} 0x{f:02X} {}", func_name(f)),
        None => format!("{dir} non-Fractal SysEx"),
    };
    *counts.entry(key).or_default() += 1;
    if f == Some(0x10) {
        return; // tempo beats: counted, not printed
    }
    let what = if dir == '<' {
        match axe::decode(sx) {
            Ok(d) => format!("{}", Describe(&d)),
            Err(e) => format!("{e:?}"),
        }
    } else {
        match f {
            Some(f) => format!("0x{f:02X} {}", func_name(f)),
            None => "?".into(),
        }
    };
    println!("{} {dir} {what}\n              {}", stamp(start), hex(sx));
}

pub fn run(port: &str) {
    let needle = port.to_lowercase();
    let start = Instant::now();
    let counts = Arc::new(Mutex::new(std::collections::BTreeMap::<String, u32>::new()));

    // Real Axe output (to the Axe's MIDI In).
    let mo = MidiOutput::new("axe-desk-proxy").expect("Core MIDI output");
    let axe_out_port = mo
        .ports()
        .into_iter()
        .find(|p| mo.port_name(p).map_or(false, |n| n.to_lowercase().contains(&needle)))
        .unwrap_or_else(|| {
            eprintln!("No MIDI output matching \"{port}\". Run with --list.");
            std::process::exit(1);
        });
    let to_axe: Arc<Mutex<MidiOutputConnection>> =
        Arc::new(Mutex::new(mo.connect(&axe_out_port, "to-axe").expect("open Axe output")));

    // Virtual source Axe-Edit reads from.
    let to_edit: Arc<Mutex<MidiOutputConnection>> = Arc::new(Mutex::new(
        MidiOutput::new("axe-desk-proxy").unwrap().create_virtual(PROXY_NAME).expect("create virtual source"),
    ));

    // Virtual destination Axe-Edit writes to -> forward to the Axe.
    let mut vin = MidiInput::new("axe-desk-proxy").unwrap();
    vin.ignore(midir::Ignore::None);
    let (ta, c1) = (Arc::clone(&to_axe), Arc::clone(&counts));
    let mut p_out = Parser::new();
    let _vin_conn = vin
        .create_virtual(
            PROXY_NAME,
            move |_, bytes, _| {
                // Other apps (e.g. Logic probing for Mackie Control) also talk to new ports.
                // Only pass on Fractal SysEx and non-SysEx; drop other makers' SysEx.
                if bytes.first() == Some(&0xF0) && bytes.get(1..4) != Some(&axe::MANUFACTURER_ID[..]) {
                    println!("{} x dropped non-Fractal SysEx from another app:{}", stamp(start), hex(bytes));
                    return;
                }
                if let Err(e) = ta.lock().unwrap().send(bytes) {
                    println!("{} ! couldn't forward to Axe: {e}", stamp(start));
                }
                let mut c = c1.lock().unwrap();
                for &b in bytes {
                    match p_out.feed(b) {
                        Some(Event::SysEx(sx)) => log_msg('>', start, sx, &mut c),
                        Some(Event::Channel { status, data1, data2 }) => {
                            println!("{} > channel {status:02X} {data1:02X} {data2:02X}", stamp(start))
                        }
                        Some(Event::SysExOverflow) => println!("{} > SysEx too long to log (forwarded)", stamp(start)),
                        _ => {}
                    }
                }
            },
            (),
        )
        .expect("create virtual destination");

    // Real Axe input -> forward to Axe-Edit.
    let mut ai = MidiInput::new("axe-desk-proxy").unwrap();
    ai.ignore(midir::Ignore::None);
    let axe_in_port = ai
        .ports()
        .into_iter()
        .find(|p| ai.port_name(p).map_or(false, |n| n.to_lowercase().contains(&needle)))
        .unwrap_or_else(|| {
            eprintln!("No MIDI input matching \"{port}\". Run with --list.");
            std::process::exit(1);
        });
    let (te, c2) = (Arc::clone(&to_edit), Arc::clone(&counts));
    let mut p_in = Parser::new();
    let _ai_conn = ai
        .connect(
            &axe_in_port,
            "from-axe",
            move |_, bytes, _| {
                if let Err(e) = te.lock().unwrap().send(bytes) {
                    println!("{} ! couldn't forward to Axe-Edit: {e}", stamp(start));
                }
                let mut c = c2.lock().unwrap();
                for &b in bytes {
                    match p_in.feed(b) {
                        Some(Event::SysEx(sx)) => log_msg('<', start, sx, &mut c),
                        Some(Event::Channel { status, data1, data2 }) => {
                            println!("{} < channel {status:02X} {data1:02X} {data2:02X}", stamp(start))
                        }
                        Some(Event::SysExOverflow) => println!("{} < SysEx too long to log (forwarded)", stamp(start)),
                        _ => {}
                    }
                }
            },
            (),
        )
        .expect("open Axe input");

    println!("==== axe-desk proxy: \"{PROXY_NAME}\" <-> Axe ====");
    println!("In Axe-Edit, set both MIDI input and output to \"{PROXY_NAME}\". Tempo beats are counted, not printed.");
    println!("Press Enter to quit.");
    let _ = io::stdout().flush();
    let _ = io::stdin().lock().lines().next();

    println!("---- message counts ----");
    for (k, v) in counts.lock().unwrap().iter() {
        println!("  {k:<36} {v}");
    }
}
