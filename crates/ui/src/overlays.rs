//! What opens on top of the panel: sounds, saving, algorithms and settings.

use std::{path::Path, sync::atomic::Ordering::Relaxed};

use dexide_core::{
    Bank, Command, banks,
    engine::Cartridge,
    params::{MOD_SOURCES, index as ix, params},
};
use egui::{Align2, Id, Rect, Sense, Ui, vec2};

use crate::{
    Extras, Gui, Overlay,
    algorithm::layout,
    panel::{HEIGHT, WIDTH},
    theme::*,
    widgets::Cx,
};

/// A bank in the list on the left.
#[derive(Clone, PartialEq)]
pub(crate) enum Source {
    BuiltIn(usize),
    File(std::path::PathBuf),
}

pub(crate) struct Entry {
    pub title: String,
    /// Shown above the first of its kind.
    pub section: &'static str,
    pub source: Source,
    /// All its sound names, for the search box.
    pub sounds: Vec<String>,
}

/// Reads every bank there is, built in or on disk.
pub(crate) fn scan() -> Vec<Entry> {
    let names = |b: &dexide_core::Bank| (0..32).map(|i| b.cartridge.name(i).trim_end().to_string()).collect();
    let mut v: Vec<Entry> = Vec::new();
    let mut files = |dir: &Path, section: &'static str| {
        for path in banks::list(dir) {
            if let Ok((bank, _)) = banks::open(&path) {
                v.push(Entry { title: bank.name.clone(), section, sounds: names(&bank), source: Source::File(path) });
            }
        }
    };
    files(&banks::bank_dir(), "Your banks");
    if let Some(dir) = banks::dexed_bank_dir() {
        files(&dir, "Dexed's folder");
    }
    v.extend((0..banks::BUILT_IN.len()).map(|i| {
        let b = banks::built_in(i);
        Entry { title: b.name.clone(), section: "Built in", sounds: names(&b), source: Source::BuiltIn(i) }
    }));
    v
}

impl Gui {
    pub(crate) fn open_sounds(&mut self) {
        self.entries = scan();
        let name = self.shared.bank().name.clone();
        self.entry = self.entries.iter().position(|e| e.title == name).unwrap_or(0);
        self.overlay = Overlay::Sounds;
    }

    pub(crate) fn open_save(&mut self) {
        self.save_name = self.shared.voice_name().trim_end().to_string();
        self.save_slot = self.shared.slot();
        let bank = self.shared.bank();
        // A built-in bank is never written to; the copy gets a name of its own.
        let own = bank.path.as_ref().is_some_and(|p| p.starts_with(banks::bank_dir()));
        self.save_bank = if own { bank.name.clone() } else { "My sounds".into() };
        drop(bank);
        self.save_target = Default::default();
        self.overlay = Overlay::Save;
    }

    /// The file a bank of this name is kept in, or None if the name cannot be used.
    fn bank_file(name: &str) -> Option<(String, std::path::PathBuf)> {
        let file: String = name.trim().chars().filter(|c| c.is_alphanumeric() || " -_.()".contains(*c)).collect();
        let file = file.trim_matches(['.', ' ']).to_string();
        let path = banks::bank_dir().join(format!("{file}.syx"));
        (!file.is_empty()).then_some((file, path))
    }

    /// The bank that the save page writes to. One that exists keeps its other sounds; a new one
    /// starts as a copy of the bank in use.
    fn target_bank(&mut self) -> &Cartridge {
        if self.save_target.0 != self.save_bank || self.save_target.1.is_none() {
            let existing = Self::bank_file(&self.save_bank).filter(|(_, p)| p.is_file()).map(|(_, p)| banks::open(&p));
            let cartridge = match existing {
                Some(Ok((bank, _))) => bank.cartridge,
                _ => self.shared.bank().cartridge.clone(),
            };
            self.save_target = (self.save_bank.clone(), Some(cartridge));
        }
        self.save_target.1.get_or_insert_default()
    }

