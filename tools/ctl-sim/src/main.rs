//! Punk Axe controller simulator.
//!
//! The pedal drawn to scale (500 × 258 mm plate, 35 mm knob strip, 240×64 LCD, 21 + 4 switches, RGB LEDs),
//! running the firmware's own `ctl-core` and Axe-Fx II profile. Connect it to the real Axe over USB, or to
//! the built-in fake Axe. Mouse or keyboard for the footswitches; hold works.

mod engine;

use std::sync::{Arc, Mutex};

use ctl_core::fb::{self, Frame};
use ctl_core::hw::{self, Sw, N_SWITCHES};
use ctl_core::leds::{to_bicolour, Rgb, FX_COLORS};
use ctl_core::profile::Profile;
use eframe::egui::{self, Align2, Color32, FontId, Key, Pos2, Rect, Sense, Stroke, StrokeKind, Vec2};
use engine::{Engine, Mode};

const PLATE_W: f32 = 500.0;
const PLATE_H: f32 = 258.0;
const STRIP_H: f32 = 35.0;
const GAP: f32 = 7.0;

const PLATE: Color32 = Color32::from_rgb(0xb3, 0x16, 0x1c);
const PLATE_DARK: Color32 = Color32::from_rgb(0x7d, 0x0e, 0x12);
const INK: Color32 = Color32::from_rgb(0xf2, 0xed, 0xe4);
const BG: Color32 = Color32::from_rgb(0x12, 0x10, 0x10);

#[derive(Clone, Copy, PartialEq, Eq)]
enum LedBuild { Rgb, Bicolour }
#[derive(Clone, Copy, PartialEq, Eq)]
enum AxeLink { Din, UsbHost, Both }
#[derive(Clone, Copy, PartialEq, Eq)]
enum Saving { Never, HoldToSave }

/// Blocks offered for the FX switches (id, name). Counts are presets on this Axe using them (scan, 19 Nov).
const SLOT_CHOICES: [(u16, &str); 16] = [
    (100, "Compressor 1 (178)"), (133, "Drive 1 (113)"), (134, "Drive 2"), (116, "Chorus 1 (106)"), (112, "Delay 1 (231)"),
    (114, "Multi Delay 1 (98)"), (110, "Reverb 1 (320)"), (124, "Wah 1 (75)"), (130, "Pitch 1 (90)"), (122, "Phaser 1 (66)"),
    (118, "Flanger 1 (57)"), (102, "Graphic EQ 1 (49)"), (135, "Enhancer (46)"), (120, "Rotary 1 (41)"), (127, "Volume/Pan 1 (33)"),
    (128, "Tremolo/Panner 1 (25)"),
];

struct App {
    eng: Arc<Mutex<Engine>>,
    fb: Frame,
    tex: Option<egui::TextureHandle>,
    mouse_down: [bool; N_SWITCHES],
    key_down: [bool; N_SWITCHES],
    sent_down: [bool; N_SWITCHES],
    knob_angle: [f32; 4],
    knob_acc: [f32; 4],
    knob_dragged: [bool; 4],
    exp: [u8; 2],
    needle: String,
    led_build: LedBuild,
    axe_link: AxeLink,
    saving: Saving,
    slots: [u16; 7],
    choices_msg: String,
    show_log: bool,
    demo_names: Option<&'static [&'static str]>,
    err: String,
    repo: std::path::PathBuf,
    /// --tour: scripted presses for screenshots (step index, time of last step).
    tour: Option<(usize, std::time::Instant)>,
}

/// Preset names Axe-Edit read from the real Axe on 19 Nov (captures/), so demo mode looks like your Axe.
fn load_capture_names(repo: &std::path::Path) -> Option<&'static [&'static str]> {
    let text = std::fs::read_to_string(repo.join("captures/2026-11-19-proxy-axe-edit.log")).ok()?;
    let mut names = vec![String::new(); 384];
    let mut found = 0;
    for line in text.lines() {
        let l = line.trim_start();
        if !l.starts_with("F0 00 01 74 03 15 ") { continue; }
        let b: Vec<u8> = l.split_whitespace().take_while(|w| w.len() == 2).filter_map(|w| u8::from_str_radix(w, 16).ok()).collect();
        if b.len() < 42 { continue; }
        let idx = (b[6] as usize) << 7 | b[7] as usize;
        if idx < 384 {
            names[idx] = b[8..40].iter().take_while(|&&c| c != 0).map(|&c| c as char).collect::<String>().trim_end().to_string();
            found += 1;
        }
    }
    if found < 100 { return None; }
    let v: Vec<&'static str> = names.into_iter().map(|s| &*Box::leak(s.into_boxed_str())).collect();
    Some(Box::leak(v.into_boxed_slice()))
}

