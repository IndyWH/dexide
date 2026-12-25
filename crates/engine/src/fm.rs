//! The three FM engines: six operators wired together by one of 32 algorithms.
//!
//! Ported from msfa `fm_core.cc` and `fm_op_kernel.cc` (Apache 2.0, Google Inc.) and from Dexed's
//! `EngineMkI.cpp` and `EngineOpl.cpp` (GPL v3, Pascal Gauthier).

use std::sync::OnceLock;

use crate::{LG_N, N, rate::block_phase, tables::tables};

/// Which of the three sine generators is used.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Engine {
    /// Clean 24-bit sines.
    Modern,
    /// The 12-bit log-sine arithmetic of the first DX7.
    #[default]
    MarkI,
    /// The coarser arithmetic of the Yamaha OPL chips.
    Opl,
}

impl Engine {
    pub fn from_index(ix: i32) -> Self {
        match ix {
            1 => Self::MarkI,
            2 => Self::Opl,
            _ => Self::Modern,
        }
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct OpParams {
    pub level_in: i32,
    pub gain_out: i32,
    pub freq: i32,
    pub phase: i32,
}

/// What each operator reads and writes, operator 6 first. Bits 0-1 are the output bus, bit 2 means
/// add, bits 4-5 are the input bus, bits 6 and 7 mark the two ends of the feedback loop.
pub const ALGORITHMS: [[u8; 6]; 32] = [
    [0xc1, 0x11, 0x11, 0x14, 0x01, 0x14], // 1
    [0x01, 0x11, 0x11, 0x14, 0xc1, 0x14], // 2
    [0xc1, 0x11, 0x14, 0x01, 0x11, 0x14], // 3
    [0xc1, 0x11, 0x94, 0x01, 0x11, 0x14], // 4
    [0xc1, 0x14, 0x01, 0x14, 0x01, 0x14], // 5
    [0xc1, 0x94, 0x01, 0x14, 0x01, 0x14], // 6
    [0xc1, 0x11, 0x05, 0x14, 0x01, 0x14], // 7
    [0x01, 0x11, 0xc5, 0x14, 0x01, 0x14], // 8
    [0x01, 0x11, 0x05, 0x14, 0xc1, 0x14], // 9
    [0x01, 0x05, 0x14, 0xc1, 0x11, 0x14], // 10
    [0xc1, 0x05, 0x14, 0x01, 0x11, 0x14], // 11
    [0x01, 0x05, 0x05, 0x14, 0xc1, 0x14], // 12
    [0xc1, 0x05, 0x05, 0x14, 0x01, 0x14], // 13
    [0xc1, 0x05, 0x11, 0x14, 0x01, 0x14], // 14
    [0x01, 0x05, 0x11, 0x14, 0xc1, 0x14], // 15
    [0xc1, 0x11, 0x02, 0x25, 0x05, 0x14], // 16
    [0x01, 0x11, 0x02, 0x25, 0xc5, 0x14], // 17
    [0x01, 0x11, 0x11, 0xc5, 0x05, 0x14], // 18
    [0xc1, 0x14, 0x14, 0x01, 0x11, 0x14], // 19
    [0x01, 0x05, 0x14, 0xc1, 0x14, 0x14], // 20
    [0x01, 0x14, 0x14, 0xc1, 0x14, 0x14], // 21
    [0xc1, 0x14, 0x14, 0x14, 0x01, 0x14], // 22
    [0xc1, 0x14, 0x14, 0x01, 0x14, 0x04], // 23
    [0xc1, 0x14, 0x14, 0x14, 0x04, 0x04], // 24
    [0xc1, 0x14, 0x14, 0x04, 0x04, 0x04], // 25
    [0xc1, 0x05, 0x14, 0x01, 0x14, 0x04], // 26
    [0x01, 0x05, 0x14, 0xc1, 0x14, 0x04], // 27
    [0x04, 0xc1, 0x11, 0x14, 0x01, 0x14], // 28
    [0xc1, 0x14, 0x01, 0x14, 0x04, 0x04], // 29
    [0x04, 0xc1, 0x11, 0x14, 0x04, 0x04], // 30
    [0xc1, 0x14, 0x04, 0x04, 0x04, 0x04], // 31
    [0xc4, 0x04, 0x04, 0x04, 0x04, 0x04], // 32
];

/// True if the operator is heard directly. `op` counts from operator 6 down, as in the voice data.
pub fn is_carrier(algorithm: usize, op: usize) -> bool {
    ALGORITHMS[algorithm & 31][op] & 4 != 0
}

/// One sine generator: how it turns level into gain, and phase and gain into a sample.
trait Osc {
    /// The gain that `gain_out == 0` stands for at the start of a note.
    const ZERO_GAIN: i32;
    fn gain(level: i32) -> i32;
    /// Loud enough to be worth computing.
    fn audible(gain1: i32, gain2: i32) -> bool;
    fn sample(&self, phase: i32, gain: i32) -> i32;
}

struct Modern(&'static crate::tables::Tables);

impl Osc for Modern {
    const ZERO_GAIN: i32 = 0;
    fn gain(level: i32) -> i32 {
        tables().exp2(level.wrapping_sub(14 << 24))
    }
    fn audible(gain1: i32, gain2: i32) -> bool {
        gain1 >= 1120 || gain2 >= 1120
    }
    #[inline(always)]
    fn sample(&self, phase: i32, gain: i32) -> i32 {
        ((self.0.sin(phase) as i64 * gain as i64) >> 24) as i32
    }
}

const ENV_MAX: i32 = 1 << 14;
const NEGATIVE: u16 = 0x8000;

struct MkiTables {
    log_sin: [u16; 1024],
    exp: [u16; 1024],
}

fn mki_tables() -> &'static MkiTables {
    static T: OnceLock<Box<MkiTables>> = OnceLock::new();
    T.get_or_init(|| {
        let mut t = Box::new(MkiTables { log_sin: [0; 1024], exp: [0; 1024] });
        for i in 0..1024 {
            let x = (((0.5 + i as f64) / 1024.0) * std::f64::consts::PI / 2.0).sin() as f32;
            t.log_sin[i] = (-1024.0 * (x as f64).log2()).round() as u16;
            let x = ((2f64.powf((i as f32 / 1024.0) as f64) - 1.0) * 4096.0) as f32;
            t.exp[i] = x.round() as u16;
        }
        t
    })
}

struct MarkI(&'static MkiTables);

impl MarkI {
    #[inline(always)]
    fn log_sin(&self, phi: u16) -> u16 {
        let ix = (phi & 1023) as usize;
        match phi & (1024 * 3) {
            0 => self.0.log_sin[ix],
            1024 => self.0.log_sin[ix ^ 1023],
            2048 => self.0.log_sin[ix] | NEGATIVE,
            _ => self.0.log_sin[ix ^ 1023] | NEGATIVE,
        }
    }
}

impl Osc for MarkI {
    const ZERO_GAIN: i32 = ENV_MAX - 1;
    fn gain(level: i32) -> i32 {
        ENV_MAX - (level >> 14)
    }
    fn audible(gain1: i32, gain2: i32) -> bool {
        gain1 <= ENV_MAX - 100 || gain2 <= ENV_MAX - 100
    }
    #[inline(always)]
    fn sample(&self, phase: i32, gain: i32) -> i32 {
        let v = self.log_sin((phase >> 12) as u16).wrapping_add(gain as u16);
        let negative = v & NEGATIVE != 0;
        let v = v & !NEGATIVE;
        let r = ((4096 + self.0.exp[((v & 0x3ff) ^ 0x3ff) as usize] as i32) >> (v >> 10)) & 0xffff;
        if negative { (-r - 1) << 13 } else { r << 13 }
    }
}

const OPL_LOG_SIN: [u16; 256] = [
    2137, 1731, 1543, 1419, 1326, 1252, 1190, 1137, 1091, 1050, 1013, 979, 949, 920, 894, 869, 846,
    825, 804, 785, 767, 749, 732, 717, 701, 687, 672, 659, 646, 633, 621, 609, 598, 587, 576, 566,
    556, 546, 536, 527, 518, 509, 501, 492, 484, 476, 468, 461, 453, 446, 439, 432, 425, 418, 411,
    405, 399, 392, 386, 380, 375, 369, 363, 358, 352, 347, 341, 336, 331, 326, 321, 316, 311, 307,
    302, 297, 293, 289, 284, 280, 276, 271, 267, 263, 259, 255, 251, 248, 244, 240, 236, 233, 229,
    226, 222, 219, 215, 212, 209, 205, 202, 199, 196, 193, 190, 187, 184, 181, 178, 175, 172, 169,
    167, 164, 161, 159, 156, 153, 151, 148, 146, 143, 141, 138, 136, 134, 131, 129, 127, 125, 122,
    120, 118, 116, 114, 112, 110, 108, 106, 104, 102, 100, 98, 96, 94, 92, 91, 89, 87, 85, 83, 82,
    80, 78, 77, 75, 74, 72, 70, 69, 67, 66, 64, 63, 62, 60, 59, 57, 56, 55, 53, 52, 51, 49, 48, 47,
    46, 45, 43, 42, 41, 40, 39, 38, 37, 36, 35, 34, 33, 32, 31, 30, 29, 28, 27, 26, 25, 24, 23, 23,
    22, 21, 20, 20, 19, 18, 17, 17, 16, 15, 15, 14, 13, 13, 12, 12, 11, 10, 10, 9, 9, 8, 8, 7, 7, 7,
    6, 6, 5, 5, 5, 4, 4, 4, 3, 3, 3, 2, 2, 2, 2, 1, 1, 1, 1, 1, 1, 1, 0, 0, 0, 0, 0, 0, 0, 0,
];

const OPL_EXP: [u16; 256] = [
    0, 3, 6, 8, 11, 14, 17, 20, 22, 25, 28, 31, 34, 37, 40, 42, 45, 48, 51, 54, 57, 60, 63, 66, 69,
    72, 75, 78, 81, 84, 87, 90, 93, 96, 99, 102, 105, 108, 111, 114, 117, 120, 123, 126, 130, 133,
    136, 139, 142, 145, 148, 152, 155, 158, 161, 164, 168, 171, 174, 177, 181, 184, 187, 190, 194,
    197, 200, 204, 207, 210, 214, 217, 220, 224, 227, 231, 234, 237, 241, 244, 248, 251, 255, 258,
    262, 265, 268, 272, 276, 279, 283, 286, 290, 293, 297, 300, 304, 308, 311, 315, 318, 322, 326,
    329, 333, 337, 340, 344, 348, 352, 355, 359, 363, 367, 370, 374, 378, 382, 385, 389, 393, 397,
    401, 405, 409, 412, 416, 420, 424, 428, 432, 436, 440, 444, 448, 452, 456, 460, 464, 468, 472,
    476, 480, 484, 488, 492, 496, 501, 505, 509, 513, 517, 521, 526, 530, 534, 538, 542, 547, 551,
    555, 560, 564, 568, 572, 577, 581, 585, 590, 594, 599, 603, 607, 612, 616, 621, 625, 630, 634,
    639, 643, 648, 652, 657, 661, 666, 670, 675, 680, 684, 689, 693, 698, 703, 708, 712, 717, 722,
    726, 731, 736, 741, 745, 750, 755, 760, 765, 770, 774, 779, 784, 789, 794, 799, 804, 809, 814,
    819, 824, 829, 834, 839, 844, 849, 854, 859, 864, 869, 874, 880, 885, 890, 895, 900, 906, 911,
    916, 921, 927, 932, 937, 942, 948, 953, 959, 964, 969, 975, 980, 986, 991, 996, 1002, 1007,
    1013, 1018,
];

struct Opl;

impl Osc for Opl {
    const ZERO_GAIN: i32 = 511;
    fn gain(level: i32) -> i32 {
        512 - (level >> 19)
    }
    fn audible(gain1: i32, gain2: i32) -> bool {
        gain1 <= 507 || gain2 <= 507
    }
    #[inline(always)]
    fn sample(&self, phase: i32, gain: i32) -> i32 {
        let phase = (phase >> 14) as u16;
        let ix = (phase & 0xff) as usize;
        let log = match phase & 0x300 {
            0 => OPL_LOG_SIN[ix],
            0x100 => OPL_LOG_SIN[ix ^ 0xff],
            0x200 => OPL_LOG_SIN[ix] | NEGATIVE,
            _ => OPL_LOG_SIN[ix ^ 0xff] | NEGATIVE,
        };
        let v = log.wrapping_add((gain as u16) << 3);
        let negative = v & NEGATIVE != 0;
        let v = v & !NEGATIVE;
        let r = (0x400 + OPL_EXP[((v & 0xff) ^ 0xff) as usize] as u32) << 1;
        let r = r.wrapping_shr((v >> 8) as u32) as i32;
        let y = if negative { (-r - 1) as i16 } else { r as i16 };
        (y as i32) << 14
    }
}

/// The output and the two buses that carry one operator's signal into another.
pub struct FmCore {
    bus: [[i32; N]; 3],
}

impl Default for FmCore {
    fn default() -> Self {
        // Build the shared tables here, so that the audio thread never does.
        tables();
        mki_tables();
        Self { bus: [[0; N]; 3] }
    }
}

struct Ramp {
    gain: i32,
    step: i32,
}

impl Ramp {
    #[inline(always)]
    fn new(gain1: i32, gain2: i32) -> Self {
        Self {
            gain: gain1,
            step: (gain2.wrapping_sub(gain1).wrapping_add((N >> 1) as i32)) >> LG_N,
        }
    }
    #[inline(always)]
    fn next(&mut self) -> i32 {
        self.gain = self.gain.wrapping_add(self.step);
        self.gain
    }
}

#[inline(always)]
fn write(out: &mut [i32; N], i: usize, y: i32, add: bool) {
    out[i] = if add { out[i].wrapping_add(y) } else { y };
}

impl FmCore {
    /// Renders one block of a voice. The result is valid until the next call.
    pub fn render(
        &mut self,
        engine: Engine,
        ops: &mut [OpParams; 6],
        algorithm: usize,
        fb: &mut [i32; 2],
        fb_shift: i32,
    ) -> &[i32; N] {
        self.bus[0] = [0; N];
        match engine {
            Engine::Modern => self.run(&Modern(tables()), false, ops, algorithm, fb, fb_shift),
            Engine::MarkI => self.run(&MarkI(mki_tables()), true, ops, algorithm, fb, fb_shift),
            Engine::Opl => self.run(&Opl, false, ops, algorithm, fb, fb_shift),
        }
        &self.bus[0]
    }

    /// `long_loops` turns on the feedback paths of algorithms 4 and 6, which run through three and
    /// two operators. Only the Mark I engine has them, as in Dexed.
    fn run<O: Osc>(
        &mut self,
        osc: &O,
        long_loops: bool,
        ops: &mut [OpParams; 6],
        algorithm: usize,
        fb: &mut [i32; 2],
        fb_shift: i32,
    ) {
        let algorithm = algorithm & 31;
        let mut wiring = ALGORITHMS[algorithm];
        let fb_on = fb_shift < 16;
        if long_loops && fb_on && (algorithm == 3 || algorithm == 5) {
            wiring[0] = 0xc4;
        }

        let mut has_contents = [true, false, false];
        let mut op = 0;
        while op < 6 {
            let flags = wiring[op];
            let mut add = flags & 4 != 0;
            let in_bus = ((flags >> 4) & 3) as usize;
            let out_bus = (flags & 3) as usize;
            let gain1 = if ops[op].gain_out == 0 { O::ZERO_GAIN } else { ops[op].gain_out };
            let gain2 = O::gain(ops[op].level_in);
            ops[op].gain_out = gain2;
            let OpParams { phase, freq, .. } = ops[op];
            let mut used = 1;

            if O::audible(gain1, gain2) {
                if !has_contents[out_bus] {
                    add = false;
                }
                if in_bus == 0 || !has_contents[in_bus] {
                    if flags & 0xc0 == 0xc0 && fb_on {
                        let out = &mut self.bus[out_bus];
                        match algorithm {
                            3 | 5 if long_loops => {
                                used = if algorithm == 3 { 3 } else { 2 };
                                let shift = (fb_shift + 2).min(16);
                                chain_feedback(osc, out, &mut ops[..used], gain1, gain2, fb, shift);
                            }
                            31 if long_loops => {
                                feedback(osc, out, phase, freq, gain1, gain2, fb, (fb_shift + 2).min(16), add)
                            }
                            _ => feedback(osc, out, phase, freq, gain1, gain2, fb, fb_shift, add),
                        }
                    } else {
                        let mut ramp = Ramp::new(gain1, gain2);
                        let mut phase = phase;
                        let out = &mut self.bus[out_bus];
                        for i in 0..N {
                            let y = osc.sample(phase, ramp.next());
                            write(out, i, y, add);
                            phase = phase.wrapping_add(freq);
                        }
                    }
                } else {
                    let input = self.bus[in_bus];
                    let mut ramp = Ramp::new(gain1, gain2);
                    let mut phase = phase;
                    let out = &mut self.bus[out_bus];
                    for i in 0..N {
                        let y = osc.sample(phase.wrapping_add(input[i]), ramp.next());
                        write(out, i, y, add);
                        phase = phase.wrapping_add(freq);
                    }
                }
                has_contents[out_bus] = true;
            } else if !add {
                has_contents[out_bus] = false;
            }

            for p in &mut ops[op..op + used] {
                p.phase = p.phase.wrapping_add(block_phase(p.freq));
            }
            op += used;
        }
    }
}

#[allow(clippy::too_many_arguments)]
#[inline(always)]
fn feedback<O: Osc>(
    osc: &O,
    out: &mut [i32; N],
    mut phase: i32,
    freq: i32,
    gain1: i32,
    gain2: i32,
    fb: &mut [i32; 2],
    shift: i32,
    add: bool,
) {
    let mut ramp = Ramp::new(gain1, gain2);
    let [mut y0, mut y] = *fb;
    for i in 0..N {
        let gain = ramp.next();
        let scaled = y0.wrapping_add(y) >> (shift + 1);
        y0 = y;
        y = osc.sample(phase.wrapping_add(scaled), gain);
        write(out, i, y, add);
        phase = phase.wrapping_add(freq);
    }
    *fb = [y0, y];
}

/// Feedback that runs through a whole stack of operators. `ops[0]` is the top of the stack.
fn chain_feedback<O: Osc>(
    osc: &O,
    out: &mut [i32; N],
    ops: &mut [OpParams],
    gain1: i32,
    gain2: i32,
    fb: &mut [i32; 2],
    shift: i32,
) {
    let mut phase = [0i32; 3];
    let mut gain = [0i32; 3];
    let mut step = [0i32; 3];
    for (i, p) in ops.iter_mut().enumerate() {
        phase[i] = p.phase;
        if i == 0 {
            gain[0] = gain1;
            step[0] = (gain2 - gain1 + (N >> 1) as i32) >> LG_N;
        } else {
            p.gain_out = O::gain(p.level_in);
            gain[i] = if p.gain_out == 0 { O::ZERO_GAIN } else { p.gain_out };
            step[i] = p.gain_out - gain[i];
        }
    }
    let [mut y0, mut y] = *fb;
    for slot in out.iter_mut() {
        let mut input = y0.wrapping_add(y) >> (shift + 1);
        y0 = y;
        for (i, p) in ops.iter().enumerate() {
            gain[i] = gain[i].wrapping_add(step[i]);
            input = osc.sample(phase[i].wrapping_add(input), gain[i]);
            phase[i] = phase[i].wrapping_add(p.freq);
        }
        y = input;
        *slot = y;
    }
    *fb = [y0, y];
}
