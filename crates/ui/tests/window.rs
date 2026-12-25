//! Drives the window with a pretend mouse and keyboard.

use std::sync::Arc;

use dexide_core::{Settings, Shared, banks, params::index as ix};
use dexide_ui::{Gui, HEIGHT, WIDTH};
use egui::{Event, Key, Modifiers, PointerButton, Pos2, RawInput, Rect, pos2, vec2};

struct Window {
    ctx: egui::Context,
    gui: Gui,
    time: f64,
}

impl Window {
    fn new() -> Self {
        // Banks and settings go to a folder of their own, and no file manager is started.
        static ONCE: std::sync::Once = std::sync::Once::new();
        ONCE.call_once(|| {
            let dir = std::env::temp_dir().join(format!("dexide-test-{}", std::process::id()));
            // SAFETY: runs once, before any test reads the environment.
            unsafe {
                std::env::set_var("XDG_DATA_HOME", &dir);
                std::env::set_var("HOME", &dir);
                std::env::set_var("APPDATA", &dir);
                std::env::set_var("PATH", "");
            }
        });
        let ctx = egui::Context::default();
        Gui::setup(&ctx);
        let mut w = Self { ctx, gui: Gui::new(Shared::new(), Settings::default(), true), time: 0.0 };
        w.frame(vec![]);
        w
    }

    fn shared(&self) -> Arc<Shared> {
        self.gui.shared.clone()
    }

    fn frame(&mut self, events: Vec<Event>) {
        self.time += 0.03;
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(WIDTH, HEIGHT))),
            time: Some(self.time),
            events,
            ..Default::default()
        };
        let gui = &mut self.gui;
        // Nothing is drawn, so the pictures egui hands over are not needed.
        self.ctx.run_ui(input, |ui| gui.show(ui, None)).textures_delta.clear();
    }

    fn button(&mut self, at: Pos2, pressed: bool) {
        self.frame(vec![Event::PointerButton {
            pos: at,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        }]);
    }

    fn click(&mut self, x: f32, y: f32) {
        self.drag((x, y), (x, y));
        self.time += 1.0; // two clicks are not a double click
    }

    fn drag(&mut self, from: (f32, f32), to: (f32, f32)) {
        let (a, b) = (pos2(from.0, from.1), pos2(to.0, to.1));
        self.frame(vec![Event::PointerMoved(a)]);
        self.button(a, true);
        if a != b {
            for i in 1..=10 {
                self.frame(vec![Event::PointerMoved(a + (b - a) * i as f32 / 10.0)]);
            }
        }
        self.button(b, false);
        self.frame(vec![]);
    }

    fn key(&mut self, key: Key, pressed: bool) {
        self.frame(vec![Event::Key { key, physical_key: None, pressed, repeat: false, modifiers: Modifiers::NONE }]);
    }
}

#[test]
fn clicking_and_keys_pick_an_operator() {
    let mut w = Window::new();
    w.click(680.0, 300.0);
    assert_eq!(w.gui.selected, 3);
    w.key(Key::Num5, true);
    w.key(Key::Num5, false);
    assert_eq!(w.gui.selected, 5);
}

#[test]
fn dragging_a_dot_moves_speed_and_level() {
    let mut w = Window::new();
    let s = w.shared();
    let rate = ix::operator(1, ix::op::RATE + 1);
    let level = ix::operator(1, ix::op::LEVEL + 1);
    let before = (s.value(rate), s.value(level));
    // The second dot of operator 1's envelope in the first sound.
    w.drag((137.0, 389.0), (107.0, 429.0));
    let after = (s.value(rate), s.value(level));
    assert!(after.0 > before.0 + 10.0, "left is faster: {before:?} to {after:?}");
    assert!(after.1 < before.1 - 20.0, "down is quieter: {before:?} to {after:?}");
}

#[test]
fn a_knob_follows_the_mouse_and_a_double_click_brings_it_back() {
    let mut w = Window::new();
    let s = w.shared();
    let level = ix::operator(1, ix::op::OUT_LEVEL);
    assert_eq!(s.value(level), 99.0);
    w.drag((768.0, 404.0), (768.0, 454.0));
    assert!(s.value(level) < 80.0);
    for _ in 0..2 {
        w.button(pos2(768.0, 404.0), true);
        w.button(pos2(768.0, 404.0), false);
    }
    assert_eq!(s.value(level), 99.0);
}