fn key_map() -> [(Key, u8); N_SWITCHES] {
    use Key::*;
    [
        (Num1, 0), (Num2, 1), (Num3, 2), (Num4, 3), (Num5, 4), (Num6, 5), (Num7, 6),
        (Q, 7), (W, 8), (E, 9), (R, 10), (T, 11), (Y, 12), (U, 13),
        (A, 14), (S, 15), (D, 16), (F, 17), (G, 18), (H, 19), (J, 20),
        (Z, 21), (X, 22), (C, 23), (V, 24),
    ]
}

impl App {
    fn new(repo: std::path::PathBuf) -> Self {
        let eng = Arc::new(Mutex::new(Engine::new(repo.join("tools/ctl-sim/settings.bin"))));
        engine::spawn(Arc::clone(&eng));
        let slots = eng.lock().unwrap().fx_slots;
        let mut app = App {
            eng, fb: Frame::default(), tex: None, mouse_down: [false; N_SWITCHES], key_down: [false; N_SWITCHES],
            sent_down: [false; N_SWITCHES], knob_angle: [0.0; 4], knob_acc: [0.0; 4], knob_dragged: [false; 4], exp: [0, 127],
            needle: "AXE-FX II".into(), led_build: LedBuild::Rgb, axe_link: AxeLink::Both, saving: Saving::Never, slots,
            choices_msg: String::new(), show_log: true, demo_names: load_capture_names(&repo), err: String::new(), repo,
            tour: None,
        };
        app.load_choices();
        let args: Vec<String> = std::env::args().collect();
        if args.iter().any(|a| a == "--din") { app.eng.lock().unwrap().din = true; }
        if let Some(path) = args.iter().position(|a| a == "--log").and_then(|i| args.get(i + 1)) {
            app.eng.lock().unwrap().file_log = std::fs::File::create(path).ok();
        }
        match args.iter().position(|a| a == "--connect").and_then(|i| args.get(i + 1)).map(String::as_str) {
            Some("demo") => { let n = app.demo_names; app.eng.lock().unwrap().connect_demo(n); }
            Some("axe") => { let r = app.eng.lock().unwrap().connect_real("AXE-FX II"); app.err = r.err().unwrap_or_default(); }
            _ => {}
        }
        if args.iter().any(|a| a == "--tour") { app.tour = Some((0, std::time::Instant::now())); }
        app
    }

    fn choices_path(&self) -> std::path::PathBuf { self.repo.join("design-choices.txt") }

    fn load_choices(&mut self) {
        let Ok(t) = std::fs::read_to_string(self.choices_path()) else { return };
        for line in t.lines() {
            let (k, v) = match line.split_once('=') { Some(x) => x, None => continue };
            match (k.trim(), v.trim()) {
                ("led_build", "rgb") => self.led_build = LedBuild::Rgb,
                ("led_build", "bicolour") => self.led_build = LedBuild::Bicolour,
                ("axe_link", "din") => self.axe_link = AxeLink::Din,
                ("axe_link", "usb_host") => self.axe_link = AxeLink::UsbHost,
                ("axe_link", "both") => self.axe_link = AxeLink::Both,
                ("preset_saving", "never") => self.saving = Saving::Never,
                ("preset_saving", "hold_to_save") => self.saving = Saving::HoldToSave,
                ("fx_slots", v) => {
                    let ids: Vec<u16> = v.split(',').filter_map(|x| x.trim().parse().ok()).collect();
                    if ids.len() == 7 { self.slots.copy_from_slice(&ids); self.eng.lock().unwrap().set_slots(self.slots); }
                }
                _ => {}
            }
        }
    }

