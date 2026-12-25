//! The audio thread's side: applies changes, runs the engine and reports back.

use std::sync::{Arc, atomic::{AtomicU32, Ordering::*}};

use dexide_engine::{
    Cartridge, Engine, Event, arp::{Arp, Output}, chords::{self, Chords}, Host, MonoPriority, Program, Synth,
    program::{LoadResult, PROGRAM_SIZE, SYSEX_SIZE, max_value, offset},
};

use crate::{
    denormals::NoDenormals,
    mts::MtsClient,
    params::{Target, index, param_for_voice_byte, params},
    shared::{Command, HostEvent, Shared},
};

pub use dexide_engine::arp::Transport;

pub struct AudioCore {
    pub synth: Synth,
    arp: Arp,
    chords: Chords,
    /// The change of the song that `chords` has.
    song_count: u32,
    /// What the chords send on in one buffer.
    chord_plan: Box<[(usize, chords::Output); MAX_PLAN]>,
    /// What the arp sends to the synth in one buffer.
    plan: Box<[(usize, Output); MAX_PLAN]>,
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
const MAX_PLAN: usize = 1024;

impl AudioCore {
    pub fn new(shared: Arc<Shared>, sample_rate: f64) -> Self {
        Self::make(shared, sample_rate, false)
    }

    /// Takes the place of an earlier one, whose sound card went away. Keys that are down and a chord
    /// that was playing carry on.
    pub fn again(shared: Arc<Shared>, sample_rate: f64) -> Self {
        Self::make(shared, sample_rate, true)
    }

    fn make(shared: Arc<Shared>, sample_rate: f64, again: bool) -> Self {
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
            Self {
                synth,
                arp: Arp::new(sample_rate),
                chords: Chords::new(sample_rate),
                song_count: 0,
                chord_plan: Box::new([(0, chords::Output::Passed(0)); MAX_PLAN]),
                plan: Box::new([(0, Output::Passed(0)); MAX_PLAN]),
                link: Link { shared, publish_bank: false, midi_out: Vec::with_capacity(MIDI_OUT_ROOM) },
            };
        let bits = |parts: &[AtomicU32; 4]| parts.iter().enumerate().fold(0, |all, (i, p)| all | (p.load(Relaxed) as u128) << (32 * i));
        let meters = &core.link.shared.meters;
        let (down, held) = if again { (bits(&meters.keys), bits(&meters.arp_notes)) } else { (0, 0) };
        if down != 0 {
            // Before the messages that wait, as some of these keys may be let go in them.
            core.synth.load_program(&core.link.shared.program());
            for n in (0..128u8).filter(|n| down >> n & 1 != 0) {
                core.arp.midi(&[0x90, n, 100], 0);
                core.synth.midi(&[0x90, n, 100], &mut core.link);
            }
        }
        if again {
            core.chords.go_to(f64::from_bits(core.link.shared.meters.chord_beat.load(Relaxed)));
        }
        core.sync();
        core.arp.carry_on(held);
        core
    }