    pub(crate) fn overlay(&mut self, cx: &mut Cx, extras: Option<&mut dyn Extras>) {
        let c = cx.c.clone();
        let full = c.rect(0.0, 0.0, WIDTH, HEIGHT);
        // Swallows clicks meant for the panel; a click outside the box closes it.
        let back = cx.ui.interact(cx.ui.max_rect(), Id::unique("backdrop"), Sense::click());
        c.p.rect_filled(cx.ui.max_rect(), 0.0, GROOVE.gamma_multiply(0.82));
        let (w, h, title) = match self.overlay {
            Overlay::Sounds => (1100.0, 700.0, "Sounds"),
            Overlay::Save => (880.0, 560.0, "Save this sound"),
            Overlay::Algorithms => (1120.0, 760.0, "Pick an algorithm"),
            Overlay::Settings => (900.0, 640.0, "Settings"),
            Overlay::None => return,
        };
        let r = Rect::from_center_size(full.center(), vec2(w, h) * c.s);
        cx.ui.interact(r, Id::unique("overlay box"), Sense::click());
        c.plate(r);
        c.outline(r, 8.0, 1.5, LINE);
        let (x, y) = ((WIDTH - w) / 2.0, (HEIGHT - h) / 2.0);
        c.text(c.pos(x + 24.0, y + 32.0), Align2::LEFT_CENTER, 24.0, true, INK, title);
        let close = cx.button(c.rect(x + w - 102.0, y + 14.0, 84.0, 36.0), "Close", NEUTRAL, 15.5);
        let escape = cx.ui.input(|i| i.key_pressed(egui::Key::Escape));
        let outside = back.clicked() && cx.ui.input(|i| i.pointer.interact_pos()).is_some_and(|p| !r.contains(p));
        if close.clicked() || escape || outside {
            self.overlay = Overlay::None;
            self.message.clear();
            return;
        }
        match self.overlay {
            Overlay::Sounds => self.sounds(cx, x, y, w, h),
            Overlay::Save => self.save(cx, x, y, w, h),
            Overlay::Algorithms => self.algorithms(cx, x, y, w, h),
            Overlay::Settings => self.settings_page(cx, x, y, w, h, extras),
            Overlay::None => {}
        }
        if !self.message.is_empty() {
            c.text(c.pos(x + 24.0, y + h - 22.0), Align2::LEFT_CENTER, 14.5, false, NEUTRAL, &self.message);
        }
    }

    fn algorithms(&mut self, cx: &mut Cx, x: f32, y: f32, w: f32, h: f32) {
        let c = cx.c.clone();
        c.text(
            c.pos(x + 250.0, y + 34.0),
            Align2::LEFT_CENTER,
            15.0,
            false,
            SOFT,
            "Orange operators are heard. The teal ones above shape them.",
        );
        let (cw, ch) = ((w - 48.0) / 8.0, (h - 80.0) / 4.0);
        let now = self.shared.value(ix::ALGORITHM) as usize - 1;
        for a in 0..32 {
            let r = c.rect(x + 24.0 + (a % 8) as f32 * cw, y + 64.0 + (a / 8) as f32 * ch, cw - 6.0, ch - 6.0);
            let resp = cx.ui.interact(r, Id::unique(("algorithm", a)), Sense::click());
            c.fill(r, 6.0, if resp.hovered() { PLATE_EDGE } else { PANEL });
            if a == now {
                c.outline(r, 6.0, 2.6, INK);
            }
            c.text(r.left_top() + vec2(10.0, 14.0) * c.s, Align2::LEFT_CENTER, 15.0, true, INK, a + 1);
            let area = Rect::from_min_max(r.left_top() + vec2(8.0, 26.0) * c.s, r.right_bottom() - vec2(8.0, 6.0) * c.s);
            self.draw_algorithm(cx, layout(a), area, 0.85, false);
            if resp.clicked() {
                self.shared.set_once(ix::ALGORITHM, a as f32 + 1.0);
                self.overlay = Overlay::None;
            }
        }
    }

