//! One sounding note: the voice data, the key and the controllers turned into six operators.
//!
//! Ported from msfa `dx7note.cc` (Apache 2.0, Google Inc. and Pascal Gauthier).

use crate::{
    N,
    control::Controllers,
    env::{Env, scale_out_level},
    fm::{Engine, FmCore, OpParams, is_carrier},
    pitchenv::PitchEnv,
    program::{Program, offset},
    rate::RateTables,
    tables::tables,
    tuning::{LiveTuning, Tuning},
};

const COARSE: [i32; 32] = [
    -16777216, 0, 16777216, 26591258, 33554432, 38955489, 43368474, 47099600, 50331648, 53182516,
    55732705, 58039632, 60145690, 62083076, 63876816, 65546747, 67108864, 68576247, 69959732,
    71268397, 72509921, 73690858, 74816848, 75892776, 76922906, 77910978, 78860292, 79773775,
    80654032, 81503396, 82323963, 83117622,
];

const VELOCITY: [u8; 64] = [
    0, 70, 86, 97, 106, 114, 121, 126, 132, 138, 142, 148, 152, 156, 160, 163, 166, 170, 173, 174,
    178, 181, 184, 186, 189, 190, 194, 196, 198, 200, 202, 205, 206, 209, 211, 214, 216, 218, 220,
    222, 224, 225, 227, 229, 230, 232, 233, 235, 237, 238, 240, 241, 242, 243, 244, 246, 246, 248,
    249, 250, 251, 252, 253, 254,
];

const EXP_SCALE: [u8; 33] = [
    0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 11, 14, 16, 19, 23, 27, 33, 39, 47, 56, 66, 80, 94, 110, 126, 142,
    158, 174, 190, 206, 222, 238, 250,
];

const PITCH_MOD_SENS: [i32; 8] = [0, 10, 20, 33, 55, 92, 153, 255];
const AMP_MOD_SENS: [u32; 4] = [0, 4342338, 7171437, 16777216];

fn scale_velocity(velocity: i32, sensitivity: i32) -> i32 {
    let v = VELOCITY[(velocity.clamp(0, 127) >> 1) as usize] as i32 - 239;
    ((sensitivity * v + 7) >> 3) << 4
}

fn scale_rate(note: i32, sensitivity: i32) -> i32 {
    let x = (note / 3 - 7).clamp(0, 31);
    (sensitivity * x) >> 3
}

fn scale_curve(group: i32, depth: i32, curve: i32) -> i32 {
    let scale = if curve == 0 || curve == 3 {
        (group * depth * 329) >> 12
    } else {
        (EXP_SCALE[group.min(32) as usize] as i32 * depth * 329) >> 15
    };
    if curve < 2 { -scale } else { scale }
}

/// How much louder or quieter an operator is at a key, from its keyboard scaling settings.
pub fn scale_level(note: i32, break_point: i32, depth: (i32, i32), curve: (i32, i32)) -> i32 {
    let offset = note - break_point - 17;
    if offset >= 0 {
        scale_curve((offset + 1) / 3, depth.1, curve.1)
    } else {
        scale_curve(-(offset - 1) / 3, depth.0, curve.0)
    }
}

fn round_to_semitone(freq: i32) -> i32 {
    freq - (freq - 50857777) % ((1 << 24) / 12)
}

/// What a note needs from the rest of the synth.
pub struct NoteContext<'a> {
    pub rt: &'a RateTables,
    pub tuning: &'a Tuning,
    pub live: Option<&'a mut (dyn LiveTuning + 'static)>,
}

#[derive(Clone, Debug, Default)]
pub struct Note {
    initialised: bool,
    env: [Env; 6],
    ops: [OpParams; 6],
    pitch_env: PitchEnv,
    base_pitch: [i32; 6],
    porta_pitch: [i32; 6],
    fb: [i32; 2],
    fb_shift: i32,
    amp_sens: [u32; 6],
    fixed: [bool; 6],
    op_switch: u8,
    key: i32,
    channel: u8,
    amp_mod_depth: i32,
    pitch_mod_depth: i32,
    pitch_mod_sens: i32,
    algorithm: usize,
    live_freq: f64,
    /// Per-note expression.
    pub bend: i32,
    pub pressure: i32,
    pub timbre: i32,
}