    fn save_choices(&mut self) {
        let e = self.eng.lock().unwrap();
        let cfg = &e.ctl.cfg;
        let mut s = String::from("# Punk Axe controller: design choices made in the simulator (ctl-sim writes this file).\n");
        s += &format!("led_build = {}\n", match self.led_build { LedBuild::Rgb => "rgb", LedBuild::Bicolour => "bicolour" });
        s += &format!("axe_link = {}\n", match self.axe_link { AxeLink::Din => "din", AxeLink::UsbHost => "usb_host", AxeLink::Both => "both" });
        s += &format!("preset_saving = {}\n", match self.saving { Saving::Never => "never", Saving::HoldToSave => "hold_to_save" });
        s += &format!("fx_slots = {}\n", self.slots.iter().map(|x| x.to_string()).collect::<Vec<_>>().join(","));
        s += "# Settings-menu values chosen as defaults:\n";
        for (i, k) in ctl_core::settings::KEYS.iter().enumerate() {
            s += &format!("setting.{} = {}\n", k.label.to_lowercase().replace(' ', "_"), cfg.v[i]);
        }
        drop(e);
        self.choices_msg = match std::fs::write(self.choices_path(), s) {
            Ok(()) => format!("Saved to {}", self.choices_path().display()),
            Err(err) => format!("Couldn't save: {err}"),
        };
    }

    /// Scripted presses for screenshots: (wait before, switch id, hold ms). 255 = encoder 0 turn.
    fn run_tour(&mut self) {
        const STEPS: &[(u64, u8, u64)] = &[
            (4000, 14 + 2, 60),  // preset 3 of the bank
            (2500, 0 + 1, 60),   // FX 2 toggle
            (1500, 7 + 1, 60),   // scene 2
            (2500, 20, 60),      // bank +
            (2500, 14, 60),      // load 1st preset of that bank
            (2500, 255, 0),      // knob 1 (reads params)
            (1500, 255, 0),      // knob 1 again (edits)
            (2500, 13, 900),     // hold TAP: tuner
            (3000, 13, 900),     // tuner off
            (1500, 20, 900),     // hold BANK +: menu
            (2500, 14 + 2, 60),  // OK
            (2000, 19, 60),      // exit
        ];
        let Some((i, t)) = self.tour else { return };
        if i >= STEPS.len() { self.tour = None; return; }
        let (wait, id, hold) = STEPS[i];
        let el = t.elapsed().as_millis() as u64;
        if el < wait { return; }
        if id == 255 {
            if el >= wait { self.eng.lock().unwrap().encoder(0, 3); self.tour = Some((i + 1, std::time::Instant::now())); }
            return;
        }
        let down = el < wait + hold;
        self.key_down[id as usize] = down;
        if !down { self.tour = Some((i + 1, std::time::Instant::now())); }
    }

    fn sync_switches(&mut self) {
        let mut e = self.eng.lock().unwrap();
        for i in 0..N_SWITCHES {
            let down = self.mouse_down[i] || self.key_down[i];
            if down != self.sent_down[i] {
                self.sent_down[i] = down;
                e.switch(i as u8, down);
            }
        }
    }

    // ------------------------------------------------------------------ drawing the pedal

