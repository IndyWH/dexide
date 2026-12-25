//! The whole instrument: sixteen voices, MIDI, mono mode, MPE and the output stage.
//!
//! Ported from Dexed's `PluginProcessor.cpp` and `PluginMidi.cpp` (GPL v3, Pascal Gauthier).

use std::sync::Arc;

use crate::{
    MAX_VOICES, N,
    control::Controllers,
    fm::{Engine, FmCore},
    fx::Fx,
    lfo::Lfo,
    mpe::{LayoutChange, Mpe},
    note::{Note, NoteContext, NoteStatus},
    program::{Cartridge, Program, offset},
    rate::RateTables,
    tuning::{LiveTuning, Tuning},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum MonoPriority {
    Low,
    High,
    #[default]
    Last,
}

/// A MIDI message at a sample position in the buffer.
#[derive(Clone, Copy, Debug)]
pub struct Event<'a> {
    pub at: usize,
    pub data: &'a [u8],
}

/// What the synth passes on instead of handling itself.
pub trait Host {
    /// A controller the synth has no use for. It may be mapped to a parameter.
    fn controller(&mut self, _synth: &mut Synth, _cc: u8, _value: u8) {}
    fn sysex(&mut self, _synth: &mut Synth, _data: &[u8]) {}
    /// A MIDI program change has loaded this slot of the cartridge.
    fn program_changed(&mut self, _synth: &mut Synth, _slot: usize) {}
}

/// For when nothing needs passing on.
pub struct NoHost;
impl Host for NoHost {}

#[derive(Default)]
struct Voice {
    note: Note,
    channel: u8,
    key: i32,
    velocity: i32,
    down: bool,
    sustained: bool,
    live: bool,
    seq: i32,
}

pub struct Synth {
    rt: RateTables,
    pub tuning: Arc<Tuning>,
    pub live_tuning: Option<Box<dyn LiveTuning>>,
    voices: [Voice; MAX_VOICES],
    current: usize,
    last_active: usize,
    next_seq: i32,
    lfo: Lfo,
    core: FmCore,
    pub fx: Fx,
    pub controllers: Controllers,
    pub engine: Engine,
    mpe: Mpe,
    sustain: bool,
    mono: bool,
    priority: MonoPriority,
    program: Program,
    pub cartridge: Cartridge,
    refresh: bool,
    pub normalize_velocity: bool,
    /// Samples of the last block that did not fit in the previous buffer.
    extra: [f32; N],
    extra_len: usize,
    pub vu: f32,
    vu_decay: f32,
    /// Copies Dexed's clipping fault, so that tests can compare the two sample by sample.
    #[doc(hidden)]
    pub dexed_clipping: bool,
}

impl Synth {
    pub fn new(sample_rate: f64) -> Self {
        let mut s = Self {
            rt: RateTables::new(sample_rate),
            tuning: Arc::new(Tuning::default()),
            live_tuning: None,
            voices: std::array::from_fn(|_| Voice { key: -1, seq: -1, ..Voice::default() }),
            current: 0,
            last_active: 0,
            next_seq: 0,
            lfo: Lfo::default(),
            core: FmCore::default(),
            fx: Fx::new(sample_rate),
            controllers: Controllers::default(),
            engine: Engine::default(),
            mpe: Mpe::default(),
            sustain: false,
            mono: false,
            priority: MonoPriority::default(),
            program: Program::default(),
            cartridge: Cartridge::default(),
            refresh: false,
            normalize_velocity: false,
            extra: [0.0; N],
            extra_len: 0,
            vu: 0.0,
            vu_decay: 0.999361f64.powf(48000.0 / sample_rate) as f32,
            dexed_clipping: false,
        };
        s.lfo.reset(&s.rt, &s.program.0[offset::LFO..]);
        s
    }

    pub fn sample_rate(&self) -> f64 {
        self.rt.sample_rate
    }

    pub fn program(&self) -> &Program {
        &self.program
    }

    /// Changes one byte of the sounding voice.
    pub fn set_voice_byte(&mut self, offset: usize, value: u8) {
        if self.program.0[offset] == value {
            return;
        }
        self.program.0[offset] = value;
        self.refresh = true;
        if offset == self::offset::TRANSPOSE {
            self.panic();
        }
    }

    pub fn load_program(&mut self, program: &Program) {
        self.panic();
        self.program.0 = program.0;
        self.lfo.reset(&self.rt, &self.program.0[offset::LFO..]);
        self.refresh = true;
    }

