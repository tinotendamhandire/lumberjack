//! Replays what the real Axe sent on 19 Nov (raw hex lines in captures/) into the controller.

use ctl_core::settings::Settings;
use ctl_core::{Controller, Sink};
use profile_axefx2::AxeFx2;

struct Null;
impl Sink for Null { fn send(&mut self, _: &[u8]) {} }

fn replay(path: &str) -> Controller<AxeFx2> {
    let text = std::fs::read_to_string(path).expect("capture file");
    let mut c = Controller::new(AxeFx2::default(), Settings::default());
    let mut now = 0u32;
    for line in text.lines() {
        if let Some(rest) = line.strip_prefix('[') {
            if let Some(ts) = rest.split(']').next() {
                if let Ok(t) = ts.trim().parse::<f64>() { now = (t * 1000.0) as u32; }
            }
        }
        let l = line.trim_start();
        if line.starts_with("    ") && l.starts_with("F0 ") {
            let bytes: Vec<u8> = l.split_whitespace().take_while(|w| w.len() == 2).filter_map(|w| u8::from_str_radix(w, 16).ok()).collect();
            c.midi_in(now, &bytes, &mut Null);
        }
    }
    c
}

#[test]
fn front_panel_capture_ends_on_273_scene_1() {
    let c = replay(concat!(env!("CARGO_MANIFEST_DIR"), "/../../captures/2026-11-19-front-panel-follow.log"));
    assert_eq!(c.dev.preset, Some(273));
    assert_eq!(c.dev.name.unwrap().as_bytes(), b"Watching A Tragedy");
    assert_eq!(c.dev.scene, Some(0));
    let bl = c.dev.blocks.unwrap();
    assert_eq!(bl.n, 6);
    assert_eq!(bl.find(133).map(|b| b.engaged), Some(false), "Drive 1 off");
    assert_eq!(c.dev.fw, Some((29, 4)));
}

#[test]
fn probe_capture_decodes_params_xy_tempo() {
    let c = replay(concat!(env!("CARGO_MANIFEST_DIR"), "/../../captures/2026-11-19-fw-probes.log"));
    assert_eq!(c.dev.bpm, Some(186), "0x2F read back 3A 01 after the restore");
    assert_eq!(c.dev.edited, Some(false));
    assert_eq!(c.dev.preset, Some(273));
}
