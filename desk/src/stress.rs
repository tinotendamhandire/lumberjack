//! `--stress`: find out what makes the Axe stop listening.
//!
//!   axe-desk --stress names --gap 8 --count 400 [--no-wait] [--no-stream] [--log FILE]
//!
//! Sends one kind of request again and again. Normally it waits for each answer, then `--gap` ms
//! (like the pedal). `--no-wait` sends every `--gap` ms whatever happens (tests raw input speed).
//! Stops at the first request that gets no answer within 500 ms, then checks whether the Axe
//! answers anything at all (0x14 three times, 1 s apart) and whether it is still sending.
//! Kinds: names (0x15 hi lo, index counting up), preset (0x14), blocks (0x0E), name (0x0F), tempo (0x2F).

use std::io::Write;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use axe_proto::axe::{self, Model, REQUEST_MAX};
use midir::{MidiInput, MidiOutput};

fn arg<T: std::str::FromStr>(args: &[String], name: &str, def: T) -> T {
    args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).and_then(|v| v.parse().ok()).unwrap_or(def)
}

/// `--stress watch`: log everything the Axe sends, ping it (0x14) every 2 s, and report the moment it stops answering.
pub fn watch(args: &[String]) {
    let log_path: String = arg(args, "--log", String::from("watch.log"));
    let mut log = std::fs::File::create(&log_path).expect("log file");
    let mi = MidiInput::new("axe-watch").unwrap();
    let ip = mi.ports().into_iter().find(|p| mi.port_name(p).unwrap_or_default().to_lowercase().contains("axe-fx")).expect("no Axe input");
    let mo = MidiOutput::new("axe-watch").unwrap();
    let op = mo.ports().into_iter().find(|p| mo.port_name(p).unwrap_or_default().to_lowercase().contains("axe-fx")).expect("no Axe output");
    let (tx, rx) = mpsc::channel::<(std::time::SystemTime, Vec<u8>)>();
    let mut mi = mi;
    mi.ignore(midir::Ignore::None);
    let _in = mi.connect(&ip, "in", move |_, b, _| { let _ = tx.send((std::time::SystemTime::now(), b.to_vec())); }, ()).unwrap();
    let mut out = mo.connect(&op, "out").unwrap();
    let clock = |t: std::time::SystemTime| {
        let s = t.duration_since(std::time::UNIX_EPOCH).unwrap().as_secs_f64();
        let local = s + 8.0 * 3600.0; // Perth, UTC+8
        let d = local % 86400.0;
        format!("{:02}:{:02}:{:06.3}", (d / 3600.0) as u32, ((d % 3600.0) / 60.0) as u32, d % 60.0)
    };
    let mut misses = 0;
    let mut dead_reported = false;
    println!("watching; log in {log_path}");
    loop {
        let mut b = [0u8; REQUEST_MAX];
        let n = axe::build(Model::AxeFxII, 0x14, &[], &mut b);
        let sent = std::time::SystemTime::now();
        let _ = out.send(&b[..n]);
        let _ = writeln!(log, "{} > ping 0x14", clock(sent));
        let mut answered = false;
        let until = Instant::now() + Duration::from_millis(2000);
        while Instant::now() < until {
            if let Ok((t, m)) = rx.recv_timeout(Duration::from_millis(20)) {
                let hex: String = m.iter().map(|x| format!(" {x:02X}")).collect();
                let _ = writeln!(log, "{} <{}", clock(t), hex);
                if m.len() > 7 && m[5] == 0x14 && t >= sent { answered = true; }
            }
        }
        if answered { if dead_reported { println!("{} answering again", clock(std::time::SystemTime::now())); } misses = 0; dead_reported = false; }
        else {
            misses += 1;
            if misses == 2 && !dead_reported {
                println!("{} !! AXE STOPPED ANSWERING (last answered ping ~4 s earlier)", clock(std::time::SystemTime::now()));
                let _ = writeln!(log, "{} !! STOPPED ANSWERING", clock(std::time::SystemTime::now()));
                dead_reported = true;
            }
        }
    }
}