    fn sounds(&mut self, cx: &mut Cx, x: f32, y: f32, w: f32, h: f32) {
        let c = cx.c.clone();
        let hint = "Click a sound to load it, then play. Close when you have found one.";
        c.text(c.pos(x + 124.0, y + 34.0), Align2::LEFT_CENTER, 15.0, false, SOFT, hint);
        let search = self.search.trim().to_lowercase();
        let matches = |s: &str| s.to_lowercase().contains(&search);

        // The banks.
        let left = c.rect(x + 24.0, y + 64.0, 300.0, h - 116.0);
        let mut pick = None;
        child(cx.ui, &c, left, |ui| {
            ui.horizontal(|ui| {
                ui.label("Find:");
                ui.add(egui::TextEdit::singleline(&mut self.search).desired_width(210.0 * c.s).hint_text("name of a sound"));
            });
            ui.add_space(6.0 * c.s);
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                let mut section = "";
                for (i, e) in self.entries.iter().enumerate() {
                    if !search.is_empty() && !matches(&e.title) && !e.sounds.iter().any(|s| matches(s)) {
                        continue;
                    }
                    if e.section != section {
                        section = e.section;
                        ui.add_space(4.0 * c.s);
                        ui.colored_label(SHAPES, section);
                    }
                    if ui.selectable_label(i == self.entry, &e.title).clicked() {
                        pick = Some(i);
                    }
                }
            });
        });
        if let Some(i) = pick {
            self.entry = i;
        }

        // Its 32 sounds.
        let now = self.shared.bank().name.clone();
        let slot = self.shared.slot();
        if let Some(e) = self.entries.get(self.entry) {
            c.text(c.pos(x + 348.0, y + 80.0), Align2::LEFT_CENTER, 18.0, true, INK, &e.title);
            let (cw, ch) = ((w - 372.0) / 4.0, (h - 160.0) / 8.0);
            let mut load = None;
            for (i, name) in e.sounds.iter().enumerate() {
                let (col, row) = ((i / 8) as f32, (i % 8) as f32);
                let r = c.rect(x + 348.0 + col * cw, y + 104.0 + row * ch, cw - 8.0, ch - 8.0);
                let on = e.title == now && i == slot;
                let found = search.is_empty() || matches(name) || matches(&e.title);
                let color = if on { INK } else if found { TEAL } else { mix(PLATE, TEAL, 0.35) };
                let resp = cx.ui.interact(r, Id::unique(("browse", i)), Sense::click());
                c.membrane(r, color, resp.hovered(), resp.is_pointer_button_down_on());
                c.text(r.left_center() + vec2(28.0 * c.s, 0.0), Align2::RIGHT_CENTER, 13.0, false, DARK_INK, i + 1);
                c.text(r.left_center() + vec2(38.0 * c.s, 0.0), Align2::LEFT_CENTER, 16.0, true, DARK_INK, name);
                if resp.clicked() {
                    load = Some(i);
                }
            }
            if let Some(i) = load {
                let source = e.source.clone();
                self.load(&source, i);
            }
        }
        if cx.button(c.rect(x + 24.0, y + h - 44.0, 150.0, 30.0), "Open my folder", NEUTRAL, 14.0).clicked() {
            let _ = std::fs::create_dir_all(banks::bank_dir());
            open_folder(&banks::bank_dir());
        }
        if cx.button(c.rect(x + 184.0, y + h - 44.0, 140.0, 30.0), "Look again", NEUTRAL, 14.0).clicked() {
            self.entries = scan();
        }
        if self.message.is_empty() {
            let text = "Put .syx files in your folder and they show up here.";
            c.text(c.pos(x + 348.0, y + h - 29.0), Align2::LEFT_CENTER, 14.0, false, SOFT, text);
        }
    }

    fn load(&mut self, source: &Source, slot: usize) {
        self.message.clear();
        let bank = match source {
            Source::BuiltIn(i) => banks::built_in(*i),
            Source::File(path) => match banks::open(path) {
                Ok((bank, warning)) => {
                    self.message = warning.unwrap_or_default().into();
                    bank
                }
                Err(e) => {
                    self.message = format!("This bank could not be read: {e}");
                    return;
                }
            },
        };
        self.shared.load_bank(bank);
        self.shared.select(slot);
    }

    fn save(&mut self, cx: &mut Cx, x: f32, y: f32, w: f32, h: f32) {
        let c = cx.c.clone();
        let label = |n: &str, text: &str, dy: f32| {
            c.text(c.pos(x + 24.0, y + dy), Align2::LEFT_CENTER, 16.0, true, SHAPES, n);
            c.text(c.pos(x + 48.0, y + dy), Align2::LEFT_CENTER, 16.0, true, INK, text);
        };
        label("1", "Name the sound", 82.0);
        label("2", "Name the bank it goes in", 122.0);
        label("3", "Pick a place. The sound that is there now is replaced.", 162.0);
        child(cx.ui, &c, c.rect(x + 280.0, y + 66.0, 260.0, 34.0), |ui| {
            ui.add(egui::TextEdit::singleline(&mut self.save_name).char_limit(10).desired_width(200.0 * c.s));
        });
        child(cx.ui, &c, c.rect(x + 280.0, y + 106.0, 360.0, 34.0), |ui| {
            ui.add(egui::TextEdit::singleline(&mut self.save_bank).char_limit(60).desired_width(320.0 * c.s));
        });
        let (cw, ch) = ((w - 48.0) / 4.0, 36.0);
        let target = self.target_bank();
        let names: Vec<String> = (0..32).map(|i| target.name(i)).collect();
        for (i, name) in names.iter().enumerate() {
            let r = c.rect(x + 24.0 + (i / 8) as f32 * cw, y + 186.0 + (i % 8) as f32 * ch, cw - 8.0, ch - 7.0);
            let resp = cx.ui.interact(r, Id::unique(("place", i)), Sense::click());
            if resp.clicked() {
                self.save_slot = i;
            }
            let on = self.save_slot == i;
            c.membrane(r, if on { PLUM } else { TEAL }, resp.hovered(), false);
            c.text(r.left_center() + vec2(26.0 * c.s, 0.0), Align2::RIGHT_CENTER, 13.0, false, DARK_INK, i + 1);
            let text = if on { self.save_name.trim() } else { name.as_str() };
            c.text(r.left_center() + vec2(36.0 * c.s, 0.0), Align2::LEFT_CENTER, 14.5, true, DARK_INK, text);
        }
        if cx.button(c.rect(x + w - 164.0, y + h - 56.0, 140.0, 40.0), "Save", PLUM, 17.0).clicked() {
            self.save_now();
        }
    }

    fn save_now(&mut self) {
        let Some((name, path)) = Self::bank_file(&self.save_bank) else {
            self.message = "Give the bank a name first.".into();
            return;
        };
        if path.is_file() {
            // Never write over a file that cannot be read back.
            if let Err(e) = banks::open(&path) {
                self.message = format!("“{name}” exists but could not be read, so nothing was saved: {e}");
                return;
            }
        }
        let sound = if self.save_name.trim().is_empty() { "NO NAME" } else { self.save_name.trim_end() }.to_string();
        let mut program = self.shared.program();
        // A name that was not touched keeps its own bytes; some hold characters only a DX7 has.
        if program.name().trim_end() != sound {
            program.set_name(&sound);
        }
        let slot = self.save_slot;
        let mut cartridge = self.target_bank().clone();
        cartridge.pack(&program, slot);
        match banks::save(&cartridge, &path) {
            Ok(()) => {
                self.shared.set_voice_name_of(&program);
                self.shared.load_bank(Bank { cartridge, name: name.clone(), path: Some(path) });
                self.shared.set_slot(slot);
                self.save_target = Default::default();
                self.message = format!("Saved as sound {} in “{name}”.", slot + 1);
            }
            Err(e) => self.message = format!("The bank could not be saved: {e}"),
        }
    }

    fn settings_page(&mut self, cx: &mut Cx, x: f32, y: f32, w: f32, h: f32, extras: Option<&mut dyn Extras>) {
        let c = cx.c.clone();
        let mut tabs = vec!["Playing", "Controllers", "Engine and size", "Tuning", "DX7 link"];
        if extras.is_some() {
            tabs.push("Audio and MIDI");
        }
        tabs.push("About");
        let tw = (w - 48.0) / tabs.len() as f32;
        for (i, name) in tabs.iter().enumerate() {
            let r = c.rect(x + 24.0 + i as f32 * tw, y + 62.0, tw - 6.0, 34.0);
            if cx.button(r, name, if self.tab == *name { INK } else { TEAL }, 14.5).clicked() {
                self.tab = name;
                self.message.clear();
            }
        }
        let (x, y) = (x + 24.0, y + 116.0);
        let area = c.rect(x, y, w - 48.0, h - 160.0);
        let head = |text: &str, dx: f32, dy: f32| {
            c.text(c.pos(x + dx, y + dy), Align2::LEFT_CENTER, 17.0, true, INK, text);
        };
        let note = |text: &str, dx: f32, dy: f32| {
            c.text(c.pos(x + dx, y + dy), Align2::LEFT_CENTER, 14.5, false, SOFT, text);
        };
        match self.tab {
            "Playing" => {
                head("One note at a time", 0.0, 12.0);
                cx.toggle(c.rect(x, y + 30.0, 150.0, 30.0), ix::MONO, "Mono");
                note("Held keys: which one sounds", 180.0, 45.0);
                cx.choice(c.rect(x + 390.0, y + 30.0, 330.0, 30.0), ix::MONO_PRIORITY, word_choice(ix::MONO_PRIORITY));
                head("Glide", 0.0, 96.0);
                cx.knob(x, y + 112.0, ix::PORTAMENTO, "Time", NEUTRAL);
                cx.toggle(c.rect(x + 90.0, y + 128.0, 200.0, 30.0), ix::GLISSANDO, "In semitone steps");
                head("Pitch wheel", 400.0, 96.0);
                cx.knob(x + 400.0, y + 112.0, ix::BEND_UP, "Up", NEUTRAL);
                cx.knob(x + 480.0, y + 112.0, ix::BEND_DOWN, "Down", NEUTRAL);
                cx.knob(x + 560.0, y + 112.0, ix::BEND_STEP, "Step", NEUTRAL);
                note("in semitones", 650.0, 140.0);
                head("MPE keyboards", 0.0, 226.0);
                note("Each note has its own channel, as on a Seaboard.", 0.0, 250.0);
                cx.toggle(c.rect(x, y + 270.0, 150.0, 30.0), ix::MPE, "MPE");
                cx.knob(x + 180.0, y + 262.0, ix::MPE_BEND, "Bend range", NEUTRAL);
                head("Velocity", 400.0, 226.0);
                note("A DX7 keyboard reaches 100, not 127.", 400.0, 250.0);
                let on = self.shared.normalize_velocity.load(Relaxed);
                if self.flag(cx, x + 400.0, y + 270.0, 260.0, on, "Scale velocity to the DX7") {
                    self.settings.normalize_velocity = !on;
                    self.keep_settings();
                }
            }
            "Controllers" => {
                head("What the wheels and pedals change", 0.0, 12.0);
                for (n, t) in ["How much", "Pitch", "Loudness", "EG bias"].iter().enumerate() {
                    note(t, 190.0 + n as f32 * 150.0, 44.0);
                }
                for (s, source) in MOD_SOURCES.iter().enumerate() {
                    let dy = 62.0 + s as f32 * 82.0;
                    head(source, 0.0, dy + 34.0);
                    cx.knob(x + 190.0, y + dy, ix::modulation(s, 0), "Range", NEUTRAL);
                    for what in 1..4 {
                        let r = c.rect(x + 190.0 + what as f32 * 150.0, y + dy + 18.0, 110.0, 30.0);
                        let i = ix::modulation(s, what);
                        cx.toggle(r, i, if self.shared.is_on(i) { "On" } else { "Off" });
                    }
                }
                note("To tie any knob to a MIDI controller, right-click the knob and choose Learn.", 0.0, 410.0);
            }
            "Engine and size" => {
                head("How the sine waves are made", 0.0, 12.0);
                cx.choice(c.rect(x, y + 34.0, 620.0, 40.0), ix::ENGINE, word_choice(ix::ENGINE));
                for (n, t) in [
                    "Mark I: the 12-bit arithmetic of the first DX7. A little grit in quiet notes. The usual choice.",
                    "Modern (24-bit): clean sine waves with no rounding.",
                    "OPL: the coarser sums of the sound chips in 1990s PC sound cards.",
                ]
                .iter()
                .enumerate()
                {
                    note(t, 0.0, 104.0 + n as f32 * 28.0);
                }
                head("Size of the window", 0.0, 220.0);
                note("Pick a size, or drag a corner of the window. Everything grows with it.", 0.0, 246.0);
                for (n, percent) in [60, 75, 100, 125, 150, 200].into_iter().enumerate() {
                    let r = c.rect(x + n as f32 * 92.0, y + 268.0, 84.0, 36.0);
                    if cx.button(r, &format!("{percent}%"), TEAL, 15.0).clicked() {
                        let size = vec2(WIDTH, HEIGHT) * percent as f32 / 100.0;
                        cx.ui.ctx().send_viewport_cmd(egui::ViewportCommand::InnerSize(size));
                    }
                }
            }
            "Tuning" => self.tuning_page(cx, &c, area),
            "DX7 link" => {
                head("Use Dexide with a real DX7", 0.0, 12.0);
                note("Dexide answers a DX7's own messages over MIDI: single sounds, whole banks and single changes.", 0.0, 40.0);
                let on = self.shared.send_edits.load(Relaxed);
                if self.flag(cx, x, y + 64.0, 330.0, on, "Send every change to the DX7") {
                    self.settings.send_edits = !on;
                    self.keep_settings();
                }
                note("MIDI channel", 0.0, 128.0);
                let ch = self.settings.sysex_channel;
                if cx.button(c.rect(x + 110.0, y + 112.0, 34.0, 32.0), "−", NEUTRAL, 18.0).clicked() {
                    self.settings.sysex_channel = ch.saturating_sub(1);
                    self.keep_settings();
                }
                c.text(c.pos(x + 166.0, y + 128.0), Align2::CENTER_CENTER, 18.0, true, INK, ch + 1);
                if cx.button(c.rect(x + 188.0, y + 112.0, 34.0, 32.0), "+", NEUTRAL, 18.0).clicked() {
                    self.settings.sysex_channel = (ch + 1).min(15);
                    self.keep_settings();
                }
                if cx.button(c.rect(x, y + 170.0, 200.0, 38.0), "Send this sound", TEAL, 15.5).clicked() {
                    self.shared.push(Command::SendVoice);
                    self.message = "Sent.".into();
                }
                if cx.button(c.rect(x + 214.0, y + 170.0, 200.0, 38.0), "Send the whole bank", TEAL, 15.5).clicked() {
                    self.shared.push(Command::SendBank);
                    self.message = "Sent. The DX7 needs its memory protection off to accept a bank.".into();
                }
            }
            "Audio and MIDI" => {
                if let Some(e) = extras {
                    let settings = &mut self.settings;
                    let mut changed = false;
                    child(cx.ui, &c, area, |ui| changed = e.settings(ui, settings));
                    if changed {
                        self.keep_settings();
                    }
                }
            }
            _ => {
                child(cx.ui, &c, area, |ui| {
                    ui.heading(format!("Dexide {}", env!("CARGO_PKG_VERSION")));
                    ui.label("Dexed, rewritten in Rust. Free software under the GNU GPL, version 3 or later.");
                    ui.add_space(8.0 * c.s);
                    ui.label("Dexed is by Pascal Gauthier (asb2m10) and its contributors.");
                    ui.label("The FM engine is msfa, by Raph Levien and Google.");
                    ui.label("The filter is by Filatov Vadim, from OB-Xd. Portamento is by Jean Pierre Cimalando.");
                    ui.label("Microtuning follows the Surge Synth Team's tuning library and ODDSound's MTS-ESP.");
                    ui.label("The SynprezFM banks were compiled by Jean-Marc Desprez.");
                    ui.label("The typeface is Atkinson Hyperlegible Next, by the Braille Institute.");
                    ui.add_space(8.0 * c.s);
                    ui.label("DX7 is a trademark of Yamaha, which has no part in this program.");
                });
            }
        }
    }

    /// An on/off setting that is not a parameter. True if it was clicked.
    fn flag(&self, cx: &mut Cx, x: f32, y: f32, w: f32, on: bool, name: &str) -> bool {
        let r = cx.c.rect(x, y, w, 30.0);
        let resp = cx.ui.interact(r, Id::unique(("flag", name)), Sense::click());
        cx.c.fill(r, 5.0, if resp.hovered() { PLATE_EDGE } else { GROOVE });
        cx.c.lamp(r.left_center() + vec2(12.0 * cx.c.s, 0.0), on);
        let at = r.left_center() + vec2(22.0 * cx.c.s, 0.0);
        cx.c.text(at, Align2::LEFT_CENTER, 14.5, on, if on { INK } else { SOFT }, name);
        resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, true, on, name));
        resp.clicked()
    }

    pub(crate) fn keep_settings(&mut self) {
        self.settings.apply(&self.shared);
        if let Err(e) = self.settings.save() {
            self.message = format!("The settings could not be saved: {e}");
        }
    }

    fn tuning_page(&mut self, cx: &mut Cx, c: &Canvas, area: Rect) {
        let files = self.shared.tuning();
        let dir = banks::data_dir().join("Tunings");
        let mut result = None;
        child(cx.ui, c, area, |ui| {
            ui.heading("Other tunings");
            ui.label("Dexide reads Scala files: a scale (.scl), a keyboard map (.kbm), or both.");
            ui.label("Put them in your tunings folder and they show up here.");
            ui.add_space(8.0 * c.s);
            ui.horizontal(|ui| {
                ui.label("In use:");
                let plain = files.scl.is_none() && files.kbm.is_none();
                ui.strong(if plain { "Standard tuning" } else { files.description.as_str() });
                if files.kbm.is_some() {
                    ui.label("with a keyboard map");
                }
            });
            ui.horizontal(|ui| {
                if ui.button("Back to standard tuning").clicked() {
                    result = Some(self.shared.set_tuning(None, None));
                }
                if ui.button("Open my tunings folder").clicked() {
                    let _ = std::fs::create_dir_all(&dir);
                    open_folder(&dir);
                }
            });
            ui.add_space(8.0 * c.s);
            let mut list: Vec<_> = std::fs::read_dir(&dir).into_iter().flatten().flatten().map(|e| e.path()).collect();
            list.sort();
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                for path in list {
                    let ext = path.extension().unwrap_or_default().to_string_lossy().to_lowercase();
                    let name = path.file_name().unwrap_or_default().to_string_lossy().to_string();
                    if (ext != "scl" && ext != "kbm") || !ui.selectable_label(false, name).clicked() {
                        continue;
                    }
                    // Old scale files are often not in UTF-8; only their comments suffer.
                    let read = std::fs::read(&path).map(|d| String::from_utf8_lossy(&d).into_owned());
                    result = Some(match read {
                        Ok(text) if text.len() > 65536 => Err("This file is too large to be a tuning.".into()),
                        Ok(text) if ext == "scl" => self.shared.set_tuning(Some(text), files.kbm.clone()),
                        Ok(text) => self.shared.set_tuning(files.scl.clone(), Some(text)),
                        Err(e) => Err(e.to_string()),
                    });
                }
            });
        });
        match result {
            Some(Ok(())) => self.message = "Tuning changed. It holds for the next notes you play.".into(),
            Some(Err(e)) => self.message = e,
            None => {}
        }
    }
}

