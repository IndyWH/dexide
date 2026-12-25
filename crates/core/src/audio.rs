//! The audio thread's side: applies changes, runs the engine and reports back.

use std::sync::{Arc, atomic::Ordering::*};

use dexide_engine::{
    Cartridge, Engine, Event, Host, MonoPriority, Program, Synth,
    program::{LoadResult, PROGRAM_SIZE, SYSEX_SIZE, max_value, offset},
};

use crate::{
    denormals::NoDenormals,
    mts::MtsClient,
    params::{Target, index, param_for_voice_byte, params},
    shared::{Command, HostEvent, Shared},
};

pub struct AudioCore {
    pub synth: Synth,
    link: Link,
}

/// Everything beside the synth, so that the two can be borrowed apart.
struct Link {
    shared: Arc<Shared>,
    /// A bank arrived by MIDI and the window has not been told yet.
    publish_bank: bool,
    midi_out: Vec<u8>,
}

/// Room for a few bank dumps between two reads.
const MIDI_OUT_ROOM: usize = 32 * 1024;

impl AudioCore {
    pub fn new(shared: Arc<Shared>, sample_rate: f64) -> Self {
        let mut synth = Synth::new(sample_rate);
        synth.live_tuning = MtsClient::new().map(|m| Box::new(m) as _);
        synth.cartridge = shared.bank().cartridge.clone();
        let files = shared.tuning();
        if let Ok(t) = dexide_engine::Tuning::from_scala(files.scl.as_deref(), files.kbm.as_deref()) {
            synth.set_tuning(Arc::new(t));
        }
        shared.refresh_audio();
        shared.program_loaded.store(true, Release);
        let mut core =
            Self { synth, link: Link { shared, publish_bank: false, midi_out: Vec::with_capacity(MIDI_OUT_ROOM) } };
        core.sync();
        core
    }

    /// Takes in what changed since the last buffer.
    fn sync(&mut self) {
        let Self { synth, link } = self;
        let shared = link.shared.clone();
        while let Some(c) = shared.commands.pop() {
            let used = match c {
                Command::Midi(m) => {
                    synth.midi(&m, link);
                    None
                }
                Command::Sysex(data) => {
                    synth.midi(&data, link);
                    Some(Command::Sysex(data))
                }
                Command::Cartridge(mut c) => {
                    std::mem::swap(&mut synth.cartridge, &mut *c);
                    Some(Command::Cartridge(c))
                }
                Command::Tuning(t) => Some(Command::Tuning(synth.set_tuning(t))),
                Command::Panic => {
                    synth.panic();
                    None
                }
                Command::SendVoice => {
                    let channel = shared.sysex_channel.load(Relaxed);
                    link.send(&synth.program().to_sysex(channel));
                    None
                }
                Command::SendBank => {
                    link.send_bank(synth);
                    None
                }
            };
            if let Some(used) = used {
                // The queue is as long as `commands`, so this cannot fail while someone empties it.
                let _ = shared.trash.push(used);
            }
        }
        if shared.program_loaded.swap(false, Acquire) {
            synth.load_program(&shared.program());
        }
        synth.normalize_velocity = shared.normalize_velocity.load(Relaxed);
        shared.drain_for_audio(|i| link.apply(synth, i, shared.value(i)));
        if link.publish_bank {
            if let Some(mut bank) = shared.try_bank() {
                bank.cartridge.clone_from(&synth.cartridge);
                bank.path = None;
                link.publish_bank = false;
            }
        }
    }

    /// Fills `out` with mono sound.
    pub fn process(&mut self, out: &mut [f32], events: &[Event]) {
        let _guard = NoDenormals::new();
        self.sync();
        let Self { synth, link } = self;
        synth.process(out, events, link);
        let m = &link.shared.meters;
        if !events.is_empty() {
            m.midi.fetch_add(1, Relaxed);
        }
        m.vu.store(synth.vu.to_bits(), Relaxed);
        m.voices.store(synth.active_voices(), Relaxed);
        match synth.status() {
            Some(s) => {
                for i in 0..6 {
                    m.op[i].store(s.amp[i] as u32, Relaxed);
                    m.stage[i].store(s.env_stage[i], Relaxed);
                }
                m.pitch_stage.store(s.pitch_stage, Relaxed);
            }
            None => {
                m.op.iter().for_each(|a| a.store(0, Relaxed));
                m.stage.iter().for_each(|a| a.store(u8::MAX, Relaxed));
                m.pitch_stage.store(u8::MAX, Relaxed);
            }
        }
    }

    /// Hands over the MIDI to send out, one message at a time.
    pub fn take_midi_out(&mut self, mut f: impl FnMut(&[u8])) {
        let mut rest = &self.link.midi_out[..];
        while let Some(end) = rest.iter().position(|b| *b == 0xf7) {
            f(&rest[..=end]);
            rest = &rest[end + 1..];
        }
        self.link.midi_out.clear();
    }
}

impl Link {
    fn send(&mut self, data: &[u8]) {
        if self.midi_out.len() + data.len() <= self.midi_out.capacity() {
            self.midi_out.extend_from_slice(data);
        }
    }

    fn send_bank(&mut self, synth: &Synth) {
        let mut bank = synth.cartridge.to_sysex();
        bank[2] |= self.shared.sysex_channel.load(Relaxed) & 15;
        self.send(&bank);
    }