pub fn run(args: &[String]) {
    if args.get(2).map(String::as_str) == Some("watch") { return watch(args); }
    let kind = args.get(2).cloned().unwrap_or_else(|| "names".into());
    let gap: u64 = arg(args, "--gap", 8);
    let count: u32 = arg(args, "--count", 400);
    let wait = !args.iter().any(|a| a == "--no-wait");
    let stream = !args.iter().any(|a| a == "--no-stream");
    let log_path: String = arg(args, "--log", String::new());
    let mut log = if log_path.is_empty() { None } else { std::fs::File::create(&log_path).ok() };

    let needle = "axe-fx";
    let mi = MidiInput::new("axe-stress").unwrap();
    let ip = mi.ports().into_iter().find(|p| mi.port_name(p).unwrap_or_default().to_lowercase().contains(needle)).expect("no Axe input");
    let mo = MidiOutput::new("axe-stress").unwrap();
    let op = mo.ports().into_iter().find(|p| mo.port_name(p).unwrap_or_default().to_lowercase().contains(needle)).expect("no Axe output");
    let t0 = Instant::now();
    let (tx, rx) = mpsc::channel::<(u128, Vec<u8>)>();
    let mut mi = mi;
    mi.ignore(midir::Ignore::None);
    let _in = mi.connect(&ip, "in", move |_, b, _| { let _ = tx.send((t0.elapsed().as_micros(), b.to_vec())); }, ()).unwrap();
    let mut out = mo.connect(&op, "out").unwrap();

    let lg = |log: &mut Option<std::fs::File>, us: u128, dir: char, b: &[u8]| {
        if let Some(f) = log.as_mut() {
            let hex: String = b.iter().map(|x| format!(" {x:02X}")).collect();
            let _ = writeln!(f, "{:>10.3} {dir}{hex}", us as f64 / 1000.0);
        }
    };
    let send = |out: &mut midir::MidiOutputConnection, log: &mut Option<std::fs::File>, f: u8, d: &[u8]| {
        let mut b = [0u8; REQUEST_MAX];
        let n = axe::build(Model::AxeFxII, f, d, &mut b);
        let r = out.send(&b[..n]);
        lg(log, t0.elapsed().as_micros(), '>', &b[..n]);
        if let Err(e) = r { println!("! send error: {e}"); }
    };
    // Wait up to `ms` for a message with function `f` (None = any request answer). Counts beats on the way.
    let mut beats = 0u32;
    let wait_for = |log: &mut Option<std::fs::File>, f: u8, ms: u64, beats: &mut u32| -> Option<f64> {
        let start = Instant::now();
        while start.elapsed() < Duration::from_millis(ms) {
            if let Ok((us, b)) = rx.recv_timeout(Duration::from_millis(5)) {
                lg(log, us, '<', &b);
                if b.len() > 5 && b[0] == 0xF0 && b[5] == 0x10 { *beats += 1; }
                if b.len() > 5 && b[0] == 0xF0 && b[5] == f { return Some(start.elapsed().as_secs_f64() * 1000.0); }
            }
        }
        None
    };

    println!("stress: {kind}, gap {gap} ms, {} , up to {count} requests, stream {}", if wait { "wait for each answer" } else { "NO waiting" }, if stream { "on" } else { "off" });
    if stream {
        send(&mut out, &mut log, 0x08, &[]);
        if wait_for(&mut log, 0x08, 500, &mut beats).is_none() { println!("! no answer to 0x08 before starting: the Axe is already not listening"); return; }
    }
    let (func, ans) = match kind.as_str() { "names" => (0x15, 0x15), "preset" => (0x14, 0x14), "blocks" => (0x0E, 0x0E), "name" => (0x0F, 0x0F), "tempo" => (0x2F, 0x2F), "scenes" => (0x29, 0x29), _ => panic!("unknown kind") };
    let mut lat = vec![];
    let mut failed_at = None;
    let mut missed = 0;
    for i in 0..count {
        let data: Vec<u8> = match func {
            0x15 => { let n = (i % 384) as u16; vec![(n >> 7) as u8, (n & 0x7F) as u8] }
            0x29 => vec![(i % 8) as u8],
            _ => vec![],
        };
        send(&mut out, &mut log, func, &data);
        if wait {
            match wait_for(&mut log, ans, 500, &mut beats) {
                Some(ms) => lat.push(ms),
                None => { failed_at = Some(i); break; }
            }
            std::thread::sleep(Duration::from_millis(gap));
        } else {
            std::thread::sleep(Duration::from_millis(gap));
            while let Ok((us, b)) = rx.try_recv() {
                lg(&mut log, us, '<', &b);
                if b.len() > 5 && b[5] == ans { lat.push(0.0); }
            }
        }
        if i % 50 == 49 { println!("  {} sent, {} answered", i + 1, lat.len()); }
    }
    if !wait {
        // Collect late answers.
        let _ = wait_for(&mut log, 0xFF, 800, &mut beats);
        missed = (count as usize).saturating_sub(lat.len());
    }
    lat.sort_by(|a, b| a.partial_cmp(b).unwrap());
    if !lat.is_empty() && wait {
        println!("answers: {}  latency ms min {:.1} median {:.1} max {:.1}", lat.len(), lat[0], lat[lat.len() / 2], lat[lat.len() - 1]);
    } else if !wait {
        println!("answers: {} of {} ({} missing)", lat.len(), count, missed);
    }
    match failed_at { Some(i) => println!("!! request #{i} got no answer within 500 ms"), None if wait => println!("all {count} answered"), None => {} }

    // Is it still listening? Is it still sending?
    beats = 0;
    let mut alive = 0;
    for _ in 0..3 {
        send(&mut out, &mut log, 0x14, &[]);
        if wait_for(&mut log, 0x14, 1000, &mut beats).is_some() { alive += 1; std::thread::sleep(Duration::from_millis(300)); }
    }
    let _ = wait_for(&mut log, 0xFF, 1500, &mut beats);
    println!("afterwards: {alive}/3 preset-number requests answered; {beats} tempo beats received in that time");
    if alive == 0 { println!("!! the Axe is NOT LISTENING now (power-cycle or replug USB needed)"); }
}
