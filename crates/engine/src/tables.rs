//! Lookup tables that do not depend on the sample rate.
//!
//! Ported from msfa `sin.cc` and `exp2.cc` (Apache 2.0, Google Inc.). The tables are built once
//! and shared by every instance.

use std::sync::OnceLock;

const LG_SAMPLES: i32 = 10;
const SAMPLES: usize = 1 << LG_SAMPLES;

/// Interleaved `delta, value` pairs, as in the original: one cache line serves both halves of an
/// interpolation.
pub struct Tables {
    sin: [i32; SAMPLES * 2],
    exp2: [i32; SAMPLES * 2],
}

/// The shared tables, built on first use.
pub fn tables() -> &'static Tables {
    static TABLES: OnceLock<Box<Tables>> = OnceLock::new();
    TABLES.get_or_init(|| {
        Box::new(Tables {
            sin: build_sin(),
            exp2: build_exp2(),
        })
    })
}

fn build_sin() -> [i32; SAMPLES * 2] {
    const ROUND: i64 = 1 << 29;
    let mut tab = [0i32; SAMPLES * 2];
    let dphase = 2.0 * std::f64::consts::PI / SAMPLES as f64;
    let c = (dphase.cos() * (1 << 30) as f64 + 0.5).floor() as i32 as i64;
    let s = (dphase.sin() * (1 << 30) as f64 + 0.5).floor() as i32 as i64;
    let mut u: i64 = 1 << 30;
    let mut v: i64 = 0;
    for i in 0..SAMPLES / 2 {
        let y = ((v + 32) >> 6) as i32;
        tab[(i << 1) + 1] = y;
        tab[((i + SAMPLES / 2) << 1) + 1] = -y;
        let t = (u * s + v * c + ROUND) >> 30;
        u = (u * c - v * s + ROUND) >> 30;
        v = t;
    }
    for i in 0..SAMPLES - 1 {
        tab[i << 1] = tab[(i << 1) + 3] - tab[(i << 1) + 1];
    }
    tab[(SAMPLES << 1) - 2] = -tab[(SAMPLES << 1) - 1];
    tab
}

fn build_exp2() -> [i32; SAMPLES * 2] {
    let mut tab = [0i32; SAMPLES * 2];
    let inc = (1.0 / SAMPLES as f64).exp2();
    let mut y = (1i64 << 30) as f64;
    for i in 0..SAMPLES {
        tab[(i << 1) + 1] = (y + 0.5).floor() as i32;
        y *= inc;
    }
    for i in 0..SAMPLES - 1 {
        tab[i << 1] = tab[(i << 1) + 3] - tab[(i << 1) + 1];
    }
    tab[(SAMPLES << 1) - 2] = (1u32 << 31).wrapping_sub(tab[(SAMPLES << 1) - 1] as u32) as i32;
    tab
}

impl Tables {
    /// Sine. Phase is Q24 per cycle, the result is Q24.
    #[inline(always)]
    pub fn sin(&self, phase: i32) -> i32 {
        const SHIFT: i32 = 24 - LG_SAMPLES;
        let low = phase & ((1 << SHIFT) - 1);
        let ix = ((phase >> (SHIFT - 1)) & ((SAMPLES as i32 - 1) << 1)) as usize;
        let dy = self.sin[ix] as i64;
        let y0 = self.sin[ix + 1];
        y0.wrapping_add(((dy * low as i64) >> SHIFT) as i32)
    }

    /// Two to the power of `x`. Q24 in, Q24 out.
    #[inline]
    pub fn exp2(&self, x: i32) -> i32 {
        const SHIFT: i32 = 24 - LG_SAMPLES;
        let low = x & ((1 << SHIFT) - 1);
        let ix = ((x >> (SHIFT - 1)) & ((SAMPLES as i32 - 1) << 1)) as usize;
        let dy = self.exp2[ix] as i64;
        let y0 = self.exp2[ix + 1];
        let y = y0.wrapping_add(((dy * low as i64) >> SHIFT) as i32);
        // The C++ shifts by an amount that can pass 31 for a silent operator; x86 masks it to
        // five bits and so does `wrapping_shr`, which keeps the two in step.
        y.wrapping_shr((6 - (x >> 24)) as u32)
    }
}
