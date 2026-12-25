//! MPE: one MIDI channel per note, each with its own bend, pressure and timbre.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Expression {
    pub bend: i32,
    pub pressure: i32,
    pub timbre: i32,
}

impl Default for Expression {
    fn default() -> Self {
        Self { bend: 0x2000, pressure: 0, timbre: 0 }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Zone {
    members: i32,
    note_bend_range: i32,
    master_bend_range: i32,
}

impl Zone {
    const OFF: Zone = Zone { members: 0, note_bend_range: 48, master_bend_range: 2 };
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LayoutChange {
    None,
    BendRange,
    Channels,
}

#[derive(Clone, Copy, Debug)]
struct RpnState {
    msb: u8,
    lsb: u8,
    registered: bool,
}

#[derive(Clone, Debug)]
pub struct Mpe {
    lower: Zone,
    upper: Zone,
    expression: [Expression; 16],
    rpn: [RpnState; 16],
    user: (bool, i32),
}

impl Default for Mpe {
    fn default() -> Self {
        Self {
            lower: Zone::OFF,
            upper: Zone::OFF,
            expression: [Expression::default(); 16],
            rpn: [RpnState { msb: 0xff, lsb: 0xff, registered: false }; 16],
            user: (false, -1),
        }
    }
}

impl Mpe {
    pub fn is_active(&self) -> bool {
        self.lower.members > 0 || self.upper.members > 0
    }

    fn in_lower(&self, channel: u8) -> bool {
        let c = channel as i32;
        1 < c && c <= 1 + self.lower.members
    }

    fn in_upper(&self, channel: u8) -> bool {
        let c = channel as i32;
        c < 16 && 16 - self.upper.members <= c
    }

    pub fn is_member(&self, channel: u8) -> bool {
        self.in_lower(channel) || self.in_upper(channel)
    }

    fn set_zone(&mut self, lower: bool, zone: Zone) {
        let zone = Zone { members: zone.members.clamp(0, 15), ..zone };
        if lower { self.lower = zone } else { self.upper = zone }
        if zone.members > 0 && self.lower.members + self.upper.members >= 15 {
            // This is -1 for a zone of 15, as in JUCE. It counts as a change when MPE is turned off,
            // which silences the notes that were held in MPE mode.
            let rest = 14 - zone.members;
            if lower { self.upper.members = rest } else { self.lower.members = rest }
        }
    }

    fn compare(&mut self, before: (Zone, Zone)) -> LayoutChange {
        if before.0.members != self.lower.members || before.1.members != self.upper.members {
            self.expression = [Expression::default(); 16];
            LayoutChange::Channels
        } else if before != (self.lower, self.upper) {
            LayoutChange::BendRange
        } else {
            LayoutChange::None
        }
    }

    /// Applies the user's settings. A layout sent by the controller is kept while they are unchanged.
    pub fn configure(&mut self, enabled: bool, bend_range: i32) -> LayoutChange {
        let before = (self.lower, self.upper);
        let (was_enabled, was_range) = self.user;
        self.user = (enabled, bend_range);
        if enabled != was_enabled {
            self.lower = Zone::OFF;
            self.upper = Zone::OFF;
            if enabled {
                self.set_zone(true, Zone { members: 15, note_bend_range: bend_range, master_bend_range: 2 });
            }
        } else if enabled && bend_range != was_range {
            self.lower.note_bend_range = bend_range;
        }
        self.compare(before)
    }

    /// Looks for the zone layout (RPN 6) and bend range (RPN 0) messages.
    pub fn controller(&mut self, channel: u8, cc: u8, value: u8) -> LayoutChange {
        let state = &mut self.rpn[(channel - 1) as usize & 15];
        match cc {
            98 | 99 => state.registered = false,
            100 => {
                state.lsb = value;
                state.registered = true;
            }
            101 => {
                state.msb = value;
                state.registered = true;
            }
            6 if state.registered && state.msb == 0 => {
                let before = (self.lower, self.upper);
                let v = value as i32;
                match (state.lsb, channel) {
                    (6, 1) if v < 16 => self.set_zone(true, Zone { members: v, ..Zone::OFF }),
                    (6, 16) if v < 16 => self.set_zone(false, Zone { members: v, ..Zone::OFF }),
                    (0, 1) => self.lower.master_bend_range = v.min(96),
                    (0, 16) => self.upper.master_bend_range = v.min(96),
                    (0, c) if self.in_lower(c) => self.lower.note_bend_range = v.min(96),
                    (0, c) if self.in_upper(c) => self.upper.note_bend_range = v.min(96),
                    _ => {}
                }
                return self.compare(before);
            }
            _ => {}
        }
        LayoutChange::None
    }

    /// Stores a per-note expression message. Returns false if it was not one.
    pub fn expression_message(&mut self, status: u8, channel: u8, d1: u8, d2: u8) -> bool {
        if !self.is_member(channel) {
            return false;
        }
        let e = &mut self.expression[(channel - 1) as usize & 15];
        match (status, d1) {
            (0xe0, _) => e.bend = d1 as i32 | ((d2 as i32) << 7),
            (0xd0, _) => e.pressure = d1 as i32,
            (0xb0, 74) => e.timbre = d2 as i32,
            (0xb0, 121) => *e = Expression::default(),
            _ => return false,
        }
        true
    }

    pub fn expression(&self, channel: u8) -> Expression {
        self.expression[(channel - 1) as usize & 15]
    }

    /// A member channel's bend as a log frequency.
    pub fn log_bend(&self, channel: u8) -> i32 {
        let zone = if self.in_lower(channel) { self.lower } else { self.upper };
        let bend = ((self.expression(channel).bend - 0x2000) << 11) as f32;
        ((bend * zone.note_bend_range as f32) as f64 / 12.0) as i32
    }
}