    pub fn set_mono(&mut self, mono: bool, priority: MonoPriority) {
        if (mono, priority) != (self.mono, self.priority) {
            self.panic();
            self.mono = mono;
            self.priority = priority;
        }
    }

    pub fn set_mpe(&mut self, enabled: bool, bend_range: i32) {
        let change = self.mpe.configure(enabled, bend_range);
        self.apply_layout(change);
    }

    /// Puts a new tuning in place and gives back the old one, so that it can be freed elsewhere.
    pub fn set_tuning(&mut self, tuning: Arc<Tuning>) -> Arc<Tuning> {
        std::mem::replace(&mut self.tuning, tuning)
    }

    /// Stops everything at once.
    pub fn panic(&mut self) {
        for v in &mut self.voices {
            v.key = -1;
            v.down = false;
            v.live = false;
            v.note.reset_phase();
        }
    }

    fn apply_layout(&mut self, change: LayoutChange) {
        match change {
            LayoutChange::Channels => self.panic(),
            LayoutChange::BendRange => (1..=16).for_each(|c| self.update_expression(c)),
            LayoutChange::None => {}
        }
    }

    fn update_expression(&mut self, channel: u8) {
        if !self.mpe.is_member(channel) {
            return;
        }
        let e = self.mpe.expression(channel);
        let bend = self.mpe.log_bend(channel);
        // A released voice keeps its last values, as the channel may already serve another note.
        for v in self.voices.iter_mut().filter(|v| v.channel == channel && (v.down || v.sustained)) {
            v.note.bend = bend;
            v.note.pressure = e.pressure;
            v.note.timbre = e.timbre;
        }
    }

    /// The channel only matters to tuning when it is not used to keep notes apart.
    fn tuning_channel(&self, channel: u8) -> u8 {
        if self.mpe.is_active() { 0 } else { channel }
    }

    fn transpose_shift(&self) -> i32 {
        let semis = self.program.0[offset::TRANSPOSE] as i32 - 24;
        if !self.tuning.is_standard() && self.controllers.transpose_by_scale && semis % 12 == 0 {
            semis / 12 * self.tuning.scale_length()
        } else {
            semis
        }
    }

    pub fn note_on(&mut self, channel: u8, key: u8, velocity: u8) {
        if velocity == 0 {
            return self.note_off(channel, key);
        }
        let key = key as i32 + self.transpose_shift();
        let velocity = if self.normalize_velocity { (velocity as f32 * 0.7874015) as i32 } else { velocity as i32 };

        // Pick a voice: silent first, then released, then the same key; the oldest wins a tie.
        let mut any_down = false;
        let mut best = self.current;
        let mut best_score = -1;
        for n in 0..MAX_VOICES {
            let i = (self.current + n) % MAX_VOICES;
            let v = &self.voices[i];
            any_down |= v.down;
            let score = 4 * !v.note.is_playing() as i32 + 2 * !v.down as i32 + (v.key == key) as i32;
            if score > best_score || (score == best_score && v.seq < self.voices[best].seq) {
                best = i;
                best_score = score;
            }
        }
        if !any_down {
            self.lfo.key_down();
        }

        self.current = (best + 1) % MAX_VOICES;
        let tuning_channel = self.tuning_channel(channel);
        let stolen = self.voices[best].note.is_playing();
        {
            let mut cx = NoteContext { rt: &self.rt, tuning: &self.tuning, live: self.live_tuning.as_deref_mut() };
            let v = &mut self.voices[best];
            v.channel = channel;
            v.key = key;
            v.velocity = velocity;
            v.sustained = self.sustain;
            v.down = true;
            v.seq = self.next_seq;
            v.note.init(&mut cx, &self.program, key, velocity, tuning_channel);
        }
        self.next_seq += 1;
        self.update_expression(channel);

        let sync = self.program.0[offset::OSC_SYNC] != 0;
        if sync && !stolen {
            self.voices[best].note.reset_phase();
        }
        let last = self.last_active;
        if self.voices[last].key != -1 && self.controllers.porta_on && self.controllers.porta_time > 0 && last != best {
            let (v, from) = pair(&mut self.voices, best, last);
            v.note.start_portamento(&from.note);
        }

        if self.mono {
            // The new note stays silent if a held note has priority over it.
            if self.priority_voice() != Some(best) {
                return;
            }
            if let Some(i) = (0..MAX_VOICES).find(|i| *i != best && self.voices[*i].live) {
                let (v, old) = pair(&mut self.voices, best, i);
                old.live = false;
                if old.down {
                    v.note.transfer_state(&old.note);
                } else {
                    v.note.transfer_signal(&old.note);
                }
            }
        } else if !sync {
            // Two notes at the same pitch in random phase could cancel each other out.
            if let Some(i) =
                (0..MAX_VOICES).find(|i| *i != best && self.voices[*i].note.is_playing() && self.voices[*i].key == key)
            {
                let (v, old) = pair(&mut self.voices, best, i);
                v.note.transfer_phase(&old.note);
            }
        }
        self.voices[best].live = true;
        self.last_active = best;
    }

