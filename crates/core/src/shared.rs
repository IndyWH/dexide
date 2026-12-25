//! The state shared by the audio thread, the window and the host.
//!
//! Parameter values are atomics and messages go through fixed-size lock-free queues, so the audio
//! thread never waits for the window.

use std::{
    path::PathBuf,
    sync::{
        Arc, Mutex, MutexGuard,
        atomic::{AtomicBool, AtomicU8, AtomicU16, AtomicU32, AtomicU64, AtomicUsize, Ordering::*},
    },
};

use crossbeam_queue::ArrayQueue;
use dexide_engine::{Cartridge, Program, Tuning, chords::Song, program::{PROGRAM_SIZE, offset}};

use crate::params::{Target, index, params};

/// Something for the audio thread to do.
pub enum Command {
    Midi([u8; 3]),
    Sysex(Box<[u8]>),
    Cartridge(Box<Cartridge>),
    Tuning(Arc<Tuning>),
    Panic,
    /// The arp forgets its chord.
    LetGo,
    /// A chord pad is pressed or let go.
    Pad(u8, bool),
    /// Send the voice, or the whole bank, to a DX7.
    SendVoice,
    SendBank,
}

/// Something the host should hear about.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum HostEvent {
    Begin(usize),
    Value(usize, f32),
    End(usize),
}

#[derive(Default)]
struct Flags([AtomicU64; 4]);

impl Flags {
    fn set(&self, i: usize) {
        self.0[i / 64].fetch_or(1 << (i % 64), Release);
    }
    fn set_all(&self) {
        self.0.iter().for_each(|w| w.store(u64::MAX, Release));
    }
    fn drain(&self, mut f: impl FnMut(usize)) {
        for (w, word) in self.0.iter().enumerate() {
            let mut bits = word.swap(0, Acquire);
            while bits != 0 {
                let i = w * 64 + bits.trailing_zeros() as usize;
                bits &= bits - 1;
                if i < index::COUNT {
                    f(i);
                }
            }
        }
    }
}

/// The bank in use and where it came from.
#[derive(Clone, Default)]
pub struct Bank {
    pub cartridge: Cartridge,
    pub name: String,
    pub path: Option<PathBuf>,
}

/// The tuning files in use, as text, so that a saved project does not depend on the files.
#[derive(Clone, Default, PartialEq)]
pub struct TuningFiles {
    pub scl: Option<String>,
    pub kbm: Option<String>,
    pub description: String,
}

/// What the audio thread reports for the display.
pub struct Meters {
    pub vu: AtomicU32,
    pub op: [AtomicU32; 6],
    pub stage: [AtomicU8; 6],
    pub pitch_stage: AtomicU8,
    pub voices: AtomicUsize,
    /// Counts notes played, so that the display can show that MIDI arrives.
    pub midi: AtomicU32,
    /// The arp's chord, one bit for each note.
    pub arp_notes: [AtomicU32; 4],
    /// Keys that are down, one bit each.
    pub keys: [AtomicU32; 4],
    /// The major key the chord belongs to, 0 for C.
    pub arp_key: AtomicU8,
    /// The step that plays, or `usize::MAX`.
    pub arp_step: AtomicUsize,
    /// The music program's tempo in hundredths, or 0 if it gives none.
    pub tempo: AtomicU32,
    /// Where the line of chords is, in sixteenths times 256, or `usize::MAX`.
    pub chord_place: AtomicUsize,
    /// The chord pad that sounds, or `u8::MAX`.
    pub chord_pad: AtomicU8,
    /// Where the song was, in quarter notes, for a sound card that comes back.
    pub(crate) chord_beat: AtomicU64,
}

impl Default for Meters {
    fn default() -> Self {
        Self {
            vu: AtomicU32::new(0),
            op: Default::default(),
            stage: std::array::from_fn(|_| AtomicU8::new(u8::MAX)),
            pitch_stage: AtomicU8::new(u8::MAX),
            voices: AtomicUsize::new(0),
            midi: AtomicU32::new(0),
            arp_notes: Default::default(),
            keys: Default::default(),
            arp_key: AtomicU8::new(0),
            arp_step: AtomicUsize::new(usize::MAX),
            tempo: AtomicU32::new(0),
            chord_place: AtomicUsize::new(usize::MAX),
            chord_pad: AtomicU8::new(u8::MAX),
            chord_beat: AtomicU64::new(0),
        }
    }
}

