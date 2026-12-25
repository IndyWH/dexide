//! One voice (155 parameters) and one cartridge (32 voices), in the DX7's own formats.
//!
//! Ported from Dexed's `Program.cpp` and `Cartridge.cpp` (GPL v3, Pascal Gauthier).

pub const PROGRAM_SIZE: usize = 155;
pub const SYSEX_SIZE: usize = 4104;
const HEADER: [u8; 6] = [0xf0, 0x43, 0x00, 0x09, 0x20, 0x00];

/// Offsets into a voice. Operator bytes repeat every 21, operator 6 first.
pub mod offset {
    pub const PITCH_RATE: usize = 126;
    pub const PITCH_LEVEL: usize = 130;
    pub const ALGORITHM: usize = 134;
    pub const FEEDBACK: usize = 135;
    pub const OSC_SYNC: usize = 136;
    pub const LFO: usize = 137;
    pub const PITCH_MOD_SENS: usize = 143;
    pub const TRANSPOSE: usize = 144;
    pub const NAME: usize = 145;
    pub const OP_SWITCH: usize = 155;
}

/// The highest value each voice byte can hold.
pub fn max_value(offset: usize) -> u8 {
    const OP: [u8; 21] = [99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 3, 3, 7, 3, 7, 99, 1, 31, 99, 14];
    match offset {
        0..=125 => OP[offset % 21],
        126..=133 => 99,
        134 => 31,
        135 => 7,
        136 => 1,
        137..=140 => 99,
        141 => 1,
        142 => 5,
        143 => 7,
        144 => 48,
        145..=154 => 127,
        _ => 63,
    }
}

pub fn checksum(data: &[u8]) -> u8 {
    data.iter().fold(0u8, |sum, b| sum.wrapping_sub(*b)) & 0x7f
}

/// A voice as the DX7 edits it, plus one byte of operator on/off switches.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Program(pub [u8; PROGRAM_SIZE + 1]);

impl Default for Program {
    fn default() -> Self {
        Self::init_voice()
    }
}

impl Program {
    /// Takes the 155 bytes of a voice dump. A few old sounds hold values above the DX7's own
    /// limits and rely on them, so they are kept; the engine copes with every 7-bit value.
    pub fn from_bytes(data: &[u8]) -> Self {
        let mut p = [0u8; PROGRAM_SIZE + 1];
        for (dst, src) in p.iter_mut().zip(data).take(PROGRAM_SIZE) {
            *dst = src & 0x7f;
        }
        p[offset::OP_SWITCH] = 0x3f;
        Self(p)
    }

    /// The DX7's INIT VOICE: a plain sine wave.
    pub fn init_voice() -> Self {
        let mut p = [0u8; PROGRAM_SIZE + 1];
        for op in 0..6 {
            let o = op * 21;
            p[o..o + 7].fill(99);
            p[o + 18] = 1;
            p[o + 20] = 7;
        }
        p[5 * 21 + 16] = 99;
        p[126..130].fill(99);
        p[130..134].fill(50);
        p[136..145].copy_from_slice(&[1, 35, 0, 0, 0, 1, 0, 3, 24]);
        p[145..155].copy_from_slice(b"INIT VOICE");
        p[offset::OP_SWITCH] = 0x3f;
        Self(p)
    }

    pub fn name(&self) -> String {
        display_name(&self.0[offset::NAME..offset::NAME + 10])
    }

    pub fn set_name(&mut self, name: &str) {
        let mut chars = name.chars();
        for slot in &mut self.0[offset::NAME..offset::NAME + 10] {
            *slot = match chars.next() {
                Some(c) if (' '..='\u{7f}').contains(&c) => c as u8,
                _ => b' ',
            };
        }
    }

    /// The same sound, whatever the operator switches say.
    pub fn same_voice(&self, other: &Program) -> bool {
        self.0[..PROGRAM_SIZE] == other.0[..PROGRAM_SIZE]
    }

    /// A single-voice dump that a DX7 will accept.
    pub fn to_sysex(&self, channel: u8) -> [u8; 163] {
        let mut out = [0u8; 163];
        out[..6].copy_from_slice(&[0xf0, 0x43, channel & 15, 0x00, 0x01, 0x1b]);
        out[6..161].copy_from_slice(&self.0[..PROGRAM_SIZE]);
        out[161] = checksum(&self.0[..PROGRAM_SIZE]);
        out[162] = 0xf7;
        out
    }
}

