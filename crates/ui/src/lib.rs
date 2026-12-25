//! The Dexide window. The plugin and the desktop app both show it.

#![forbid(unsafe_code)]

pub mod algorithm;
mod arp;
mod chords;
mod keyboard;
mod overlays;
mod panel;
pub mod theme;
mod watch;
mod widgets;

use std::{
    sync::{Arc, atomic::Ordering::Relaxed},
    time::Duration,
};

use dexide_core::{Settings, Shared, banks, params::index};
use egui::{Key, Ui};

pub use egui;
pub use overlays::{style, visuals};
pub use panel::{HEIGHT, WIDTH};

/// What the desktop app adds to the settings: sound card and MIDI ports.
pub trait Extras {
    /// Returns true if a setting was changed.
    fn settings(&mut self, ui: &mut Ui, settings: &mut Settings) -> bool;
}

/// The tabs at the top.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    Synth,
    Arp,
    Chords,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Overlay {
    None,
    Sounds,
    Save,
    Algorithms,
    Settings,
}

pub struct Gui {
    pub shared: Arc<Shared>,
    pub settings: Settings,
    /// The size of the panel now, 1 being 1200 by 890.
    pub scale: f32,
    /// True in the desktop app, where the computer keyboard plays notes.
    standalone: bool,
    keyboard: keyboard::Keyboard,
    /// The operator being edited, 1 to 6.
    pub selected: usize,
    pub page: Page,
    pub overlay: Overlay,
    touched: Option<(usize, f64)>,
    clipboard: Option<[f32; 21]>,
    time_cache: [(Option<[i32; 9]>, [String; 4]); 6],
    edited: (f64, bool),
    entries: Vec<overlays::Entry>,
    entry: usize,
    search: String,
    save_name: String,
    save_bank: String,
    save_slot: usize,
    /// The name typed last and the bank it stands for.
    save_target: (String, Option<dexide_core::engine::Cartridge>),
    pub tab: &'static str,
    message: String,
    watch: Option<watch::Watch>,
    chords: chords::View,
}

impl Gui {
    pub fn new(shared: Arc<Shared>, settings: Settings, standalone: bool) -> Self {
        settings.apply(&shared);
        Self {
            shared,
            scale: settings.zoom,
            settings,
            standalone,
            keyboard: Default::default(),
            selected: 1,
            page: Page::Synth,
            overlay: Overlay::None,
            touched: None,
            clipboard: None,
            time_cache: Default::default(),
            edited: (f64::MIN, false),
            entries: Vec::new(),
            entry: 0,
            search: String::new(),
            save_name: String::new(),
            save_bank: String::new(),
            save_slot: 0,
            save_target: Default::default(),
            tab: "Playing",
            message: String::new(),
            watch: None,
            chords: Default::default(),
        }
    }

    /// Call once for each new window.
    pub fn setup(ctx: &egui::Context) {
        theme::install_fonts(ctx);
        ctx.set_visuals(visuals());
        ctx.options_mut(|o| o.zoom_with_keyboard = false);
    }

    /// Draws the window and handles what the user does in it.
    pub fn show(&mut self, ui: &mut Ui, extras: Option<&mut dyn Extras>) {
        self.shared.empty_trash();
        let ctx = ui.ctx().clone();
        self.watch.get_or_insert_with(|| watch::Watch::new(ctx.clone(), self.shared.clone()));
        // The meters and envelope lights move, so draw about 30 times a second while there is sound.
        // In silence the watch wakes the window when something changes, and this is for the rest.
        let m = &self.shared.meters;
        let quiet = m.voices.load(Relaxed) == 0 && f32::from_bits(m.vu.load(Relaxed)) < 1e-3;
        ctx.request_repaint_after(Duration::from_millis(if quiet { 1000 } else { 33 }));
        self.keys(&ctx);

        let area = ui.max_rect();
        let s = (area.width() / WIDTH).min(area.height() / HEIGHT).max(0.2);
        self.scale = s;
        let origin = area.center() - egui::vec2(WIDTH, HEIGHT) * s / 2.0;
        style(ui, s);
        let c = theme::Canvas { p: ui.painter().clone(), origin, s };
        let shared = self.shared.clone();
        let mut touched = self.touched;
        let live = self.overlay == Overlay::None;
        self.panel(&mut widgets::Cx { ui, c: c.clone(), shared: &shared, touched: &mut touched, live });
        if !live {
            self.overlay(&mut widgets::Cx { ui, c, shared: &shared, touched: &mut touched, live: true }, extras);
        }
        self.touched = touched;
    }