pub struct Shared {
    values: Box<[AtomicU32]>,
    /// The voice in the DX7's own bytes. Some old sounds hold bytes above the range a parameter
    /// can show; this keeps them as they are until that parameter is changed.
    voice: [AtomicU8; PROGRAM_SIZE + 1],
    slot: AtomicUsize,
    for_audio: Flags,
    pub(crate) program_loaded: AtomicBool,
    pub commands: ArrayQueue<Command>,
    /// Memory the audio thread is done with, to be freed elsewhere.
    pub(crate) trash: ArrayQueue<Command>,
    pub host_events: ArrayQueue<HostEvent>,
    /// The host should read all values again.
    pub rescan: AtomicBool,
    bank: Mutex<Bank>,
    tuning: Mutex<TuningFiles>,
    cc_map: [AtomicU16; 128],
    learning: AtomicUsize,
    pub meters: Meters,
    /// Beats of the arp's pulse that were added or taken away by hand, one bit for each of 16 steps.
    pub arp_flips: AtomicU16,
    pub(crate) song: Mutex<Song>,
    /// Goes up with every change of the song.
    pub(crate) song_count: AtomicU32,
    /// The Play button of the desktop app. In a music program the song says when to play.
    pub playing: AtomicBool,
    pub normalize_velocity: AtomicBool,
    /// Send every edit as a DX7 parameter change.
    pub send_edits: AtomicBool,
    pub sysex_channel: AtomicU8,
}

const NONE: u16 = u16::MAX;

impl Shared {
    /// Starts with the first built-in bank and its first sound.
    pub fn new() -> Arc<Self> {
        let s = Arc::new(Self {
            values: params().iter().map(|p| AtomicU32::new(p.default.to_bits())).collect(),
            voice: Program::init_voice().0.map(AtomicU8::new),
            slot: AtomicUsize::new(0),
            for_audio: Flags::default(),
            program_loaded: AtomicBool::new(false),
            commands: ArrayQueue::new(1024),
            trash: ArrayQueue::new(1024),
            host_events: ArrayQueue::new(4096),
            rescan: AtomicBool::new(false),
            bank: Mutex::default(),
            tuning: Mutex::default(),
            cc_map: std::array::from_fn(|_| AtomicU16::new(NONE)),
            learning: AtomicUsize::new(usize::MAX),
            meters: Meters::default(),
            arp_flips: AtomicU16::new(0),
            song: Mutex::default(),
            song_count: AtomicU32::new(1),
            playing: AtomicBool::new(false),
            normalize_velocity: AtomicBool::new(false),
            send_edits: AtomicBool::new(false),
            sysex_channel: AtomicU8::new(0),
        });
        let (name, data) = crate::banks::BUILT_IN[0];
        s.load_bank(Bank { cartridge: Cartridge::parse(data).0, name: name.into(), path: None });
        s.select(0);
        s
    }

    pub fn value(&self, i: usize) -> f32 {
        f32::from_bits(self.values[i].load(Relaxed))
    }

    /// The value to go back to: what the bank holds for the sound, or the default.
    pub fn saved_value(&self, i: usize) -> f32 {
        let p = &params()[i];
        match p.target {
            Target::Voice(o, shift) => {
                p.snap((self.bank().cartridge.unpack(self.slot()).0[o] as i32 - shift) as f32)
            }
            _ => p.default,
        }
    }

    pub fn is_on(&self, i: usize) -> bool {
        self.value(i) > 0.5
    }

