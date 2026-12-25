//! Everything that depends on the sample rate.
//!
//! The C++ keeps these as global variables, so two copies of the plugin at different sample rates
//! would disturb each other. Here each synth owns its own set.

use crate::{LG_N, N};

const LG_SAMPLES: i32 = 10;
const SAMPLES: usize = 1 << LG_SAMPLES;
const SAMPLE_SHIFT: i32 = 24 - LG_SAMPLES;
const MAX_LOGFREQ_INT: i32 = 20;

#[derive(Clone)]
pub struct RateTables {
    pub sample_rate: f64,
    freq: [i32; SAMPLES + 1],
    /// Envelope speed relative to 44.1 kHz, Q24.
    pub env_multiplier: u32,
    pub pitch_env_unit: i32,
    pub lfo_unit: u32,
    pub lfo_ratio: u32,
    pub porta: [i32; 128],
    pub porta_gliss: [i32; 128],
}

impl RateTables {
    pub fn new(sample_rate: f64) -> Self {
        let mut freq = [0i32; SAMPLES + 1];
        let mut y = (1i64 << (24 + MAX_LOGFREQ_INT)) as f64 / sample_rate;
        let inc = 2f64.powf(1.0 / SAMPLES as f64);
        for slot in freq.iter_mut() {
            *slot = (y + 0.5).floor() as i32;
            y *= inc;
        }

        let mut porta = [0i32; 128];
        let mut porta_gliss = [0i32; 128];
        let step = ((1 << 24) / 12) as f64;
        for i in 0..128 {
            let per_period = |semis_per_second: f64| {
                let sps = semis_per_second * 2f64.powf(-0.062 * i as f64);
                (0.5 + step * (sps / sample_rate * N as f64)) as i32
            };
            porta[i] = per_period(2100.0);
            porta_gliss[i] = per_period(1300.0);
        }

        Self {
            sample_rate,
            freq,
            env_multiplier: ((44100.0 / sample_rate) * (1 << 24) as f64) as u32,
            pitch_env_unit: (N as f64 * (1 << 24) as f64 / (21.3 * sample_rate) + 0.5) as i32,
            lfo_unit: (N as f64 * 25190424.0 / sample_rate + 0.5) as i32 as u32,
            lfo_ratio: (4437500000.0 * N as f64 / sample_rate) as u32,
            porta,
            porta_gliss,
        }
    }

    /// Phase step per sample for a log frequency (Q24, one octave per unit).
    #[inline]
    pub fn phase_step(&self, logfreq: i32) -> i32 {
        let ix = ((logfreq & 0xff_ffff) >> SAMPLE_SHIFT) as usize;
        let y0 = self.freq[ix];
        let y1 = self.freq[ix + 1];
        let low = (logfreq & ((1 << SAMPLE_SHIFT) - 1)) as i64;
        let y = y0.wrapping_add((((y1.wrapping_sub(y0)) as i64 * low) >> SAMPLE_SHIFT) as i32);
        y.wrapping_shr((MAX_LOGFREQ_INT - (logfreq >> 24)) as u32)
    }
}

/// Phase advance over one block.
#[inline]
pub fn block_phase(step: i32) -> i32 {
    step.wrapping_shl(LG_N as u32)
}
