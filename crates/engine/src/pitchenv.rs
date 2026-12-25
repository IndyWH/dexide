//! The pitch envelope. Ported from msfa `pitchenv.cc` (Apache 2.0, Google Inc.).

use crate::rate::RateTables;

pub const PITCH_RATE: [u8; 100] = [
    1, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 9, 10, 10, 11, 11, 12, 12, 13, 13, 14, 14, 15, 16,
    16, 17, 18, 18, 19, 20, 21, 22, 23, 24, 25, 26, 27, 28, 30, 31, 33, 34, 36, 37, 38, 39, 41, 42,
    44, 46, 47, 49, 51, 53, 54, 56, 58, 60, 62, 64, 66, 68, 70, 72, 74, 76, 79, 82, 85, 88, 91, 94,
    98, 102, 106, 110, 115, 120, 125, 130, 135, 141, 147, 153, 159, 165, 171, 178, 185, 193, 202,
    211, 232, 243, 254, 255,
];

pub const PITCH_LEVEL: [i8; 100] = [
    -128, -116, -104, -95, -85, -76, -68, -61, -56, -52, -49, -46, -43, -41, -39, -37, -35, -33,
    -32, -31, -30, -29, -28, -27, -26, -25, -24, -23, -22, -21, -20, -19, -18, -17, -16, -15, -14,
    -13, -12, -11, -10, -9, -8, -7, -6, -5, -4, -3, -2, -1, 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11,
    12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25, 26, 27, 28, 29, 30, 31, 32, 33, 34, 35,
    38, 40, 43, 46, 49, 53, 58, 65, 73, 82, 92, 103, 115, 127,
];

#[derive(Clone, Debug, Default)]
pub struct PitchEnv {
    rates: [i32; 4],
    levels: [i32; 4],
    level: i32,
    target: i32,
    rising: bool,
    stage: i32,
    inc: i32,
    down: bool,
}

fn level_for(value: i32) -> i32 {
    (PITCH_LEVEL[value.clamp(0, 99) as usize] as i32) << 19
}

impl PitchEnv {
    pub fn set(&mut self, rt: &RateTables, rates: [i32; 4], levels: [i32; 4]) {
        self.rates = rates;
        self.levels = levels;
        self.level = level_for(levels[3]);
        self.down = true;
        self.advance(rt, 0);
    }

    /// The pitch offset for the next block, Q24 per octave.
    pub fn next(&mut self, rt: &RateTables) -> i32 {
        if self.stage < 3 || (self.stage < 4 && !self.down) {
            if self.rising {
                self.level += self.inc;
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
        if stage < 4 {
            self.target = level_for(self.levels[stage as usize]);
            self.rising = self.target > self.level;
            self.inc = PITCH_RATE[self.rates[stage as usize].clamp(0, 99) as usize] as i32 * rt.pitch_env_unit;
        }
    }

    pub fn stage(&self) -> u8 {
        self.stage as u8
    }
}