fn word_choice(i: usize) -> impl Fn(&Canvas, Rect, usize, egui::Color32) {
    move |c, r, n, ink| {
        c.text(r.center(), Align2::CENTER_CENTER, 15.0, true, ink, params()[i].show(n as f32));
    }
}

/// Ordinary egui content inside the panel, in the panel's sizes and colours.
pub(crate) fn child(ui: &mut Ui, c: &Canvas, r: Rect, add: impl FnOnce(&mut Ui)) {
    let mut ui = ui.new_child(egui::UiBuilder::new().max_rect(r).layout(egui::Layout::top_down(egui::Align::Min)));
    style(&mut ui, c.s);
    add(&mut ui);
}

pub fn style(ui: &mut Ui, s: f32) {
    use egui::TextStyle::*;
    let st = ui.style_mut();
    for (style, size) in [(Small, 13.0), (Body, 15.5), (Button, 15.5), (Heading, 20.0), (Monospace, 15.5)] {
        st.text_styles.insert(style, egui::FontId::proportional(size * s));
    }
    st.spacing.item_spacing = vec2(9.0, 6.0) * s;
    st.spacing.button_padding = vec2(10.0, 5.0) * s;
    st.spacing.interact_size = vec2(40.0, 28.0) * s;
    st.spacing.combo_width = 260.0 * s;
    st.spacing.icon_width = 18.0 * s;
}

pub fn visuals() -> egui::Visuals {
    let mut v = egui::Visuals::dark();
    v.override_text_color = Some(INK);
    v.panel_fill = PANEL;
    v.window_fill = PLATE;
    v.extreme_bg_color = GROOVE;
    v.window_stroke = egui::Stroke::new(1.0, LINE);
    v.selection.bg_fill = mix(GROOVE, TEAL, 0.75);
    v.selection.stroke = egui::Stroke::new(1.0, INK);
    for w in [&mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active, &mut v.widgets.open] {
        w.weak_bg_fill = PLATE_EDGE;
        w.bg_fill = PLATE_EDGE;
    }
    v.widgets.hovered.weak_bg_fill = mix(PLATE_EDGE, INK, 0.15);
    v
}

/// Shows a folder in the system's file manager.
fn open_folder(path: &Path) {
    let program = if cfg!(target_os = "macos") {
        "open"
    } else if cfg!(windows) {
        "explorer"
    } else {
        "xdg-open"
    };
    if let Ok(mut child) = std::process::Command::new(program).arg(path).spawn() {
        std::thread::spawn(move || child.wait());
    }
}
