//! The low frequency oscillator. Ported from msfa `lfo.cc` (Apache 2.0, Google Inc.).

use crate::{rate::RateTables, tables::tables};

/// LFO speed in Hz for each of the 100 rate values, measured on a DX7.
pub const LFO_HZ: [f64; 100] = [
    0.062541, 0.125031, 0.312393, 0.437120, 0.624610, 0.750694, 0.936330, 1.125302, 1.249609,
    1.436782, 1.560915, 1.752081, 1.875117, 2.062494, 2.247191, 2.374451, 2.560492, 2.686728,
    2.873976, 2.998950, 3.188013, 3.369840, 3.500175, 3.682224, 3.812065, 4.000800, 4.186202,
    4.310716, 4.501260, 4.623209, 4.814636, 4.930480, 5.121901, 5.315191, 5.434783, 5.617346,
    5.750431, 5.946717, 6.062811, 6.248438, 6.431695, 6.564264, 6.749460, 6.868132, 7.052186,
    7.250580, 7.375719, 7.556294, 7.687577, 7.877738, 7.993605, 8.181967, 8.372405, 8.504848,
    8.685079, 8.810573, 8.986341, 9.122423, 9.300595, 9.500285, 9.607994, 9.798158, 9.950249,
    10.117361, 11.251125, 11.384335, 12.562814, 13.676149, 13.904338, 15.092062, 16.366612,
    16.638935, 17.869907, 19.193858, 19.425019, 20.833333, 21.034918, 22.502250, 24.003841,
    24.260068, 25.746653, 27.173913, 27.578599, 29.052876, 30.693677, 31.191516, 32.658393,
    34.317090, 34.674064, 36.416606, 38.197097, 38.550501, 40.387722, 40.749796, 42.625746,
    44.326241, 44.883303, 46.772685, 48.590865, 49.261084,
];

#[derive(Clone, Debug, Default)]
pub struct Lfo {
    phase: u32,
    delta: u32,
    waveform: u8,
    rand_state: u8,
    sync: bool,
    delay_state: u32,
    delay_inc: u32,
    delay_inc2: u32,
}

impl Lfo {
    /// `params` are the six LFO bytes of a voice: rate, delay, pitch depth, amp depth, sync, wave.
    pub fn reset(&mut self, rt: &RateTables, params: &[u8]) {
        let rate = params[0].min(99) as usize;
        self.delta = (LFO_HZ[rate] * rt.lfo_ratio as f64) as u32;
        let a = 99 - params[1].min(99) as i32;
        if a == 99 {
            self.delay_inc = !0;
            self.delay_inc2 = !0;
        } else {
            let a = (16 + (a & 15)) << (1 + (a >> 4));
            self.delay_inc = rt.lfo_unit.wrapping_mul(a as u32);
            let a = (a & 0xff80).max(0x80);
            self.delay_inc2 = rt.lfo_unit.wrapping_mul(a as u32);
        }
        self.waveform = params[5];
        self.sync = params[4] != 0;
    }

    /// The oscillator for the next block, 0..1 in Q24.
    pub fn next(&mut self) -> i32 {
        self.phase = self.phase.wrapping_add(self.delta);
        let phase = self.phase;
        match self.waveform {
            // triangle
            0 => {
                let x = (phase >> 7) ^ (phase >> 31).wrapping_neg();
                (x & ((1 << 24) - 1)) as i32
            }
            // saw down
            1 => ((!phase ^ (1 << 31)) >> 8) as i32,
            // saw up
            2 => ((phase ^ (1 << 31)) >> 8) as i32,
            // square
            3 => (((!phase) >> 7) & (1 << 24)) as i32,
            // sine
            4 => (1 << 23) + (tables().sin((phase >> 8) as i32) >> 1),
            // sample and hold
            5 => {
                if phase < self.delta {
                    self.rand_state = self.rand_state.wrapping_mul(179).wrapping_add(17);
                }
                ((self.rand_state ^ 0x80) as i32 + 1) << 16
            }
            _ => 1 << 23,
        }
    }

    /// The fade-in for the next block, 0..1 in Q24.
    pub fn next_delay(&mut self) -> i32 {
        let delta = if self.delay_state < (1 << 31) { self.delay_inc } else { self.delay_inc2 };
        let d = self.delay_state as u64 + delta as u64;
        if d > u32::MAX as u64 {
            return 1 << 24;
        }
        self.delay_state = d as u32;
        if d < (1 << 31) { 0 } else { ((d >> 7) & ((1 << 24) - 1)) as i32 }
    }

    pub fn key_down(&mut self) {
        if self.sync {
            self.phase = (1 << 31) - 1;
        }
        self.delay_state = 0;
    }
}