/// What the display needs to know about a note.
#[derive(Clone, Copy, Debug, Default)]
pub struct NoteStatus {
    pub amp: [i32; 6],
    pub env_stage: [u8; 6],
    pub pitch_stage: u8,
}

fn four(p: &[u8], at: usize) -> [i32; 4] {
    std::array::from_fn(|i| p[at + i] as i32)
}

impl Note {
    fn osc_freq(&mut self, cx: &mut NoteContext, op: &[u8]) -> i32 {
        let (mode, coarse, fine, detune) = (op[17], op[18] as i32, op[19] as i32, op[20] as i32);
        if mode != 0 {
            let mut f = (4458616i32.wrapping_mul((coarse & 3) * 100 + fine)) >> 3;
            if detune > 7 {
                f += 13457 * (detune - 7);
            }
            return f;
        }
        let mut f = match cx.live.as_deref_mut().filter(|l| cx.tuning.is_standard() && l.online()) {
            Some(live) => {
                self.live_freq = live.frequency(self.key.clamp(0, 127) as u8, self.channel as i8 - 1);
                let per_octave = ((1 << 24) as f64 / 2f64.ln()) as i32;
                (self.live_freq.ln() * per_octave as f64) as i32
            }
            None => {
                self.live_freq = 0.0;
                cx.tuning.log_freq(self.key)
            }
        };
        // Measured by Dexed's author on his own DX7.
        let ratio = 0.0209 * (-0.396 * (f as f32 / (1 << 24) as f32) as f64).exp() / 7.0;
        f = (f as f64 + ratio * f as f64 * (detune - 7) as f64) as i32;
        f = f.wrapping_add(COARSE[(coarse & 31) as usize]);
        if fine != 0 {
            f = f.wrapping_add((24204406.323123 * (1.0 + 0.01 * fine as f64).ln() + 0.5).floor() as i32);
        }
        f
    }

    fn out_level(&self, op: &[u8], velocity: i32) -> i32 {
        let mut level = scale_out_level(op[16] as i32);
        level += scale_level(
            self.key,
            op[8] as i32,
            (op[9] as i32, op[10] as i32),
            (op[11] as i32, op[12] as i32),
        );
        level = level.min(127) << 5;
        (level + scale_velocity(velocity, op[15] as i32)).max(0)
    }

    fn set_globals(&mut self, p: &[u8]) {
        self.algorithm = (p[offset::ALGORITHM] & 31) as usize;
        let feedback = (p[offset::FEEDBACK] & 7) as i32;
        self.fb_shift = if feedback != 0 { 8 - feedback } else { 16 };
        self.pitch_mod_depth = (p[139] as i32 * 165) >> 6;
        self.pitch_mod_sens = PITCH_MOD_SENS[(p[offset::PITCH_MOD_SENS] & 7) as usize];
        self.amp_mod_depth = (p[140] as i32 * 165) >> 6;
        self.op_switch = p[offset::OP_SWITCH];
    }

    /// Starts the note.
    pub fn init(&mut self, cx: &mut NoteContext, program: &Program, key: i32, velocity: i32, channel: u8) {
        let p = &program.0;
        self.initialised = true;
        self.key = key;
        self.channel = channel;
        for i in 0..6 {
            let op = &p[i * 21..i * 21 + 21];
            let level = self.out_level(op, velocity);
            let rate_scaling = scale_rate(key, op[13] as i32);
            self.env[i].init(cx.rt, four(op, 0), four(op, 4), level, rate_scaling);
            let f = self.osc_freq(cx, op);
            self.fixed[i] = op[17] != 0;
            self.base_pitch[i] = f;
            self.porta_pitch[i] = f;
            self.amp_sens[i] = AMP_MOD_SENS[(op[14] & 3) as usize];
        }
        self.pitch_env.set(cx.rt, four(p, offset::PITCH_RATE), four(p, offset::PITCH_LEVEL));
        self.set_globals(p);
        self.bend = 0;
        self.pressure = 0;
        self.timbre = 0;
    }

