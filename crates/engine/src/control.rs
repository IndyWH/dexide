//! Controller positions and what they are set to change.

/// One modulation source: how far it reaches (0..99) and what it reaches.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ModRoute {
    pub range: i32,
    pub pitch: bool,
    pub amp: bool,
    pub eg: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ModAmount {
    pub amp: i32,
    pub pitch: i32,
    pub eg: i32,
}

#[derive(Clone, Debug)]
pub struct Controllers {
    /// 0x2000 is the centre.
    pub pitch_bend: i32,
    pub bend_up: i32,
    pub bend_down: i32,
    pub bend_step: i32,
    pub master_tune: i32,

    pub wheel: i32,
    pub breath: i32,
    pub foot: i32,
    pub aftertouch: i32,
    pub wheel_route: ModRoute,
    pub foot_route: ModRoute,
    pub breath_route: ModRoute,
    pub aftertouch_route: ModRoute,
    pub(crate) amount: ModAmount,

    pub porta_on: bool,
    pub porta_time: i32,
    pub porta_gliss: bool,

    /// Transpose by whole octaves moves by the length of the loaded scale.
    pub transpose_by_scale: bool,
}

impl Default for Controllers {
    fn default() -> Self {
        let mut c = Self {
            pitch_bend: 0x2000,
            bend_up: 3,
            bend_down: 3,
            bend_step: 0,
            master_tune: 0,
            wheel: 0,
            breath: 0,
            foot: 0,
            aftertouch: 0,
            wheel_route: ModRoute::default(),
            foot_route: ModRoute::default(),
            breath_route: ModRoute::default(),
            aftertouch_route: ModRoute::default(),
            amount: ModAmount::default(),
            porta_on: false,
            porta_time: 0,
            porta_gliss: false,
            transpose_by_scale: true,
        };
        c.refresh();
        c
    }
}

impl Controllers {
    /// The amounts for a note with its own pressure and timbre. Pressure acts as aftertouch and
    /// timbre as the foot controller.
    pub fn note_mod(&self, pressure: i32, timbre: i32) -> ModAmount {
        let mut a = ModAmount::default();
        for (value, r) in [
            (self.wheel, self.wheel_route),
            (self.breath, self.breath_route),
            (self.foot.max(timbre), self.foot_route),
            (self.aftertouch.max(pressure), self.aftertouch_route),
        ] {
            let total = (value as f32 * (0.01 * r.range as f64) as f32) as i32;
            if r.amp {
                a.amp = a.amp.max(total);
            }
            if r.pitch {
                a.pitch = a.pitch.max(total);
            }
            if r.eg {
                a.eg = a.eg.max(total);
            }
        }
        // With nothing routed to it, EG bias is fully open.
        if !(self.wheel_route.eg || self.foot_route.eg || self.breath_route.eg || self.aftertouch_route.eg) {
            a.eg = 127;
        }
        a
    }

    pub fn refresh(&mut self) {
        self.amount = self.note_mod(0, 0);
    }
}
