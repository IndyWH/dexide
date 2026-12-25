//! The output stage: DC filter, volume and the four-pole low-pass filter.
//!
//! Ported from Dexed's `PluginFx.cpp` (GPL v3, Pascal Gauthier). The filter is by Filatov Vadim
//! (2DaT), from the OB-Xd project.

#[derive(Clone, Debug)]
pub struct Fx {
    /// 0..1, with 1 fully open.
    pub cutoff: f32,
    pub resonance: f32,
    pub gain: f32,

    s: [f32; 4],
    c: f32,
    d: f32,
    sample_rate_inv: f32,
    bright: f32,
    rcor24: f32,
    rcor24_inv: f32,
    target_cutoff: f32,
    target_reso: f32,
    smooth_cutoff: f32,
    smooth_reso: f32,
    smooth_coef: f32,
    bypassed: bool,
    seen: (f32, f32),
    dc_id: f32,
    dc_od: f32,
    dc_r: f32,
}

const PI: f32 = std::f32::consts::PI;

#[inline(always)]
fn one_pole(state: &mut f32, input: f32, cutoff: f32) -> f32 {
    let v = ((input - *state) * cutoff / (1.0 + cutoff)) as f64;
    let res = v + *state as f64;
    *state = (res + v) as f32;
    res as f32
}

fn log_scale(param: f32, min: f32, max: f32) -> f32 {
    const ROLLOFF: f32 = 19.0;
    (((param * (ROLLOFF + 1.0).ln()).exp() - 1.0) / ROLLOFF) * (max - min) + min
}

impl Fx {
    pub fn new(sample_rate: f64) -> Self {
        let sr = sample_rate as i32 as f32;
        let inv = 1.0 / sr;
        let rcrate = (44000.0f32 / sr).sqrt();
        let rcor24 = ((970.0f64 / 44000.0) * rcrate as f64) as f32;
        Self {
            cutoff: 1.0,
            resonance: 0.0,
            gain: 1.0,
            s: [0.0; 4],
            c: 0.0,
            d: 0.0,
            sample_rate_inv: inv,
            bright: ((sr * 0.5 - 10.0) * PI * inv).tan(),
            rcor24,
            rcor24_inv: 1.0 / rcor24,
            target_cutoff: 0.0,
            target_reso: 0.0,
            smooth_cutoff: (19000.0 * inv * PI).tan(),
            smooth_reso: 0.0,
            smooth_coef: (-1.0f32 / (0.01 * sr)).exp(),
            bypassed: true,
            seen: (-1.0, -1.0),
            dc_id: 0.0,
            dc_od: 0.0,
            dc_r: (1.0 - 126.0 / sr as f64) as f32,
        }
    }

    pub fn process(&mut self, work: &mut [f32]) {
        if work.is_empty() {
            return;
        }
        let mut last = self.dc_od;
        for x in work.iter_mut() {
            let input = *x;
            *x = input - self.dc_id + self.dc_r * last;
            self.dc_id = input;
            last = *x;
        }
        self.dc_od = last;

        if self.gain != 1.0 {
            for x in work.iter_mut() {
                *x *= self.gain;
            }
        }

        if (self.cutoff, self.resonance) != self.seen {
            self.target_reso = (0.991 - log_scale(1.0 - self.resonance, 0.0, 0.991) as f64) as f32;
            let hz = log_scale(self.cutoff, 60.0, 19000.0);
            self.target_cutoff = (hz * self.sample_rate_inv * PI).tan();
            self.seen = (self.cutoff, self.resonance);
        }

        // The filter is skipped when fully open. Going in and out of the path is crossfaded over
        // one buffer so that it does not click.
        let want_bypass = self.cutoff == 1.0;
        if want_bypass && self.bypassed {
            return;
        }
        let mut fade = 1.0f32;
        let mut fade_step = 0.0f32;
        if self.bypassed {
            self.bypassed = false;
            fade = 0.0;
            fade_step = 1.0 / work.len() as f32;
        } else if want_bypass && (self.smooth_cutoff - self.target_cutoff).abs() < 0.01 * self.target_cutoff {
            fade_step = -1.0 / work.len() as f32;
            self.bypassed = true;
        }

        for x in work.iter_mut() {
            self.smooth_cutoff = self.target_cutoff + self.smooth_coef * (self.smooth_cutoff - self.target_cutoff);
            self.smooth_reso = self.target_reso + self.smooth_coef * (self.smooth_reso - self.target_reso);
            let r24 = (3.5 * self.smooth_reso as f64) as f32;
            let g = self.smooth_cutoff;
            let lpc = g / (1.0 + g);

            let dry = *x;
            let hp = one_pole(&mut self.c, dry, (15.0 * self.sample_rate_inv) * PI);
            let s = (dry as f64 - 0.45 * hp as f64) as f32;
            let s = one_pole(&mut self.d, s, self.bright);

            let y0 = {
                let [s1, s2, s3, s4] = self.s;
                let ml = 1.0 / (1.0 + g);
                let sum = (lpc * (lpc * (lpc * s1 + s2) + s3) + s4) * ml;
                let gg = lpc * lpc * lpc * lpc;
                let y = (s - r24 * sum) / (1.0 + r24 * gg);
                (y as f64 + 1e-8) as f32
            };

            let v = ((y0 - self.s[0]) * lpc) as f64;
            let res = v + self.s[0] as f64;
            self.s[0] = (res + v) as f32;
            self.s[0] = (self.s[0] * self.rcor24).atan() * self.rcor24_inv;
            let y1 = res as f32;
            let y2 = one_pole(&mut self.s[1], y1, g);
            let y3 = one_pole(&mut self.s[2], y2, g);
            let y4 = one_pole(&mut self.s[3], y3, g);

            let out = (y4 as f64 * (1.0 + r24 as f64 * 0.45)) as f32;
            *x = out * fade + dry * (1.0 - fade);
            fade += fade_step;
        }
    }
}