    fn pedal(&mut self, ui: &mut egui::Ui) {
        let avail = ui.available_rect_before_wrap();
        let total_h = STRIP_H + GAP + PLATE_H + 4.0;
        let s = ((avail.width() - 8.0) / (PLATE_W + 8.0)).min((avail.height() - 8.0) / total_h).max(0.8);
        let origin = avail.min + Vec2::new(((avail.width() - PLATE_W * s) / 2.0).max(4.0), 4.0);
        let mm = |x: f32, y: f32| origin + Vec2::new(x * s, y * s);
        let r = |x: f32, y: f32, w: f32, h: f32| Rect::from_min_size(mm(x, y), Vec2::new(w * s, h * s));
        let painter = ui.painter_at(avail);

        // Render the core's LCD and read its LEDs while holding the lock once.
        let (leds, knob_info, link_up) = {
            let e = self.eng.lock().unwrap();
            e.ctl.render(&mut self.fb);
            let leds = e.ctl.leds();
            let mut ki: [String; 4] = Default::default();
            for i in 0..4u8 {
                ki[i as usize] = match e.ctl.knob_param(i) {
                    Some(p) => {
                        let lbl = e.ctl.profile.param_label(p.block, p.param).map(str::to_string).unwrap_or_else(|| format!("P{}", p.param));
                        format!("{} {}", lbl, String::from_utf8_lossy(p.text.as_bytes()))
                    }
                    None => String::new(),
                };
            }
            (leds, ki, e.ctl.dev.link == ctl_core::device::Link::Up)
        };
        let _ = link_up;

        // Knob strip.
        let strip = r(0.0, 0.0, PLATE_W, STRIP_H);
        painter.rect_filled(strip, 6.0 * s, Color32::from_rgb(0x15, 0x15, 0x15));
        painter.rect_stroke(strip, 6.0 * s, Stroke::new(1.6 * s, Color32::from_rgb(0x2b, 0x27, 0x26)), StrokeKind::Outside);
        painter.text(mm(17.0, STRIP_H / 2.0), Align2::LEFT_CENTER, "AXE CONTROL", FontId::proportional(11.0 * s), Color32::from_rgb(0xe9, 0xe2, 0xd6));
        for i in 0..4 {
            let cx = 205.0 + i as f32 * 74.0;
            let c = mm(cx, STRIP_H / 2.0);
            let rad = 10.0 * s;
            let resp = ui.interact(Rect::from_center_size(c, Vec2::splat(rad * 2.4)), ui.scope_id().with(("knob", i)), Sense::click_and_drag());
            self.knob_input(ui, &resp, i);
            painter.circle_filled(c, rad + 1.6 * s, Color32::from_rgb(0x3a, 0x3a, 0x3a));
            painter.circle_filled(c, rad, if resp.hovered() { Color32::from_rgb(0x3a, 0x3a, 0x3a) } else { Color32::from_rgb(0x26, 0x26, 0x26) });
            painter.circle_filled(c + Vec2::new(-2.5, -2.5) * s, rad * 0.55, Color32::from_rgb(0x35, 0x35, 0x35));
            let a = self.knob_angle[i];
            let dir = Vec2::new(a.sin(), -a.cos());
            painter.line_segment([c + dir * rad * 0.35, c + dir * rad * 0.9], Stroke::new(1.6 * s, INK));
            painter.text(c + Vec2::new(rad + 3.0 * s, -3.5 * s), Align2::LEFT_CENTER, format!("EDIT {}", i + 1), FontId::monospace(4.6 * s), Color32::from_rgb(0xcf, 0xc8, 0xbc));
            painter.text(c + Vec2::new(rad + 3.0 * s, 3.5 * s), Align2::LEFT_CENTER, &knob_info[i], FontId::monospace(3.8 * s), Color32::from_rgb(0x8d, 0x86, 0x7c));
        }

        // Plate.
        let py = STRIP_H + GAP;
        let plate = r(0.0, py, PLATE_W, PLATE_H);
        painter.rect_filled(plate.expand(4.0 * s), 11.0 * s, Color32::from_rgb(0x0b, 0x0a, 0x0a));
        painter.rect_filled(plate.expand(2.5 * s), 10.0 * s, Color32::from_rgb(0x2b, 0x27, 0x26));
        painter.rect_filled(plate, 8.0 * s, PLATE);
        painter.rect_filled(Rect::from_min_max(plate.center_top() + Vec2::new(0.0, PLATE_H * 0.45 * s), plate.max), 8.0 * s, PLATE_DARK.gamma_multiply(0.35));
        painter.text(mm(PLATE_W / 2.0, py + PLATE_H * 0.58), Align2::CENTER_CENTER, "STOP", FontId::proportional(150.0 * s), Color32::from_white_alpha(14));
        painter.rect_stroke(plate.shrink(5.5 * s), 4.5 * s, Stroke::new(2.0 * s, Color32::from_white_alpha(120)), StrokeKind::Inside);
        for (bx, by) in [(7.0, py + 7.0), (PLATE_W - 7.0, py + 7.0), (7.0, py + PLATE_H - 7.0), (PLATE_W - 7.0, py + PLATE_H - 7.0)] {
            painter.circle_filled(mm(bx, by), 4.4 * s, Color32::from_rgb(0x55, 0x55, 0x55));
            painter.circle_filled(mm(bx - 0.8, by - 0.8), 3.4 * s, Color32::from_rgb(0xbb, 0xbb, 0xbb));
            painter.line_segment([mm(bx - 2.6, by + 1.2), mm(bx + 2.6, by - 1.2)], Stroke::new(0.9 * s, Color32::from_rgb(0x33, 0x33, 0x33)));
        }

        // LCD: 180 × 65 mm module, 133 × 39 mm window, 240 × 64 dots at 0.53 mm.
        let (lx, ly) = (17.0, py + 13.0);
        let module = r(lx, ly, 180.0, 65.0);
        painter.rect_filled(module.expand(0.8 * s), 2.0 * s, Color32::from_rgb(0x0a, 0x0a, 0x0a));
        painter.rect_filled(module, 1.5 * s, Color32::from_rgb(0x1e, 0x1e, 0x1e));
        let backlight = { let e = self.eng.lock().unwrap(); e.ctl.cfg.get(ctl_core::settings::Key::Backlight) };
        let bl = [0.72f32, 0.86, 1.0][backlight.min(2) as usize];
        let view_c = Color32::from_rgb((0xa9 as f32 * bl) as u8, (0xc2 as f32 * bl) as u8, (0x3b as f32 * bl) as u8);
        let view = r(lx + (180.0 - 133.0) / 2.0, ly + (65.0 - 39.0) / 2.0, 133.0, 39.0);
        painter.rect_filled(view, 0.0, view_c);
        let dots = Rect::from_center_size(view.center(), Vec2::new(240.0 * 0.53 * s, 64.0 * 0.53 * s));
        self.paint_lcd(ui, &painter, dots, view_c);

        // Looper area beside the LCD.
        let lbox = r(205.0, ly, 278.0, 65.0);
        dashed_rect(&painter, lbox, 3.0 * s, Stroke::new(1.0 * s, Color32::from_white_alpha(80)));
        painter.rect_filled(Rect::from_min_size(lbox.min + Vec2::new(7.0 * s, -3.0 * s), Vec2::new(24.0 * s, 6.0 * s)), 0.0, PLATE_DARK);
        painter.text(lbox.min + Vec2::new(19.0 * s, 0.0), Align2::CENTER_CENTER, "LOOPER", FontId::proportional(4.4 * s), Color32::from_white_alpha(200));
        for k in 0..4 {
            let cx = 205.0 + 278.0 / 4.0 * (k as f32 + 0.5);
            self.footswitch(ui, &painter, s, mm(cx, ly + 30.0), hw::SW_LOOP0 + k as u8, leds[(hw::SW_LOOP0 + k as u8) as usize], None);
        }

        // Main grid: 7 × 3.
        let grid_top = py + 108.0;
        for id in 0..21u8 {
            let col = (id % 7) as f32;
            let row = (id / 7) as f32;
            let cx = 17.0 + 466.0 / 7.0 * (col + 0.5);
            let cy = grid_top + row * 50.0;
            let fx_label = match hw::classify(id) {
                Some(Sw::Fx(k)) => {
                    let e = self.eng.lock().unwrap();
                    Some(e.ctl.profile.block_short(self.slots[k as usize]).to_string())
                }
                _ => None,
            };
            self.footswitch(ui, &painter, s, mm(cx, cy), id, leds[id as usize], fx_label);
        }
    }

