//! Axe-Fx II MIDI sniffer for the ESP32-C3 SuperMini.
//!
//! Wiring (see README): MIDI IN through a 6N138 to GPIO20, MIDI OUT from GPIO21.
//! Logs every message the Axe sends over the USB-C cable (open a serial monitor, or
//! `cargo run --release` which flashes and opens one).
//!
//! On start-up, and whenever you press the BOOT button, it sends the "hello" requests:
//! firmware version (this also makes the Axe report front-panel changes), looper status
//! on, and preset number / name / blocks / scene. If MIDI OUT isn't wired, you'll still
//! see tempo beats, tuner data and anything the Axe sends on its own.

#![no_std]
#![no_main]

use axe_proto::axe::{self, func, Describe, Model, Msg, REQUEST_MAX};
use axe_proto::midi::{Event, Parser};
use esp_backtrace as _;
use esp_hal::gpio::{Input, InputConfig, Pull};
use esp_hal::main;
use esp_hal::time::Instant;
use esp_hal::uart::{self, Uart};
use esp_println::{print, println};

esp_bootloader_esp_idf::esp_app_desc!();

// ---- settings you might want to change ----
/// Your Axe-Fx II model. The sniffer prints a warning if the Axe reports a different one.
const MODEL: Model = Model::AxeFxII;
/// Print every SysEx message as raw hex as well as decoded (tuner and tempo excepted).
const PRINT_RAW_HEX: bool = true;
/// The tuner floods messages; print at most one line this often.
const TUNER_PRINT_EVERY_MS: u64 = 250;
/// How often to print the running totals.
const STATS_EVERY_MS: u64 = 10_000;

#[derive(Default)]
struct Stats {
    bytes: u32,
    sysex: u32,
    axe_msgs: u32,
    bad_checksum: u32,
    overflow: u32,
    uart_errors: u32,
    tuner: u32,
    tempo: u32,
    channel: u32,
}

fn ms_since(t: Instant) -> u64 {
    t.elapsed().as_millis()
}

fn stamp(boot: Instant) {
    let ms = ms_since(boot);
    print!("[{:5}.{:03}] ", ms / 1000, ms % 1000);
}

fn send(uart: &mut Uart<'_, esp_hal::Blocking>, boot: Instant, function: u8, data: &[u8], what: &str) {
    let mut out = [0u8; REQUEST_MAX];
    let n = axe::build(MODEL, function, data, &mut out);
    let mut sent = 0;
    while sent < n {
        match uart.write(&out[sent..n]) {
            Ok(k) => sent += k,
            Err(_) => break,
        }
    }
    let _ = uart.flush();
    stamp(boot);
    print!("> {:<26}", what);
    for b in &out[..n] {
        print!(" {:02X}", b);
    }
    println!();
}

fn hello(uart: &mut Uart<'_, esp_hal::Blocking>, boot: Instant) {
    send(uart, boot, func::FIRMWARE_VERSION, &[], "firmware version");
    send(uart, boot, func::LOOPER_STATUS, &[1], "looper status on");
    refresh(uart, boot, true);
}

/// Ask for everything that describes the current preset.
fn refresh(uart: &mut Uart<'_, esp_hal::Blocking>, boot: Instant, with_number: bool) {
    if with_number {
        send(uart, boot, func::PRESET_NUMBER, &[], "preset number");
    }
    send(uart, boot, func::PRESET_NAME, &[], "preset name");
    send(uart, boot, func::PRESET_BLOCKS, &[], "preset blocks");
    send(uart, boot, func::SCENE, &[0x7F], "current scene");
}

fn print_hex(bytes: &[u8]) {
    for b in bytes.iter().take(48) {
        print!(" {:02X}", b);
    }
    if bytes.len() > 48 {
        print!(" ... ({} bytes)", bytes.len());
    }
    println!();
}

fn channel_name(status: u8) -> &'static str {
    match status & 0xF0 {
        0x80 => "NOTE OFF",
        0x90 => "NOTE ON",
        0xA0 => "POLY AT",
        0xB0 => "CC",
        0xC0 => "PROGRAM",
        0xD0 => "CHAN AT",
        _ => "PITCH BEND",
    }
}