    /// Takes on an edited voice while sounding.
    pub fn update(&mut self, cx: &mut NoteContext, program: &Program, key: i32, velocity: i32, channel: u8) {
        let p = &program.0;
        self.key = key;
        self.channel = channel;
        for i in 0..6 {
            let op = &p[i * 21..i * 21 + 21];
            self.base_pitch[i] = self.osc_freq(cx, op);
            self.amp_sens[i] = AMP_MOD_SENS[(op[14] & 3) as usize];
            self.fixed[i] = op[17] != 0;
            let level = self.out_level(op, velocity);
            let rate_scaling = scale_rate(key, op[13] as i32);
            self.env[i].update(cx.rt, four(op, 0), four(op, 4), level, rate_scaling);
        }
        self.set_globals(p);
    }

    /// Follows a live tuning that may have moved since the last block.
    pub fn follow_live_tuning(&mut self, cx: &mut NoteContext, program: &Program) {
        let Some(live) = cx.live.as_deref_mut() else { return };
        let f = live.frequency(self.key.clamp(0, 127) as u8, self.channel as i8 - 1);
        if f == self.live_freq {
            return;
        }
        for i in 0..6 {
            self.base_pitch[i] = self.osc_freq(cx, &program.0[i * 21..i * 21 + 21]);
        }
    }

    pub fn start_portamento(&mut self, from: &Note) {
        self.porta_pitch = from.porta_pitch;
    }

    fn pitch_bend(&self, tuning: &Tuning, ctrl: &Controllers) -> i32 {
        let mut pb = ctrl.pitch_bend - 0x2000;
        if pb != 0 {
            if ctrl.bend_step == 0 {
                let range = if pb >= 0 { ctrl.bend_up } else { ctrl.bend_down };
                pb = (((pb << 11) as f32 * range as f32) as f64 / 12.0) as i32;
            } else {
                let steps = 12 / ctrl.bend_step;
                pb = pb * steps / 8191;
                pb = (pb * (8191 / steps)) << 11;
            }
        }
        pb += self.bend;

        // With a scale loaded the wheel moves along the notes of that scale.
        if !tuning.is_standard() && pb != 0 {
            let notes = ((pb >> 11) as f64 * 12.0 / 8192.0) as f32;
            let floor = notes.floor() as i32;
            let frac = notes - floor as f32;
            let at = |n: i32| tuning.log_freq(self.key + n);
            let target = (at(floor) as f64 * (1.0 - frac as f64) + (at(floor + 1) as f32 * frac) as f64) as f32;
            pb = (target - at(0) as f32) as i32;
        }
        pb
    }