#[test]
fn a_sound_button_loads_its_sound() {
    let mut w = Window::new();
    w.click(234.0, 764.0);
    let s = w.shared();
    assert_eq!(s.slot(), 9);
    assert_eq!(s.program(), s.bank().cartridge.unpack(9));
}

#[test]
fn the_computer_keyboard_plays_and_lets_go() {
    use dexide_core::Command;
    let mut w = Window::new();
    let s = w.shared();
    while s.commands.pop().is_some() {}
    let take = |w: &mut Window| {
        let mut v = Vec::new();
        while let Some(c) = w.gui.shared.commands.pop() {
            if let Command::Midi(m) = c {
                v.push(m);
            }
        }
        v
    };
    w.key(Key::D, true);
    assert_eq!(take(&mut w), [[0x90, 64, 100]]);
    w.key(Key::X, true); // an octave up while the note is held
    w.key(Key::D, false);
    assert_eq!(take(&mut w), [[0x80, 64, 0]]);
    w.key(Key::W, true);
    assert_eq!(take(&mut w), [[0x90, 73, 100]]);
    // Leaving the window lets go of the note.
    w.time += 0.03;
    let gui = &mut w.gui;
    let input = RawInput { focused: false, time: Some(w.time), ..Default::default() };
    w.ctx.run_ui(input, |ui| gui.show(ui, None)).textures_delta.clear();
    assert_eq!(take(&mut w), [[0x80, 73, 0]]);
}

/// For the tests that write banks, as they share a folder.
static FOLDER: std::sync::Mutex<()> = std::sync::Mutex::new(());

#[test]
fn saving_twice_keeps_both_sounds() {
    let _turn = FOLDER.lock().unwrap_or_else(|e| e.into_inner());
    let mut w = Window::new();
    let s = w.shared();
    let save = |w: &mut Window, from: usize, slot: f32| {
        w.gui.shared.load_bank(banks::built_in(from));
        w.gui.shared.select(3);
        w.gui.open("save");
        w.frame(vec![]);
        w.click(250.0, 330.0 + 14.0 + slot * 36.0);
        w.click(953.0, 668.0);
        w.gui.open("");
        w.frame(vec![]);
    };
    save(&mut w, 1, 4.0);
    save(&mut w, 2, 5.0);
    let bank = banks::open(&banks::bank_dir().join("My sounds.syx")).unwrap().0;
    assert!(bank.cartridge.unpack(4) == banks::built_in(1).cartridge.unpack(3));
    assert_eq!(bank.cartridge.unpack(5), banks::built_in(2).cartridge.unpack(3));
    assert_eq!((s.slot(), s.bank().name.as_str()), (5, "My sounds"));
}

/// Clicks, drags and types everywhere, on every page. Nothing may panic.
#[test]
fn a_monkey_at_the_controls() {
    let _turn = FOLDER.lock().unwrap_or_else(|e| e.into_inner());
    let mut w = Window::new();
    let mut seed = 7u64;
    let mut r = |n: u32| {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (seed >> 33) as u32 % n
    };
    let pages = ["", "sounds", "save", "algorithms", "Playing", "Controllers", "Engine and size", "Tuning", "DX7 link", "About"];
    for i in 0..1500 {
        if i % 25 == 0 {
            w.gui.open(pages[r(pages.len() as u32) as usize]);
        }
        let at = |r: &mut dyn FnMut(u32) -> u32| (r(WIDTH as u32) as f32, r(HEIGHT as u32) as f32);
        match r(8) {
            0..=3 => {
                let (x, y) = at(&mut r);
                w.click(x, y);
            }
            4 | 5 => {
                let (a, b) = (at(&mut r), at(&mut r));
                w.drag(a, b);
            }
            6 => {
                let (x, y) = at(&mut r);
                let (delta, unit) = (vec2(0.0, r(200) as f32 - 100.0), egui::MouseWheelUnit::Point);
                w.frame(vec![Event::PointerMoved(pos2(x, y))]);
                w.frame(vec![Event::MouseWheel { unit, delta, modifiers: Modifiers::NONE, phase: egui::TouchPhase::Move, source: egui::MouseWheelSource::Wheel }]);
            }
            _ => {
                let key = [Key::A, Key::Num3, Key::ArrowLeft, Key::ArrowRight, Key::Escape, Key::Z][r(6) as usize];
                w.key(key, true);
                w.frame(vec![Event::Text("ö9 -".into())]);
                w.key(key, false);
            }
        }
    }
    // The state it leaves behind can be saved and read again.
    let s = w.shared();
    Shared::new().load_state(&s.save_state()).unwrap();
}