#[main]
fn main() -> ! {
    let p = esp_hal::init(esp_hal::Config::default());

    // MIDI runs at 31250 baud, 8N1.
    let mut uart = Uart::new(p.UART1, uart::Config::default().with_baudrate(31_250))
        .expect("UART config")
        .with_rx(p.GPIO20)
        .with_tx(p.GPIO21);

    // BOOT button on the SuperMini (pressed = low). Press it any time to resend the requests.
    let button = Input::new(p.GPIO9, InputConfig::default().with_pull(Pull::Up));

    let boot = Instant::now();
    println!();
    println!("==== Axe-Fx II MIDI sniffer ====");
    println!("MIDI IN on GPIO20, MIDI OUT on GPIO21, 31250 baud. Expecting {} (0x{:02X}).", axe::model_name(MODEL as u8), MODEL as u8);
    println!("Press BOOT to resend the hello requests.");
    println!();

    let mut parser = Parser::new();
    let mut buf = [0u8; 64];
    let mut st = Stats::default();

    let mut hello_sent = false;
    let mut warned_silent = false;
    let mut last_stats = Instant::now();
    let mut last_tuner_print: Option<Instant> = None;
    let mut last_beat: Option<Instant> = None;
    let mut last_bpm: u32 = 0;
    let mut beats_since_print: u32 = 0;
    let mut button_was_down = false;
    let mut button_changed = Instant::now();
    // Follow-up requests are queued and sent from the main loop, never mid-parse.
    let mut want_refresh: Option<bool> = None;

    loop {
        // ---- incoming MIDI ----
        if uart.read_ready() {
            match uart.read(&mut buf) {
                Ok(n) => {
                    for &b in &buf[..n] {
                        st.bytes += 1;
                        let Some(ev) = parser.feed(b) else { continue };
                        match ev {
                            Event::RealTime(_) => {}
                            Event::SysExOverflow => {
                                st.overflow += 1;
                                stamp(boot);
                                println!("! SysEx too long or cut off; dropped");
                            }
                            Event::Channel { status, data1, data2 } => {
                                st.channel += 1;
                                stamp(boot);
                                if status & 0xF0 == 0xC0 || status & 0xF0 == 0xD0 {
                                    println!("< {} ch{} {}", channel_name(status), (status & 0x0F) + 1, data1);
                                } else {
                                    println!("< {} ch{} {} = {}", channel_name(status), (status & 0x0F) + 1, data1, data2);
                                }
                            }
                            Event::SysEx(sx) => {
                                st.sysex += 1;
                                match axe::decode(sx) {
                                    Err(_) => {
                                        stamp(boot);
                                        print!("< non-Axe SysEx:");
                                        print_hex(sx);
                                    }
                                    Ok(d) => {
                                        st.axe_msgs += 1;
                                        if d.checksum_ok == Some(false) {
                                            st.bad_checksum += 1;
                                        }
                                        match d.msg {
                                            Msg::Tuner { .. } => {
                                                st.tuner += 1;
                                                let due = last_tuner_print.map_or(true, |t| ms_since(t) >= TUNER_PRINT_EVERY_MS);
                                                if !due {
                                                    continue;
                                                }
                                                last_tuner_print = Some(Instant::now());
                                            }
                                            Msg::TempoBeat => {
                                                st.tempo += 1;
                                                beats_since_print += 1;
                                                let bpm = last_beat.map(|t| ms_since(t)).filter(|&ms| ms > 0).map(|ms| (60_000 / ms) as u32);
                                                last_beat = Some(Instant::now());
                                                let changed = bpm.is_some_and(|b| b.abs_diff(last_bpm) > 1);
                                                if !(changed || beats_since_print >= 16) {
                                                    continue;
                                                }
                                                beats_since_print = 0;
                                                if let Some(b) = bpm {
                                                    last_bpm = b;
                                                }
                                                stamp(boot);
                                                println!("< TEMPO beat, about {} BPM", last_bpm);
                                                continue;
                                            }
                                            Msg::PresetNumber(_) => want_refresh = Some(false),
                                            Msg::FrontPanelChange => want_refresh = Some(true),
                                            _ => {}
                                        }
                                        if PRINT_RAW_HEX && !matches!(d.msg, Msg::Tuner { .. }) {
                                            stamp(boot);
                                            print!("< raw");
                                            print_hex(sx);
                                        }
                                        stamp(boot);
                                        println!("< {}", Describe(&d));
                                        if d.model != MODEL as u8 {
                                            stamp(boot);
                                            println!("! The Axe says it's model 0x{:02X} ({}). Set MODEL in main.rs to match.", d.model, axe::model_name(d.model));
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
                Err(e) => {
                    st.uart_errors += 1;
                    stamp(boot);
                    println!("! UART receive error: {:?} (bad wiring or noise?)", e);
                }
            }
        }

        // ---- requests ----
        if !hello_sent && ms_since(boot) > 1500 {
            hello_sent = true;
            hello(&mut uart, boot);
        }
        if let Some(with_number) = want_refresh.take() {
            refresh(&mut uart, boot, with_number);
        }

        // ---- BOOT button, debounced ----
        let down = button.is_low();
        if down != button_was_down && ms_since(button_changed) > 30 {
            button_was_down = down;
            button_changed = Instant::now();
            if down {
                stamp(boot);
                println!("-- BOOT pressed: resending hello --");
                hello(&mut uart, boot);
            }
        }

        // ---- status ----
        if !warned_silent && st.bytes == 0 && ms_since(boot) > 5000 {
            warned_silent = true;
            stamp(boot);
            println!("! No MIDI bytes yet. Check: Axe MIDI OUT -> your MIDI IN, the 6N138 wiring, and that GPIO20 is the RX pin.");
        }
        if ms_since(last_stats) >= STATS_EVERY_MS {
            last_stats = Instant::now();
            stamp(boot);
            println!(
                "-- totals: {} bytes, {} sysex ({} Axe, {} bad checksum, {} dropped), {} tuner, {} tempo, {} channel msgs, {} UART errors",
                st.bytes, st.sysex, st.axe_msgs, st.bad_checksum, st.overflow, st.tuner, st.tempo, st.channel, st.uart_errors
            );
        }
    }
}