    fn knob_input(&mut self, ui: &egui::Ui, resp: &egui::Response, i: usize) {
        let mut detents = 0i32;
        if resp.hovered() {
            let sc = ui.input(|inp| inp.smooth_scroll_delta);
            self.knob_acc[i] += sc.y / 25.0 - sc.x / 25.0;
        }
        if resp.dragged() {
            let d = resp.drag_delta();
            self.knob_acc[i] += (d.x - d.y) / 10.0;
            if d.length() > 0.5 { self.knob_dragged[i] = true; }
        }
        while self.knob_acc[i] >= 1.0 { self.knob_acc[i] -= 1.0; detents += 1; }
        while self.knob_acc[i] <= -1.0 { self.knob_acc[i] += 1.0; detents -= 1; }
        if detents != 0 {
            self.knob_angle[i] += detents as f32 * 0.26;
            self.eng.lock().unwrap().encoder(i as u8, detents.clamp(-20, 20) as i8);
        }
        if resp.drag_stopped() { self.knob_dragged[i] = false; }
        if resp.clicked() && !self.knob_dragged[i] { self.eng.lock().unwrap().encoder_push(i as u8); }
    }

    fn paint_lcd(&mut self, ui: &egui::Ui, painter: &egui::Painter, dots: Rect, view_c: Color32) {
        let on = Color32::from_rgb(0x1c, 0x2a, 0x12);
        let off = lerp(view_c, on, 0.09);
        // One texel per LCD dot, drawn with nearest-neighbour filtering so dots stay crisp at any size.
        let (w, h) = (fb::W as usize, fb::H as usize);
        let mut px = vec![view_c; w * h];
        for y in 0..h {
            for x in 0..w {
                px[y * w + x] = if self.fb.get(x as i32, y as i32) { on } else { off };
            }
        }
        let img = egui::ColorImage::new([w, h], px);
        let opts = egui::TextureOptions::NEAREST;
        match &mut self.tex {
            Some(t) => t.set(img, opts),
            None => self.tex = Some(ui.ctx().load_texture("lcd", img, opts)),
        }
        if let Some(t) = &self.tex {
            painter.image(t.id(), dots, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
        }
    }

    fn footswitch(&mut self, ui: &egui::Ui, painter: &egui::Painter, s: f32, c: Pos2, id: u8, led: Rgb, fx_label: Option<String>) {
        let i = id as usize;
        let rad = 11.5 * s;
        let resp = ui.interact(Rect::from_center_size(c, Vec2::splat(rad * 2.2)), ui.scope_id().with(("fs", id)), Sense::click_and_drag());
        self.mouse_down[i] = resp.is_pointer_button_down_on();
        let down = self.sent_down[i];
        let off = if down { Vec2::new(0.0, 0.7 * s) } else { Vec2::ZERO };
        painter.circle_filled(c + Vec2::new(0.0, 2.2 * s), rad + 1.2 * s, Color32::from_black_alpha(110));
        painter.circle_filled(c, rad + 1.0 * s, Color32::from_rgb(0x2d, 0x2d, 0x2d));
        painter.circle_filled(c + off, rad, Color32::from_rgb(0x8a, 0x8a, 0x8a));
        painter.circle_filled(c + off, rad * 0.78, if down { Color32::from_rgb(0x9a, 0x9a, 0x9a) } else { Color32::from_rgb(0xc4, 0xc4, 0xc4) });
        painter.circle_filled(c + off + Vec2::new(-2.0, -2.2) * s, rad * 0.42, Color32::from_rgb(0xea, 0xea, 0xea).gamma_multiply(if down { 0.6 } else { 1.0 }));

        // LED, top-left of the switch.
        let shown = match self.led_build { LedBuild::Rgb => led, LedBuild::Bicolour => to_bicolour(led) };
        let lc = c + Vec2::new(-17.0 * s, -9.0 * s);
        painter.circle_filled(lc, 3.6 * s, Color32::from_rgb(0x55, 0x55, 0x55));
        painter.circle_filled(lc, 3.0 * s, Color32::from_rgb(0xc9, 0xc9, 0xc9));
        let lvl = shown.0.max(shown.1).max(shown.2);
        if lvl > 0 {
            let col = Color32::from_rgb(shown.0, shown.1, shown.2);
            if lvl > 120 {
                for (k, a) in [(3.4f32, 26u8), (2.4, 48), (1.6, 70)] {
                    painter.circle_filled(lc, 2.2 * s * k, Color32::from_rgba_unmultiplied(shown.0, shown.1, shown.2, a));
                }
            }
            painter.circle_filled(lc, 2.2 * s, col);
            if lvl > 120 { painter.circle_filled(lc + Vec2::new(-0.5, -0.5) * s, 0.9 * s, Color32::from_white_alpha(200)); }
        } else {
            painter.circle_filled(lc, 2.2 * s, Color32::from_rgb(0x1a, 0x0c, 0x0c));
        }

        // Dymo label.
        let (main, sub) = hw::label(id);
        let main = fx_label.unwrap_or_else(|| main.to_string());
        let font = FontId::proportional(5.4 * s);
        let galley = painter.layout_no_wrap(main.clone(), font.clone(), Color32::WHITE);
        let tw = galley.size().x.max(if sub.is_empty() { 0.0 } else { painter.layout_no_wrap(sub.to_string(), FontId::proportional(3.8 * s), Color32::WHITE).size().x });
        let lh = if sub.is_empty() { 7.5 } else { 11.5 };
        let tag = Rect::from_center_size(c + Vec2::new(0.0, rad + (2.5 + lh / 2.0) * s), Vec2::new(tw + 5.0 * s, lh * s));
        painter.rect_filled(tag.translate(Vec2::new(0.0, 0.7 * s)), 0.8 * s, Color32::from_black_alpha(110));
        painter.rect_filled(tag, 0.8 * s, Color32::from_rgb(0x0e, 0x0e, 0x0e));
        painter.text(tag.center_top() + Vec2::new(0.0, 0.9 * s), Align2::CENTER_TOP, main, font, Color32::from_rgb(0xf4, 0xf4, 0xf4));
        if !sub.is_empty() {
            painter.text(tag.center_bottom() - Vec2::new(0.0, 0.9 * s), Align2::CENTER_BOTTOM, sub, FontId::proportional(3.8 * s), Color32::from_rgb(0xbd, 0xbd, 0xbd));
        }
        if let Some(Sw::Fx(k)) = hw::classify(id) {
            // Colour stripe under the label: the switch's LED colour.
            let c = FX_COLORS[k as usize];
            painter.rect_filled(Rect::from_min_size(tag.left_bottom() + Vec2::new(0.0, 0.6 * s), Vec2::new(tag.width(), 0.9 * s)), 0.0, Color32::from_rgb(c.0, c.1, c.2));
        }
    }

    // ------------------------------------------------------------------ side panel

    fn side(&mut self, ui: &mut egui::Ui) {
        ui.heading("Connection");
        ui.horizontal(|ui| { ui.label("Port contains"); ui.text_edit_singleline(&mut self.needle); });
        ui.horizontal_wrapped(|ui| {
            if ui.button("Real Axe (USB)").clicked() {
                let r = self.eng.lock().unwrap().connect_real(&self.needle.clone());
                self.err = r.err().unwrap_or_default();
            }
            if ui.button("Demo (fake Axe)").clicked() { let n = self.demo_names; self.eng.lock().unwrap().connect_demo(n); self.err.clear(); }
            if ui.button("Disconnect").clicked() { self.eng.lock().unwrap().disconnect(); }
        });
        if !self.err.is_empty() { ui.colored_label(Color32::from_rgb(255, 120, 100), &self.err); }
        {
            let mut e = self.eng.lock().unwrap();
            ui.label(e.status.clone());
            if e.mode == Mode::RealAxe { ui.small("Close Axe-Edit first: when the pedal changes things, Axe-Edit pauses itself."); }
            ui.checkbox(&mut e.din, "Emulate 5-pin DIN timing (31250 baud, 0.32 ms/byte)");
            ui.separator();
            ui.heading("Link");
            let d = &e.ctl.dev;
            let fw = d.fw.map(|(a, b)| format!("{a}.{b:02}")).unwrap_or("-".into());
            egui::Grid::new("stats").num_columns(2).show(ui, |ui| {
                ui.label("State"); ui.label(e.link_text()); ui.end_row();
                ui.label("Axe firmware"); ui.label(fw); ui.end_row();
                ui.label("Sent / received"); ui.label(format!("{} / {}", e.ctl.stats.tx, e.ctl.stats.rx)); ui.end_row();
                ui.label("Timeouts / link drops"); ui.label(format!("{} / {}", e.ctl.stats.timeouts, e.ctl.stats.link_drops)); ui.end_row();
                ui.label("Queue"); ui.label(format!("{} waiting{}", e.ctl.q.len(), e.ctl.q.out.map(|o| format!(", {:?} out", o.cmd)).unwrap_or_default())); ui.end_row();
                ui.label("Names read"); ui.label(format!("{}/{}", d.names_known, e.ctl.profile.presets())); ui.end_row();
                ui.label("Last preset switch"); ui.label(e.last_switch_ms.map(|(p, ms)| format!("P{p}: {ms} ms, press to all shown")).unwrap_or("-".into())); ui.end_row();
            });
            if e.mode == Mode::Demo {
                ui.horizontal_wrapped(|ui| {
                    ui.label("Fake front panel:");
                    if ui.small_button("preset +1").clicked() { let p = e.ctl.dev.preset.unwrap_or(0) + 1; e.demo_front_panel_preset(p.min(383)); }
                    if ui.small_button("scene 4").clicked() { e.demo_front_panel_scene(3); }
                    if ui.small_button("Axe-Edit quits").clicked() { e.demo_axe_edit_quit(); }
                });
            }
        }
        ui.separator();
        ui.heading("Expression pedals");
        for i in 0..2 {
            let mut v = self.exp[i] as i32;
            if ui.add(egui::Slider::new(&mut v, 0..=127).text(format!("EXP {}", i + 1))).changed() {
                self.exp[i] = v as u8;
                self.eng.lock().unwrap().exp(i as u8, v as u8);
            }
        }
        ui.separator();
        ui.heading("Your choices");
        ui.label("LED build");
        ui.horizontal(|ui| {
            ui.radio_value(&mut self.led_build, LedBuild::Rgb, "RGB (WS2812)");
            ui.radio_value(&mut self.led_build, LedBuild::Bicolour, "Red/green bicolour");
        });
        ui.label("Pedal to Axe connection");
        ui.horizontal_wrapped(|ui| {
            ui.radio_value(&mut self.axe_link, AxeLink::Din, "5-pin DIN");
            ui.radio_value(&mut self.axe_link, AxeLink::UsbHost, "USB host");
            ui.radio_value(&mut self.axe_link, AxeLink::Both, "Both (auto)");
        });
        if self.axe_link != AxeLink::Din { ui.small("USB host to an Axe-Fx II is untested on the ESP32-S3. Tick DIN timing above to compare speeds."); }
        ui.label("Saving presets from the pedal");
        ui.horizontal(|ui| {
            ui.radio_value(&mut self.saving, Saving::Never, "Never");
            ui.radio_value(&mut self.saving, Saving::HoldToSave, "Hold-to-save (not built yet)");
        });
        ui.label("FX switches (presets using each block on your Axe)");
        let mut changed = false;
        for k in 0..7 {
            let cur = SLOT_CHOICES.iter().find(|x| x.0 == self.slots[k]).map(|x| x.1).unwrap_or("?");
            egui::ComboBox::from_id_salt(("slot", k)).width(210.0).selected_text(format!("FX {}: {}", k + 1, cur)).show_ui(ui, |ui| {
                for (id, name) in SLOT_CHOICES { if ui.selectable_value(&mut self.slots[k], id, name).changed() { changed = true; } }
            });
        }
        if changed { self.eng.lock().unwrap().set_slots(self.slots); }
        ui.small("Hold BANK + on the pedal for the settings menu (hold time, bank mode, CCs, …). Those are saved as you change them.");
        if ui.button("Save my choices to design-choices.txt").clicked() { self.save_choices(); }
        if !self.choices_msg.is_empty() { ui.small(&self.choices_msg); }
        ui.separator();
        ui.collapsing("Keyboard", |ui| {
            ui.monospace("FX 1-7      1 2 3 4 5 6 7\nSCN1-6,TAP  Q W E R T Y U\n1-5,B-,B+   A S D F G H J\nLooper      Z X C V\nKnobs: scroll or drag, click = push\nHold a key = hold the switch");
        });
        ui.horizontal(|ui| {
            ui.checkbox(&mut self.show_log, "MIDI log");
            let mut e = self.eng.lock().unwrap();
            ui.checkbox(&mut e.log_beats, "incl. beats/looper");
            if ui.small_button("clear").clicked() { e.log.clear(); }
        });
        if self.show_log {
            egui::ScrollArea::vertical().stick_to_bottom(true).max_height(ui.available_height()).show(ui, |ui| {
                let e = self.eng.lock().unwrap();
                for l in e.log.iter() {
                    let col = if l.dir == '>' { Color32::from_rgb(255, 190, 120) } else { Color32::from_rgb(150, 220, 160) };
                    ui.colored_label(col, egui::RichText::new(format!("{:>7.3} {} {}", l.ms as f32 / 1000.0, l.dir, l.text)).monospace().size(10.5));
                }
            });
        }
    }
}

fn lerp(a: Color32, b: Color32, t: f32) -> Color32 {
    let f = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t) as u8;
    Color32::from_rgb(f(a.r(), b.r()), f(a.g(), b.g()), f(a.b(), b.b()))
}