    pub fn note_off(&mut self, channel: u8, key: u8) {
        let key = key as i32 + self.transpose_shift();
        let mpe = self.mpe.is_active();
        // With MPE the same key can be held on several channels.
        if let Some(i) =
            self.voices.iter().position(|v| v.key == key && (!mpe || v.channel == channel) && v.down)
        {
            self.release(i);
        }
    }

    fn release(&mut self, i: usize) {
        self.voices[i].down = false;
        self.voices[i].sustained = self.sustain;
        if self.mono && self.voices[i].live {
            if let Some(target) = self.priority_voice() {
                let (v, old) = pair(&mut self.voices, target, i);
                old.live = false;
                v.live = true;
                v.note.transfer_state(&old.note);
            }
        }
        if !self.sustain {
            self.voices[i].note.key_up(&self.rt);
        }
    }

    /// The held key that should sound in mono mode.
    fn priority_voice(&self) -> Option<usize> {
        let held = self.voices.iter().enumerate().filter(|(_, v)| v.down);
        match self.priority {
            MonoPriority::Low => held.min_by_key(|(_, v)| (v.key, -v.seq)),
            MonoPriority::High => held.max_by_key(|(_, v)| (v.key, v.seq)),
            MonoPriority::Last => held.max_by_key(|(_, v)| v.seq),
        }
        .map(|(i, _)| i)
    }

    /// Handles one MIDI message.
    pub fn midi(&mut self, data: &[u8], host: &mut dyn Host) {
        let Some(&first) = data.first() else { return };
        if first == 0xf0 {
            return host.sysex(self, data);
        }
        if !(0x80..0xf0).contains(&first) {
            return;
        }
        let status = first & 0xf0;
        let channel = (first & 15) + 1;
        let d1 = data.get(1).copied().unwrap_or(0) & 0x7f;
        let d2 = data.get(2).copied().unwrap_or(0) & 0x7f;

        if status == 0xb0 {
            let change = self.mpe.controller(channel, d1, d2);
            self.apply_layout(change);
        }
        if self.mpe.expression_message(status, channel, d1, d2) {
            return self.update_expression(channel);
        }
        match status {
            0x80 => self.note_off(channel, d1),
            0x90 => {
                let tuning_channel = self.tuning_channel(channel) as i8 - 1;
                let filtered = d2 != 0
                    && self.tuning.is_standard()
                    && self.live_tuning.as_mut().is_some_and(|l| l.online() && l.is_filtered(d1, tuning_channel));
                if !filtered {
                    self.note_on(channel, d1, d2);
                }
            }
            0xb0 => self.controller(d1, d2, host),
            0xc0 => {
                let slot = d1.min(31) as usize;
                let program = self.cartridge.unpack(slot);
                self.load_program(&program);
                host.program_changed(self, slot);
            }
            0xd0 => {
                self.controllers.aftertouch = d1 as i32;
                self.controllers.refresh();
            }
            0xe0 => self.controllers.pitch_bend = d1 as i32 | ((d2 as i32) << 7),
            _ => {}
        }
    }

    fn controller(&mut self, cc: u8, value: u8, host: &mut dyn Host) {
        let v = value as i32;
        match cc {
            1 => self.controllers.wheel = v,
            2 => self.controllers.breath = v,
            4 => self.controllers.foot = v,
            5 => self.controllers.porta_time = v,
            65 => self.controllers.porta_on = v >= 64,
            64 => {
                self.sustain = v > 63;
                if !self.sustain {
                    for voice in self.voices.iter_mut().filter(|v| v.sustained && !v.down) {
                        voice.note.key_up(&self.rt);
                        voice.sustained = false;
                    }
                }
            }
            120 => self.panic(),
            123 => {
                for i in 0..MAX_VOICES {
                    if self.voices[i].down {
                        self.release(i);
                    }
                }
            }
            _ => return host.controller(self, cc, value),
        }
        self.controllers.refresh();
    }