    /// Stores a value without telling anyone.
    pub(crate) fn store(&self, i: usize, v: f32) {
        if self.values[i].swap(v.to_bits(), Relaxed) == v.to_bits() {
            return;
        }
        match params()[i].target {
            Target::Voice(o, shift) => self.voice[o].store((v as i32 + shift) as u8, Relaxed),
            Target::OpSwitch(bit) => {
                let switches = &self.voice[offset::OP_SWITCH];
                if v > 0.5 { switches.fetch_or(1 << bit, Relaxed) } else { switches.fetch_and(!(1 << bit), Relaxed) };
            }
            _ => {}
        }
    }

    pub(crate) fn voice_byte(&self, offset: usize) -> u8 {
        self.voice[offset].load(Relaxed)
    }

    /// A change that came from the host.
    pub fn set_from_host(&self, i: usize, v: f32) {
        if let Some(p) = params().get(i) {
            self.store(i, p.snap(v));
            self.for_audio.set(i);
        }
    }

    /// A change made in the window. Put it between `begin` and `end` when it is part of a drag.
    pub fn set(&self, i: usize, v: f32) {
        let v = params()[i].snap(v);
        if v != self.value(i) {
            self.store(i, v);
            self.for_audio.set(i);
            if i == index::ARP + index::arp::BEATS {
                // A new rhythm starts clean.
                self.arp_flips.store(0, Relaxed);
            }
            let _ = self.host_events.push(HostEvent::Value(i, v));
        }
    }

    pub fn begin(&self, i: usize) {
        let _ = self.host_events.push(HostEvent::Begin(i));
    }

    pub fn end(&self, i: usize) {
        let _ = self.host_events.push(HostEvent::End(i));
    }

    /// A single click: the whole gesture at once.
    pub fn set_once(&self, i: usize, v: f32) {
        self.begin(i);
        self.set(i, v);
        self.end(i);
    }

    /// Makes the audio thread read every value again.
    pub fn refresh_audio(&self) {
        self.for_audio.set_all();
    }

    pub(crate) fn drain_for_audio(&self, f: impl FnMut(usize)) {
        self.for_audio.drain(f);
    }

    /// The voice as it stands, edits included.
    pub fn program(&self) -> Program {
        Program(std::array::from_fn(|i| self.voice_byte(i)))
    }

    /// Writes a voice into the parameters. Safe on the audio thread.
    pub(crate) fn store_program(&self, p: &Program) {
        for (i, def) in params().iter().enumerate() {
            match def.target {
                Target::Voice(o, shift) => self.store(i, def.snap((p.0[o] as i32 - shift) as f32)),
                Target::OpSwitch(bit) => self.store(i, (p.0[offset::OP_SWITCH] >> bit & 1) as f32),
                _ => {}
            }
        }
        for (dst, src) in self.voice.iter().zip(&p.0) {
            dst.store(*src, Relaxed);
        }
        self.rescan.store(true, Release);
    }

    /// Loads a voice and plays it from now on.
    pub fn load_program(&self, p: &Program) {
        self.store_program(p);
        self.program_loaded.store(true, Release);
    }

    pub fn voice_name(&self) -> String {
        self.program().name()
    }

    pub fn set_voice_name(&self, name: &str) {
        let mut p = Program::init_voice();
        p.set_name(name);
        self.set_voice_name_of(&p);
    }

    /// Takes the name of another voice, byte for byte.
    pub fn set_voice_name_of(&self, p: &Program) {
        for (dst, src) in self.voice[offset::NAME..offset::OP_SWITCH].iter().zip(&p.0[offset::NAME..]) {
            dst.store(*src, Relaxed);
        }
    }

    pub fn slot(&self) -> usize {
        self.slot.load(Relaxed)
    }

    pub fn set_slot(&self, slot: usize) {
        self.slot.store(slot.min(31), Relaxed);
    }

    /// Loads one of the bank's 32 sounds.
    pub fn select(&self, slot: usize) {
        let p = self.bank().cartridge.unpack(slot);
        self.set_slot(slot);
        self.load_program(&p);
    }

    /// True if the voice is no longer what the bank holds.
    pub fn is_edited(&self) -> bool {
        self.bank().cartridge.unpack(self.slot()) != self.program()
    }

