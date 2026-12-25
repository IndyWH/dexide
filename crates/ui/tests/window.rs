//! Drives the window with a pretend mouse and keyboard.

use std::sync::Arc;

use dexide_core::{Settings, Shared, banks, params::index as ix};
use dexide_ui::{Gui, HEIGHT, Page, WIDTH};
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
    w.click(680.0, 342.0);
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
    w.drag((137.0, 431.0), (107.0, 471.0));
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
    w.drag((768.0, 446.0), (768.0, 496.0));
    assert!(s.value(level) < 80.0);
    for _ in 0..2 {
        w.button(pos2(768.0, 446.0), true);
        w.button(pos2(768.0, 446.0), false);
    }
    assert_eq!(s.value(level), 99.0);
}

#[test]
fn a_sound_button_loads_its_sound() {
    let mut w = Window::new();
    w.click(234.0, 806.0);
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

#[test]
fn the_arp_has_a_tab_and_its_light_is_a_switch() {
    use ix::{ARP, arp};
    let mut w = Window::new();
    let s = w.shared();
    let on = |s: &Shared| s.is_on(ARP + arp::ON);
    // The light switches the arp and leaves the page where it is.
    w.click(193.0, 110.0);
    assert!(on(&s) && w.gui.page == Page::Synth);
    w.click(135.0, 110.0);
    assert!(on(&s) && w.gui.page == Page::Arp);
    w.click(193.0, 110.0);
    assert!(!on(&s) && w.gui.page == Page::Arp);

    // The third light of the pulse.
    w.click(212.0, 415.0);
    assert_eq!(s.arp_flips.load(std::sync::atomic::Ordering::Relaxed), 0b100);
    // The next shape, and round from the last to the first.
    w.click(720.0, 591.0);
    assert_eq!(s.value(ARP + arp::SHAPE), 8.0);
    s.set(ARP + arp::SHAPE, 48.0);
    w.click(720.0, 591.0);
    assert_eq!(s.value(ARP + arp::SHAPE), 1.0);
    // Density follows the mouse.
    w.drag((787.0, 542.0), (787.0, 582.0));
    assert!(s.value(ARP + arp::DENSITY) < 70.0);
    let dice = s.value(ARP + arp::DICE);
    w.click(1087.0, 725.0);
    assert_ne!(s.value(ARP + arp::DICE), dice);
    w.click(60.0, 110.0);
    assert_eq!(w.gui.page, Page::Synth);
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
        w.click(250.0, 351.0 + 14.0 + slot * 36.0);
        w.click(953.0, 689.0);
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
    let pages = ["", "arp", "arp", "chords", "chord sets", "synth", "sounds", "save", "algorithms", "Playing", "Controllers", "Engine and size", "Tuning", "DX7 link", "About"];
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

#[test]
fn the_chords_can_be_chosen_edited_and_undone() {
    use dexide_core::{
        AudioCore,
        params::index::{ARP, CHORDS, arp, chords},
    };
    use std::sync::atomic::Ordering::Relaxed;
    let mut w = Window::new();
    let s = w.shared();
    let mut core = AudioCore::new(s.clone(), 48000.0);
    let mut out = [0f32; 480];
    let line = |s: &dexide_core::Shared| -> Vec<String> {
        let (song, key) = (s.song(), s.value(CHORDS + chords::KEY) as u8);
        let part = s.value(CHORDS + chords::PART) as usize;
        song.parts[part].blocks().iter().map(|b| song.pads[b.pad as usize].name(key, song.minor)).collect()
    };
    w.click(260.0, 110.0);
    assert!(w.gui.page == Page::Chords && !s.is_on(CHORDS + chords::ON));
    w.click(329.0, 110.0);
    assert!(s.is_on(CHORDS + chords::ON), "the light on the tab is a switch");
    assert_eq!(line(&s), ["C", "G", "Am", "F"]);

    // The list of sets.
    w.click(146.0, 199.0);
    w.click(505.0, 397.0);
    assert_eq!(line(&s), ["D", "Bm", "Em", "A"]);
    assert_eq!((s.value(CHORDS + chords::KEY), s.value(ARP + arp::TEMPO)), (2.0, 107.0));
    w.click(241.0, 247.0);
    assert_eq!(line(&s), ["E♭", "Cm", "Fm", "B♭"], "a key higher");

    // A pad sounds while the mouse is down, and only then. The line is full, so it stays.
    w.frame(vec![Event::PointerMoved(pos2(550.0, 240.0))]);
    w.button(pos2(550.0, 240.0), true);
    (0..10).for_each(|_| core.process(&mut out, &[]));
    assert_eq!(s.meters.chord_pad.load(Relaxed), 2);
    w.button(pos2(550.0, 240.0), false);
    w.frame(vec![]);
    core.process(&mut out, &[]);
    assert_eq!(s.meters.chord_pad.load(Relaxed), u8::MAX);
    assert_eq!(line(&s).len(), 4);

    // A chord of the line is marked, changed, shortened, moved and taken away.
    w.click(460.0, 560.0);
    w.click(660.0, 240.0);
    assert_eq!(line(&s), ["E♭", "B♭", "Fm", "B♭"]);
    w.click(645.0, 478.0);
    let block = |s: &dexide_core::Shared, i: usize| s.song().parts[0].blocks()[i];
    assert_eq!((block(&s, 1).start, block(&s, 1).len), (32, 8));
    w.drag((350.0, 580.0), (421.0, 580.0));
    assert_eq!((block(&s, 1).start, block(&s, 1).len), (40, 8), "two beats later");
    w.drag((456.0, 580.0), (491.0, 580.0));
    assert_eq!((block(&s, 1).start, block(&s, 1).len), (40, 12), "a beat longer");
    w.click(1021.0, 478.0);
    assert_eq!(line(&s), ["E♭", "Fm", "B♭"]);
    for _ in 0..5 {
        w.click(1098.0, 478.0);
    }
    assert_eq!(line(&s), ["E♭", "Cm", "Fm", "B♭"], "back, step by step");
    w.click(1098.0, 478.0);
    assert_eq!((line(&s).join(" "), s.value(ARP + arp::TEMPO)), ("C G Am F".into(), 120.0));

    // An empty part fills up from the pads.
    w.click(178.0, 478.0);
    for x in [328.0, 660.0, 550.0] {
        w.click(x, 240.0);
    }
    assert_eq!(line(&s), ["C", "F", "Em"]);

    // A chord from the keys.
    s.midi([0x90, 62, 90]);
    s.midi([0x90, 66, 90]);
    s.midi([0x90, 69, 90]);
    core.process(&mut out, &[]);
    w.click(204.0, 381.0);
    assert_eq!(line(&s), ["C", "F", "D"]);

    // Space plays and stops.
    for (space, on) in [(true, true), (false, true), (true, false), (false, false)] {
        w.key(Key::Space, space);
        assert_eq!(s.playing.load(Relaxed), on);
    }
    w.click(1005.0, 110.0);
    assert!(s.playing.load(Relaxed));
    core.process(&mut out, &[]);
    w.frame(vec![]);
    w.click(1005.0, 110.0);
    assert!(!s.playing.load(Relaxed));
}