/// The DX7's character set has a yen sign and two arrows where ASCII has other things.
pub fn display_name(raw: &[u8]) -> String {
    raw.iter()
        .map(|c| match c & 0x7f {
            92 => 'Y',
            126 => '>',
            127 => '<',
            c if c < 32 => ' ',
            c => c as char,
        })
        .collect()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LoadResult {
    Ok,
    BadChecksum,
    /// No DX7 bank was found. The bytes were taken as they came.
    NotDx7,
}

#[derive(Clone, PartialEq, Eq)]
pub struct Cartridge {
    data: [u8; SYSEX_SIZE],
}

impl Default for Cartridge {
    fn default() -> Self {
        let mut c = Self { data: [0; SYSEX_SIZE] };
        for i in 0..32 {
            c.pack(&Program::init_voice(), i);
        }
        c
    }
}

impl Cartridge {
    /// Finds a 32-voice bank in a sysex file.
    pub fn parse(stream: &[u8]) -> (Self, LoadResult) {
        let mut cart = Self { data: [0; SYSEX_SIZE] };
        let raw = |cart: &mut Self| {
            let n = stream.len().min(4096);
            cart.data[6..6 + n].copy_from_slice(&stream[..n]);
            LoadResult::NotDx7
        };
        let mut rest = &stream[..stream.len().min(65535)];
        while rest.len() >= SYSEX_SIZE && rest[0] == 0xf0 {
            let Some(end) = rest.iter().position(|b| *b == 0xf7) else { break };
            if end == SYSEX_SIZE - 1 {
                cart.data.copy_from_slice(&rest[..SYSEX_SIZE]);
                let ok = checksum(&cart.data[6..4102]) == rest[4102];
                return (cart, if ok { LoadResult::Ok } else { LoadResult::BadChecksum });
            }
            rest = &rest[end + 1..];
        }
        let r = raw(&mut cart);
        (cart, r)
    }

    /// The bank as a sysex dump, with a fresh header and checksum.
    pub fn to_sysex(&self) -> [u8; SYSEX_SIZE] {
        let mut out = self.data;
        out[..6].copy_from_slice(&HEADER);
        out[4102] = checksum(&out[6..4102]);
        out[4103] = 0xf7;
        out
    }

    fn slot(&self, ix: usize) -> &[u8] {
        &self.data[6 + ix * 128..6 + (ix + 1) * 128]
    }

    pub fn name(&self, ix: usize) -> String {
        display_name(&self.slot(ix)[118..128])
    }

    pub fn copy_slot(&mut self, to: usize, from: &Cartridge, ix: usize) {
        self.data[6 + to * 128..6 + (to + 1) * 128].copy_from_slice(from.slot(ix));
    }

    pub fn unpack(&self, ix: usize) -> Program {
        let bulk = self.slot(ix.min(31));
        let mut p = [0u8; PROGRAM_SIZE + 1];
        for op in 0..6 {
            let b = &bulk[op * 17..op * 17 + 17];
            let u = &mut p[op * 21..op * 21 + 21];
            for i in 0..11 {
                u[i] = b[i] & 0x7f;
            }
            u[11] = b[11] & 3;
            u[12] = (b[11] >> 2) & 3;
            u[13] = b[12] & 7;
            u[14] = b[13] & 3;
            u[15] = (b[13] >> 2) & 7;
            u[16] = b[14] & 0x7f;
            u[17] = b[15] & 1;
            u[18] = (b[15] >> 1) & 0x1f;
            u[19] = b[16] & 0x7f;
            u[20] = (b[12] >> 3) & 0xf;
        }
        for i in 0..8 {
            p[126 + i] = norm(bulk[102 + i] & 0x7f, 99);
        }
        p[134] = bulk[110] & 0x1f;
        p[135] = bulk[111] & 7;
        p[136] = (bulk[111] >> 3) & 1;
        for i in 0..4 {
            p[137 + i] = bulk[112 + i] & 0x7f;
        }
        p[141] = bulk[116] & 1;
        p[142] = (bulk[116] >> 1) & 7;
        p[143] = (bulk[116] >> 4) & 7;
        p[144] = bulk[117] & 0x7f;
        for i in 0..10 {
            p[145 + i] = bulk[118 + i] & 0x7f;
        }
        p[offset::OP_SWITCH] = 0x3f;
        Program(p)
    }

    /// Stores a voice in a slot. An operator that is switched off is stored with level 0, because
    /// the DX7 format has no place for the switch.
    pub fn pack(&mut self, program: &Program, ix: usize) {
        let src = &program.0;
        let bulk = &mut self.data[6 + ix * 128..6 + (ix + 1) * 128];
        for op in 0..6 {
            let u = &src[op * 21..op * 21 + 21];
            let b = &mut bulk[op * 17..op * 17 + 17];
            b[..11].copy_from_slice(&u[..11]);
            b[11] = (u[11] & 3) | ((u[12] & 3) << 2);
            b[12] = (u[13] & 7) | ((u[20] & 15) << 3);
            b[13] = (u[14] & 3) | ((u[15] & 7) << 2);
            // Bit `op` of the switch byte belongs to operator block `op`, as in the engine.
            b[14] = if src[offset::OP_SWITCH] >> op & 1 != 0 { u[16] } else { 0 };
            b[15] = (u[17] & 1) | ((u[18] & 31) << 1);
            b[16] = u[19];
        }
        bulk[102..111].copy_from_slice(&src[126..135]);
        bulk[111] = (src[135] & 7) | ((src[136] & 1) << 3);
        bulk[112..116].copy_from_slice(&src[137..141]);
        bulk[116] = (src[141] & 1) | ((src[142] & 7) << 1) | ((src[143] & 7) << 4);
        bulk[117] = src[144];
        for i in 0..10 {
            let c = src[145 + i];
            bulk[118 + i] = if (32..=127).contains(&c) { c } else { b' ' };
        }
    }
}

/// A byte over the maximum is taken as random data and scaled into range, as Dexed does.
fn norm(value: u8, max: u8) -> u8 {
    if value <= max { value } else { (value as f32 / 255.0 * max as f32) as u8 }
}