    fn apply(&mut self, synth: &mut Synth, i: usize, v: f32) {
        let s = &self.shared;
        let on = v > 0.5;
        let c = &mut synth.controllers;
        match params()[i].target {
            Target::Voice(o, _) => {
                let byte = s.voice_byte(o);
                if synth.program().0[o] != byte {
                    synth.set_voice_byte(o, byte);
                    if s.send_edits.load(Relaxed) {
                        let ch = s.sysex_channel.load(Relaxed) & 15;
                        self.send(&[0xf0, 0x43, 0x10 | ch, (o > 127) as u8, o as u8 & 0x7f, byte, 0xf7]);
                    }
                }
            }
            Target::OpSwitch(bit) => {
                let old = synth.program().0[offset::OP_SWITCH];
                synth.set_voice_byte(offset::OP_SWITCH, old & !(1 << bit) | (on as u8) << bit);
            }
            Target::Cutoff => synth.fx.cutoff = v,
            Target::Resonance => synth.fx.resonance = v,
            Target::Volume => synth.fx.gain = v,
            Target::Tune => {
                let tune = ((v / 2.0) as f64 + 0.5) * 0x4000 as f64 - 0x2000 as f64;
                c.master_tune = ((((tune as i32) << 11) as f32) as f64 * (1.0 / 12.0)) as i32;
            }
            Target::Mono | Target::MonoPriority => {
                let priority = match s.value(index::MONO_PRIORITY) as i32 {
                    0 => MonoPriority::Low,
                    1 => MonoPriority::High,
                    _ => MonoPriority::Last,
                };
                synth.set_mono(s.is_on(index::MONO), priority);
            }
            Target::Engine => synth.engine = Engine::from_index(v as i32),
            Target::BendUp => c.bend_up = v as i32,
            Target::BendDown => c.bend_down = v as i32,
            Target::BendStep => c.bend_step = v as i32,
            Target::Mod(source, what) => {
                let r = match source {
                    0 => &mut c.wheel_route,
                    1 => &mut c.foot_route,
                    2 => &mut c.breath_route,
                    _ => &mut c.aftertouch_route,
                };
                match what {
                    0 => r.range = v as i32,
                    1 => r.pitch = on,
                    2 => r.amp = on,
                    _ => r.eg = on,
                }
                c.refresh();
            }
            Target::TransposeByScale => c.transpose_by_scale = on,
            Target::Glissando => c.porta_gliss = on,
            Target::Portamento => {
                c.porta_time = (v * 127.0 / 99.0) as i32;
                c.porta_on = c.porta_time > 0;
            }
            Target::Mpe | Target::MpeBend => {
                synth.set_mpe(s.is_on(index::MPE), s.value(index::MPE_BEND) as i32);
            }
        }
    }

    /// A value changed by MIDI: it goes to the engine, the window and the host at once.
    fn set(&mut self, synth: &mut Synth, i: usize, v: f32) {
        self.shared.store(i, v);
        self.apply(synth, i, v);
        for e in [HostEvent::Begin(i), HostEvent::Value(i, v), HostEvent::End(i)] {
            let _ = self.shared.host_events.push(e);
        }
    }

    fn load(&mut self, synth: &mut Synth, program: &Program) {
        synth.load_program(program);
        self.shared.store_program(program);
    }
}

impl Host for Link {
    fn controller(&mut self, synth: &mut Synth, cc: u8, value: u8) {
        if let Some(p) = self.shared.learning() {
            self.shared.map_cc(cc, Some(p));
            self.shared.learn(None);
        } else if let Some(i) = self.shared.mapped_param(cc) {
            self.set(synth, i, params()[i].denormalize(value as f32 / 127.0));
        }
    }

    fn program_changed(&mut self, synth: &mut Synth, slot: usize) {
        self.shared.store_program(synth.program());
        self.shared.set_slot(slot);
    }

    /// DX7 messages: a voice, a bank, one parameter, or a request for either dump.
    fn sysex(&mut self, synth: &mut Synth, d: &[u8]) {
        if d.len() < 5 || d[1] != 0x43 {
            return;
        }
        match (d[2] >> 4, d[3]) {
            (0, 0) if d.len() >= 6 + PROGRAM_SIZE => {
                self.load(synth, &Program::from_bytes(&d[6..6 + PROGRAM_SIZE]));
            }
            (0, 9) if d.len() >= SYSEX_SIZE => {
                let (cart, result) = Cartridge::parse(d);
                if result == LoadResult::Ok {
                    let first = cart.unpack(0);
                    synth.cartridge = cart;
                    self.publish_bank = true;
                    self.shared.set_slot(0);
                    self.load(synth, &first);
                }
            }
            (1, group) if d.len() >= 7 && group < 2 => {
                let o = ((group as usize) << 7) + d[4] as usize;
                let v = d[5].min(max_value(o));
                if let Some(i) = param_for_voice_byte(o) {
                    let Target::Voice(_, shift) = params()[i].target else { return };
                    self.set(synth, i, (v as i32 - shift) as f32);
                } else if o == offset::OP_SWITCH {
                    // Bit 5 is operator 1 on the DX7 and bit 5 is the block of operator 1 here.
                    for op in 1..=6 {
                        let on = v >> (6 - op) & 1;
                        self.set(synth, index::operator(op, index::op::SWITCH), on as f32);
                    }
                }
            }
            (2, 0) => {
                let channel = self.shared.sysex_channel.load(Relaxed);
                self.send(&synth.program().to_sysex(channel));
            }
            (2, 9) => self.send_bank(synth),
            _ => {}
        }
    }
}
