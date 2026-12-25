//! The operator envelope. Ported from msfa `env.cc` (Apache 2.0, Google Inc.).

use crate::{LG_N, N, rate::RateTables};

const LEVEL_LUT: [i32; 20] = [
    0, 5, 9, 13, 17, 20, 23, 25, 27, 29, 31, 33, 35, 37, 39, 41, 42, 43, 45, 46,
];

/// How long a stage lasts, in samples at 44.1 kHz, when its start and end levels are the same.
const STATICS: [i32; 77] = [
    1764000, 1764000, 1411200, 1411200, 1190700, 1014300, 992250, 882000, 705600, 705600, 584325,
    507150, 502740, 441000, 418950, 352800, 308700, 286650, 253575, 220500, 220500, 176400, 145530,
    145530, 125685, 110250, 110250, 88200, 88200, 74970, 61740, 61740, 55125, 48510, 44100, 37485,
    31311, 30870, 27562, 27562, 22050, 18522, 17640, 15435, 14112, 13230, 11025, 9261, 9261, 7717,
    6615, 6615, 5512, 5512, 4410, 3969, 3969, 3439, 2866, 2690, 2249, 1984, 1896, 1808, 1411, 1367,
    1234, 1146, 926, 837, 837, 705, 573, 573, 529, 441, 441,
];

#[derive(Clone, Debug, Default)]
pub struct Env {
    initialised: bool,
    rates: [i32; 4],
    levels: [i32; 4],
    outlevel: i32,
    rate_scaling: i32,
    /// 2^24 is one doubling.
    level: i32,
    target: i32,
    rising: bool,
    stage: i32,
    inc: i32,
    static_count: i32,
    down: bool,
}

pub fn scale_out_level(level: i32) -> i32 {
    if level >= 20 {
        28 + level
    } else {
        LEVEL_LUT[level.max(0) as usize]
    }
}

impl Env {
    pub fn init(&mut self, rt: &RateTables, rates: [i32; 4], levels: [i32; 4], outlevel: i32, rate_scaling: i32) {
        self.initialised = true;
        self.rates = rates;
        self.levels = levels;
        self.outlevel = outlevel;
        self.rate_scaling = rate_scaling;
        self.level = 0;
        self.down = true;
        self.advance(rt, 0);
    }

    /// New values for a note that is already sounding.
    pub fn update(&mut self, rt: &RateTables, rates: [i32; 4], levels: [i32; 4], outlevel: i32, rate_scaling: i32) {
        self.rates = rates;
        self.levels = levels;
        self.outlevel = outlevel;
        self.rate_scaling = rate_scaling;
        if self.down {
            self.advance(rt, 2);
        }
    }

    /// The level for the next block, in Q24 per doubling.
    pub fn next(&mut self, rt: &RateTables) -> i32 {
        if self.static_count != 0 {
            self.static_count -= N as i32;
            if self.static_count <= 0 {
                self.static_count = 0;
                self.advance(rt, self.stage + 1);
            }
        }

        if (self.stage < 3 || (self.stage < 4 && !self.down)) && self.static_count == 0 {
            if self.rising {
                const JUMP: i32 = 1716 << 16;
                self.level = self.level.max(JUMP);
                // In 64 bits, because at very low sample rates one step can pass the 32-bit limit.
                let step = (((17 << 24) - self.level) >> 24) as i64 * self.inc as i64;
                self.level = (self.level as i64 + step).clamp(i32::MIN as i64, i32::MAX as i64) as i32;
                if self.level >= self.target {
                    self.level = self.target;
                    self.advance(rt, self.stage + 1);
                }
            } else {
                self.level -= self.inc;
                if self.level <= self.target {
                    self.level = self.target;
                    self.advance(rt, self.stage + 1);
                }
            }
        }
        self.level
    }

    pub fn key(&mut self, rt: &RateTables, down: bool) {
        if self.down != down {
            self.down = down;
            self.advance(rt, if down { 0 } else { 3 });
        }
    }

    fn advance(&mut self, rt: &RateTables, stage: i32) {
        self.stage = stage;
        if stage >= 4 {
            return;
        }
        let ix = stage as usize;
        let new_level = self.levels[ix];
        let mut actual = scale_out_level(new_level) >> 1;
        actual = (actual << 6) + self.outlevel - 4256;
        self.target = actual.max(16) << 16;
        self.rising = self.target > self.level;

        let qrate = (((self.rates[ix] * 41) >> 6) + self.rate_scaling).min(63);

        if self.target == self.level || (stage == 0 && new_level == 0) {
            let rate = (self.rates[ix] + self.rate_scaling).min(99);
            let mut count = if rate < 77 { STATICS[rate as usize] } else { 20 * (99 - rate) };
            if rate < 77 && stage == 0 && new_level == 0 {
                count /= 20; // the attack is scaled faster
            }
            self.static_count = ((count as i64 * rt.env_multiplier as i64) >> 24) as i32;
        } else {
            self.static_count = 0;
        }

        let inc = (4 + (qrate & 3)) << (2 + LG_N + (qrate >> 2));
        self.inc = ((inc as i64 * rt.env_multiplier as i64) >> 24) as i32;
    }

    pub fn stage(&self) -> u8 {
        self.stage as u8
    }

    /// Takes over another note's envelope, for legato in mono mode.
    pub fn transfer(&mut self, src: &Env) {
        let initialised = self.initialised;
        *self = src.clone();
        self.initialised = initialised;
    }

    /// Active until it has reached a final level of zero.
    pub fn is_active(&self) -> bool {
        self.initialised && (self.stage < 4 || self.levels[3] > 0)
    }
}