    /// Fills `out` with mono sound. Events must be in time order. As in Dexed, an event takes
    /// effect at the next 64-sample block.
    pub fn process(&mut self, out: &mut [f32], events: &[Event], host: &mut dyn Host) {
        if self.refresh {
            self.refresh = false;
            for i in 0..MAX_VOICES {
                if self.voices[i].live {
                    let channel = self.tuning_channel(self.voices[i].channel);
                    let mut cx =
                        NoteContext { rt: &self.rt, tuning: &self.tuning, live: self.live_tuning.as_deref_mut() };
                    let v = &mut self.voices[i];
                    v.note.update(&mut cx, &self.program, v.key, v.velocity, channel);
                }
            }
            self.lfo.reset(&self.rt, &self.program.0[offset::LFO..]);
        }

        let mut events = events.iter().peekable();
        let len = out.len();
        let carried = self.extra_len.min(len);
        out[..carried].copy_from_slice(&self.extra[..carried]);
        self.extra.copy_within(carried..self.extra_len, 0);
        self.extra_len -= carried;

        let mut at = carried;
        while at < len {
            while let Some(e) = events.next_if(|e| e.at <= at) {
                self.midi(e.data, host);
            }
            let block = self.block();
            let n = (len - at).min(N);
            out[at..at + n].copy_from_slice(&block[..n]);
            if n < N {
                self.extra_len = N - n;
                self.extra[..N - n].copy_from_slice(&block[n..]);
            }
            at += n;
        }
        for e in events {
            self.midi(e.data, host);
        }

        self.fx.process(out);
        for s in out.iter() {
            let s = s.abs();
            if s > self.vu {
                self.vu = s;
            } else if self.vu > 1.26e-4 {
                self.vu *= self.vu_decay;
            } else {
                self.vu = 0.0;
            }
        }
    }

    fn block(&mut self) -> [f32; N] {
        let mut sum = [0f32; N];
        // Dexed limits the lower side to +32768, which flips the wave at its loudest peaks.
        let lower_limit = if self.dexed_clipping { 0x8000 } else { -0x8000 };
        let lfo = self.lfo.next();
        let delay = self.lfo.next_delay();
        let follow = self.tuning.is_standard() && self.live_tuning.as_ref().is_some_and(|l| l.online());
        for v in self.voices.iter_mut().filter(|v| v.live) {
            if follow {
                let mut cx =
                    NoteContext { rt: &self.rt, tuning: &self.tuning, live: self.live_tuning.as_deref_mut() };
                v.note.follow_live_tuning(&mut cx, &self.program);
            }
            let buf =
                v.note.compute(&self.rt, &self.tuning, &mut self.core, self.engine, lfo, delay, &self.controllers);
            for (s, x) in sum.iter_mut().zip(buf) {
                let x = x >> 4;
                // The DX7's converter: 16 bits, hard limited.
                let y = if x < -(1 << 24) {
                    lower_limit
                } else if x >= 1 << 24 {
                    0x7fff
                } else {
                    x >> 9
                };
                *s += (y as f32 / 32768.0).clamp(-1.0, 1.0);
            }
        }
        sum
    }

    /// The state of the last key pressed, for the display.
    pub fn status(&self) -> Option<NoteStatus> {
        let back = |want: fn(&Voice) -> bool| {
            (0..MAX_VOICES)
                .map(|n| &self.voices[(self.current + MAX_VOICES - n) % MAX_VOICES])
                .find(|v| want(v))
        };
        back(|v| v.down).or_else(|| back(|v| v.live && v.note.is_playing())).map(|v| v.note.status())
    }

    /// How many voices are sounding.
    pub fn active_voices(&self) -> usize {
        self.voices.iter().filter(|v| v.live && v.note.is_playing()).count()
    }
}

fn pair(voices: &mut [Voice; MAX_VOICES], a: usize, b: usize) -> (&mut Voice, &mut Voice) {
    let [x, y] = voices.get_disjoint_mut([a, b]).expect("two different voices");
    (x, y)
}