    /// Takes in what changed since the last buffer.
    fn sync(&mut self) {
        let Self { synth, link, arp, chords, song_count, .. } = self;
        let shared = link.shared.clone();
        while let Some(c) = shared.commands.pop() {
            let used = match c {
                Command::Midi(m) => {
                    if !arp.midi(&m, 0) {
                        synth.midi(&m, link);
                    }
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
                    arp.reset();
                    chords.reset();
                    shared.playing.store(false, Relaxed);
                    None
                }
                Command::LetGo => {
                    arp.let_go();
                    None
                }
                Command::Pad(pad, down) => {
                    chords.press(pad, down);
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
        let (settings, timing) = crate::arp::settings(&shared);
        arp.set(settings, timing);
        chords.set(crate::chords::settings(&shared));
        let count = shared.song_count.load(Acquire);
        if count != *song_count && let Some(song) = shared.try_song() {
            chords.set_song(&song);
            *song_count = count;
        }
        arp.switch(shared.is_on(index::ARP + index::arp::ON), |m| synth.midi(&m, link));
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
        self.process_in_song(out, events, &Transport::default());
    }

    /// The same, with the music program's tempo and position for the arp.
    pub fn process_in_song(&mut self, out: &mut [f32], events: &[Event], transport: &Transport) {
        let _guard = NoDenormals::new();
        self.sync();
        let Self { synth, link, arp, plan, chords, chord_plan, .. } = self;
        if chords.is_idle() {
            arp.drive(false, false, 0);
            play(synth, link, arp, plan, out, events, transport);
        } else {
            let playing = link.shared.playing.load(Relaxed);
            let song = chords.transport(transport, playing);
            let mut driven = chords.is_sounding();
            let mut n = 0;
            chords.process(out.len(), events, transport, playing, arp.is_on(), |at, what| {
                if n < MAX_PLAN {
                    chord_plan[n] = (at, what);
                    n += 1;
                }
            });
            driven |= chords.is_sounding() || chords.is_running();
            // While the line plays, the keys are free for a tune on top.
            arp.drive(driven, chords.is_running(), chords.major_key());
            // Only the arp has to know which notes are chords.
            let size = if arp.is_on() { 4 } else { 3 };
            let mut list = [Event { at: 0, data: &[] }; MAX_PLAN];
            for (event, (at, what)) in list.iter_mut().zip(&chord_plan[..n]) {
                let data = match what {
                    chords::Output::Passed(i) => events[*i].data,
                    chords::Output::Note(m) => &m[..size],
                };
                *event = Event { at: *at, data };
            }
            play(synth, link, arp, plan, out, &list[..n], &song);
        }
        let m = &link.shared.meters;
        for (i, part) in m.arp_notes.iter().enumerate() {
            part.store((arp.held() >> (32 * i)) as u32, Relaxed);
        }
        for (i, part) in m.keys.iter().enumerate() {
            part.store(((arp.down() & !chords.sounding()) >> (32 * i)) as u32, Relaxed);
        }
        m.chord_place.store(chords.place().map_or(usize::MAX, |p| (p * 256.0) as usize), Relaxed);
        m.chord_pad.store(chords.pad().unwrap_or(u8::MAX), Relaxed);
        m.chord_beat.store(chords.beat().to_bits(), Relaxed);
        m.arp_key.store(arp.key(), Relaxed);
        m.arp_step.store(arp.step().unwrap_or(usize::MAX), Relaxed);
        m.tempo.store(transport.tempo.map_or(0, |t| (t * 100.0).round() as u32), Relaxed);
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

    /// Stops everything, as when the music program goes back to the start.
    pub fn reset(&mut self) {
        self.synth.panic();
        self.arp.reset();
        self.chords.reset();
    }

    /// True while there may be notes to come, even if nothing sounds right now.
    pub fn is_awake(&self) -> bool {
        self.arp_is_playing() || !self.chords.is_idle()
    }

    /// True while the arp has a chord to play.
    pub fn arp_is_playing(&self) -> bool {
        self.arp.is_on() && self.arp.held() != 0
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

/// The events go through the arp, if it is on, and into the synth.
fn play(
    synth: &mut Synth,
    link: &mut Link,
    arp: &mut Arp,
    plan: &mut [(usize, Output); MAX_PLAN],
    out: &mut [f32],
    events: &[Event],
    transport: &Transport,
) {
    if !arp.is_on() {
        for e in events {
            arp.midi(e.data, e.at);
        }
        return synth.process(out, events, link);
    }
    let mut n = 0;
    arp.process(out.len(), events, transport, |at, what| {
        let room = n < MAX_PLAN;
        if room {
            plan[n] = (at, what);
            n += 1;
        }
        room
    });
    let mut list = [Event { at: 0, data: &[] }; MAX_PLAN];
    for (event, (at, what)) in list.iter_mut().zip(&plan[..n]) {
        let data = match what {
            Output::Passed(i) => events[*i].data,
            Output::Midi(m) => &m[..],
        };
        *event = Event { at: *at, data };
    }
    synth.process(out, &list[..n], link);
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
            // Read all together in `sync`.
            Target::Arp => {}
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