    /// Renders one block.
    pub fn compute<'a>(
        &mut self,
        rt: &RateTables,
        tuning: &Tuning,
        core: &'a mut FmCore,
        engine: Engine,
        lfo: i32,
        lfo_delay: i32,
        ctrl: &Controllers,
    ) -> &'a [i32; N] {
        let m = if self.pressure != 0 || self.timbre != 0 {
            ctrl.note_mod(self.pressure, self.timbre)
        } else {
            ctrl.amount
        };

        // Pitch: the LFO and the controllers compete, the stronger one wins.
        let depth = self.pitch_mod_depth.wrapping_mul(lfo_delay) as u32;
        let swing = self.pitch_mod_sens.wrapping_mul(lfo - (1 << 23));
        let by_lfo = ((depth as i64 * swing as i64) >> 39) as i32;
        let by_ctrl = ((m.pitch as i64 * swing as i64) >> 14) as i32;
        let amount = by_lfo.wrapping_abs().max(by_ctrl.wrapping_abs());
        let mut pitch_mod = self.pitch_env.next(rt) + amount * if swing < 0 { -1 } else { 1 };
        let pitch_base = self.pitch_bend(tuning, ctrl) + ctrl.master_tune;
        pitch_mod = pitch_mod.wrapping_add(pitch_base);

        // Loudness.
        let lfo = (1 << 24) - lfo;
        let a1 = ((self.amp_mod_depth as i64 * lfo_delay as i64) >> 8) as u32;
        let a1 = ((a1 as i64 * lfo as i64) >> 24) as u32;
        let a2 = ((m.amp as i64 * lfo as i64) >> 7) as u32;
        let eg = ((m.eg + 1) as u32) << 17;
        let amp_mod = (1u32 << 24).wrapping_sub(eg).max(a1.max(a2));

        let porta_rate = if !ctrl.porta_on {
            rt.porta[0]
        } else if ctrl.porta_gliss {
            rt.porta_gliss[(ctrl.porta_time & 127) as usize]
        } else {
            rt.porta[(ctrl.porta_time & 127) as usize]
        };

        for i in 0..6 {
            if self.op_switch >> i & 1 == 0 {
                self.env[i].next(rt); // an operator that is off keeps its place in time
                self.ops[i].level_in = 0;
                continue;
            }
            let mut pitch = self.base_pitch[i];
            if self.fixed[i] {
                self.ops[i].freq = rt.phase_step(pitch.wrapping_add(pitch_base));
            } else {
                let cur = self.porta_pitch[i];
                let dst = self.base_pitch[i];
                if cur != dst {
                    pitch = if ctrl.porta_gliss { round_to_semitone(cur) } else { cur };
                    self.porta_pitch[i] = if cur < dst {
                        cur.saturating_add(porta_rate).min(dst)
                    } else {
                        cur.saturating_sub(porta_rate).max(dst)
                    };
                }
                self.ops[i].freq = rt.phase_step(pitch.wrapping_add(pitch_mod));
            }

            let mut level = self.env[i].next(rt);
            if self.amp_sens[i] != 0 {
                let sens = ((amp_mod as u64 * self.amp_sens[i] as u64) >> 24) as u32;
                let pt = ((sens as f32 / 262144.0) as f64 * 0.07 + 12.2).exp() as u32;
                let diff = ((level as i64 as u64).wrapping_mul((pt as u64) << 4) >> 28) as u32;
                level = level.wrapping_sub(diff as i32);
            }
            self.ops[i].level_in = level;
        }
        core.render(engine, &mut self.ops, self.algorithm, &mut self.fb, self.fb_shift)
    }

    pub fn key_up(&mut self, rt: &RateTables) {
        for env in &mut self.env {
            env.key(rt, false);
        }
        self.pitch_env.key(rt, false);
    }

    /// Mono mode, keys overlapping: the new note carries on from the old one.
    pub fn transfer_state(&mut self, src: &Note) {
        for i in 0..6 {
            self.env[i].transfer(&src.env[i]);
        }
        self.transfer_signal(src);
    }

    pub fn transfer_signal(&mut self, src: &Note) {
        for i in 0..6 {
            self.ops[i].gain_out = src.ops[i].gain_out;
            self.ops[i].phase = src.ops[i].phase;
        }
    }

    pub fn transfer_phase(&mut self, src: &Note) {
        for i in 0..6 {
            self.ops[i].phase = src.ops[i].phase;
        }
    }

    pub fn reset_phase(&mut self) {
        for op in &mut self.ops {
            op.gain_out = 0;
            op.phase = 0;
        }
    }

    /// Still audible, or about to be.
    pub fn is_playing(&self) -> bool {
        self.initialised && (0..6).any(|i| is_carrier(self.algorithm, i) && self.env[i].is_active())
    }

    pub fn status(&self) -> NoteStatus {
        NoteStatus {
            amp: std::array::from_fn(|i| tables().exp2(self.ops[i].level_in.wrapping_sub(14 << 24))),
            env_stage: std::array::from_fn(|i| self.env[i].stage()),
            pitch_stage: self.pitch_env.stage(),
        }
    }
}