    pub fn bank(&self) -> MutexGuard<'_, Bank> {
        self.bank.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub(crate) fn try_bank(&self) -> Option<MutexGuard<'_, Bank>> {
        self.bank.try_lock().ok()
    }

    /// Puts a bank in the machine. The sound that plays stays as it is until one is selected.
    pub fn load_bank(&self, bank: Bank) {
        self.push(Command::Cartridge(Box::new(bank.cartridge.clone())));
        *self.bank() = bank;
    }

    /// Stores the current voice in a slot of the bank, under a name.
    pub fn store_voice(&self, slot: usize, name: &str) {
        self.set_voice_name(name);
        let program = self.program();
        let mut bank = self.bank();
        bank.cartridge.pack(&program, slot);
        let copy = Box::new(bank.cartridge.clone());
        drop(bank);
        self.push(Command::Cartridge(copy));
        self.set_slot(slot);
    }

    pub fn tuning(&self) -> TuningFiles {
        self.tuning.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// Uses these tuning files, or gives the reason why they cannot be used.
    pub fn set_tuning(&self, scl: Option<String>, kbm: Option<String>) -> Result<(), String> {
        let t = Tuning::from_scala(scl.as_deref(), kbm.as_deref())?;
        *self.tuning.lock().unwrap_or_else(|e| e.into_inner()) =
            TuningFiles { scl, kbm, description: t.description.clone() };
        self.push(Command::Tuning(Arc::new(t)));
        Ok(())
    }

    /// Queues a command. If the audio is not running the queue fills up; then the oldest goes.
    pub fn push(&self, c: Command) {
        self.commands.force_push(c);
        self.empty_trash();
    }

    /// A number that changes when anything the window shows has changed. Cheap enough to ask often.
    pub fn fingerprint(&self) -> u64 {
        let m = &self.meters;
        let mut hash = 0xcbf2_9ce4_8422_2325u64;
        let mut add = |v: u64| hash = (hash ^ v).wrapping_mul(0x100_0000_01b3).rotate_left(23);
        self.values.iter().chain(&m.op).chain(&m.arp_notes).chain([&m.vu, &m.midi, &m.tempo]).for_each(|v| add(v.load(Relaxed) as u64));
        self.voice.iter().chain(&m.stage).chain([&m.pitch_stage]).for_each(|v| add(v.load(Relaxed) as u64));
        self.cc_map.iter().for_each(|v| add(v.load(Relaxed) as u64));
        add(self.arp_flips.load(Relaxed) as u64);
        add((self.song_count.load(Relaxed) as u64) << 1 | self.playing.load(Relaxed) as u64);
        add((m.chord_place.load(Relaxed) as u64) << 8 | m.chord_pad.load(Relaxed) as u64);
        [&self.slot, &self.learning, &m.voices, &m.arp_step].into_iter().for_each(|v| add(v.load(Relaxed) as u64));
        hash
    }

    /// Frees what the audio thread has handed back. Call from any thread but that one.
    pub fn empty_trash(&self) {
        while self.trash.pop().is_some() {}
    }

    pub fn midi(&self, data: [u8; 3]) {
        self.push(Command::Midi(data));
    }

    // Controller mapping.

    /// The next controller that moves will be tied to this parameter.
    pub fn learn(&self, param: Option<usize>) {
        self.learning.store(param.unwrap_or(usize::MAX), Relaxed);
    }

    pub fn learning(&self) -> Option<usize> {
        Some(self.learning.load(Relaxed)).filter(|i| *i < index::COUNT)
    }

    pub fn mapped_param(&self, cc: u8) -> Option<usize> {
        Some(self.cc_map[cc as usize & 127].load(Relaxed)).filter(|i| *i != NONE).map(|i| i as usize)
    }

    pub fn mapped_cc(&self, param: usize) -> Option<u8> {
        (0..128u8).find(|cc| self.mapped_param(*cc) == Some(param))
    }

    pub fn map_cc(&self, cc: u8, param: Option<usize>) {
        self.cc_map[cc as usize & 127].store(param.map_or(NONE, |p| p as u16), Relaxed);
    }

    pub fn clear_cc_map(&self) {
        self.cc_map.iter().for_each(|c| c.store(NONE, Relaxed));
    }
}