fn dashed_rect(p: &egui::Painter, r: Rect, dash: f32, st: Stroke) {
    let seg = |a: Pos2, b: Pos2| {
        let len = (b - a).length();
        let dir = (b - a) / len;
        let mut t = 0.0;
        while t < len { p.line_segment([a + dir * t, a + dir * (t + dash).min(len)], st); t += dash * 2.0; }
    };
    seg(r.left_top(), r.right_top());
    seg(r.right_top(), r.right_bottom());
    seg(r.right_bottom(), r.left_bottom());
    seg(r.left_bottom(), r.left_top());
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        // Keyboard footswitches (ignored while typing in a text field).
        if !ui.ctx().egui_wants_keyboard_input() {
            let map = key_map();
            ui.input(|i| {
                for ev in &i.events {
                    if let egui::Event::Key { key, pressed, repeat: false, .. } = ev {
                        if let Some(&(_, id)) = map.iter().find(|(k, _)| k == key) { self.key_down[id as usize] = *pressed; }
                    }
                }
            });
        }
        egui::Panel::right("side").exact_size(430.0).show(ui, |ui| {
            egui::ScrollArea::vertical().show(ui, |ui| self.side(ui));
        });
        egui::CentralPanel::default().frame(egui::Frame::NONE.fill(BG)).show(ui, |ui| self.pedal(ui));
        self.run_tour();
        self.sync_switches();
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(16));
    }
}

fn main() -> eframe::Result {
    let repo = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let repo = repo.canonicalize().unwrap_or(repo);
    let opts = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_inner_size([1480.0, 860.0]).with_title("Punk Axe controller simulator"),
        ..Default::default()
    };
    eframe::run_native("punk-axe-sim", opts, Box::new(move |_cc| Ok(Box::new(App::new(repo)))))
}