    fn keys(&mut self, ctx: &egui::Context) {
        let free = !ctx.egui_wants_keyboard_input();
        if !self.standalone {
            return;
        }
        let (mut octave, mut velocity) = (self.settings.keyboard_octave, self.settings.keyboard_velocity);
        if self.keyboard.update(ctx, &self.shared, &mut octave, &mut velocity, free) {
            self.settings.keyboard_octave = octave;
            self.settings.keyboard_velocity = velocity;
        }
        if !free {
            return;
        }
        let pressed = |k| ctx.input(|i| i.key_pressed(k) && !i.modifiers.any());
        for (i, k) in [Key::Num1, Key::Num2, Key::Num3, Key::Num4, Key::Num5, Key::Num6].into_iter().enumerate() {
            if pressed(k) {
                self.selected = i + 1;
            }
        }
        if pressed(Key::Space) {
            self.play_or_stop();
        }
        if self.overlay == Overlay::None {
            if pressed(Key::ArrowLeft) {
                self.step_sound(-1);
            }
            if pressed(Key::ArrowRight) {
                self.step_sound(1);
            }
            if pressed(Key::Escape) {
                self.shared.push(dexide_core::Command::Panic);
            }
        }
    }

    /// The sound before or after this one. Past the end of a built-in bank it goes to the next.
    fn step_sound(&mut self, by: i32) {
        let slot = self.shared.slot() as i32 + by;
        if (0..32).contains(&slot) {
            return self.shared.select(slot as usize);
        }
        let bank = self.shared.bank().clone();
        let built_in = banks::BUILT_IN.iter().position(|b| b.0 == bank.name && bank.path.is_none());
        if let Some(i) = built_in {
            let n = banks::BUILT_IN.len() as i32;
            self.shared.load_bank(banks::built_in((i as i32 + by).rem_euclid(n) as usize));
        }
        self.shared.select(slot.rem_euclid(32) as usize);
    }

    /// Whether the sound differs from the bank, looked up a few times a second.
    fn edited(&mut self, now: f64) -> bool {
        if now - self.edited.0 > 0.15 {
            self.edited = (now, self.shared.is_edited());
        }
        self.edited.1
    }

    /// True while a text box has the keyboard.
    pub fn is_typing(&self, ctx: &egui::Context) -> bool {
        ctx.egui_wants_keyboard_input()
    }

    /// Opens a page straight away, for screenshots and tests.
    #[doc(hidden)]
    pub fn open(&mut self, page: &str) {
        match page {
            "sounds" => self.open_sounds(),
            "save" => self.open_save(),
            "algorithms" => self.overlay = Overlay::Algorithms,
            "" => self.overlay = Overlay::None,
            "arp" => self.page = Page::Arp,
            "chords" => self.page = Page::Chords,
            "chord sets" => (self.page, self.chords.sets_open) = (Page::Chords, true),
            "synth" => self.page = Page::Synth,
            tab => {
                self.overlay = Overlay::Settings;
                let tabs = ["Playing", "Controllers", "Engine and size", "Tuning", "DX7 link", "Audio and MIDI", "About"];
                self.tab = tabs.iter().find(|t| **t == tab).unwrap_or(&"Playing");
            }
        }
    }

    /// The parameter an operator control belongs to.
    pub fn operator_param(&self, what: usize) -> usize {
        index::operator(self.selected, what)
    }
}
