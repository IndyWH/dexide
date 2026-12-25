//! Every parameter: what it is called, how far it goes, and what it changes.
//!
//! The ids are the ones Dexed uses, so that anyone who knows its parameters can find them here.

use std::{collections::HashMap, sync::OnceLock};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Float,
    Int,
    Bool,
    Choice(&'static [&'static str]),
}

/// The part of the synth a parameter belongs to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    /// A byte of the voice. The byte is the shown value plus the second number.
    Voice(usize, i32),
    /// The on/off switch of an operator block, 0 for operator 6.
    OpSwitch(usize),
    Cutoff,
    Resonance,
    Volume,
    Tune,
    Mono,
    MonoPriority,
    Engine,
    BendUp,
    BendDown,
    BendStep,
    /// Source (wheel, foot, breath, aftertouch) and what is set (range, pitch, amp, EG bias).
    Mod(usize, usize),
    TransposeByScale,
    Glissando,
    Portamento,
    Mpe,
    MpeBend,
    /// The arp and the chords read all their settings at once.
    Arp,
}

#[derive(Clone, Debug)]
pub struct Param {
    pub id: String,
    pub name: String,
    /// A folder for hosts that show parameters as a tree.
    pub group: String,
    pub kind: Kind,
    pub min: f32,
    pub max: f32,
    pub default: f32,
    pub target: Target,
}

pub const LFO_WAVES: &[&str] = &["Triangle", "Saw down", "Saw up", "Square", "Sine", "Sample & hold"];
pub const CURVES: &[&str] = &["−LIN", "−EXP", "+EXP", "+LIN"];
pub const ENGINES: &[&str] = &["Modern (24-bit)", "Mark I", "OPL"];
pub const PRIORITIES: &[&str] = &["Low note", "High note", "Last note"];
pub const MOD_SOURCES: [&str; 4] = ["Wheel", "Foot", "Breath", "Aftertouch"];
pub const ARP_HOLDS: &[&str] = &["Stop", "Keep playing", "Collect notes", "Keys on and off"];
pub const ARP_RATES: &[&str] = &["1/4", "1/8", "1/8T", "1/16", "1/16T", "1/32"];
pub const ARP_STARTS: &[&str] = &["Restart", "In time"];
/// The major key that has the same notes, as letters go.
pub const CHORD_KEYS: &[&str] = &["C", "Db", "D", "Eb", "E", "F", "F#", "G", "Ab", "A", "Bb", "B"];
pub const CHORD_PARTS: &[&str] = &["A", "B", "C", "D", "E", "F", "G", "H"];
pub const CHORD_BASS: &[&str] = &["As written", "Add a deep root", "Leave out"];
const ON_OFF: &[&str] = &["Off", "On"];

/// Where each parameter sits in the list.
pub mod index {
    pub const OUTPUT: usize = 0;
    pub const CUTOFF: usize = 1;
    pub const RESONANCE: usize = 2;
    pub const ALGORITHM: usize = 3;
    pub const FEEDBACK: usize = 4;
    pub const LFO_RATE: usize = 5;
    pub const LFO_DELAY: usize = 6;
    pub const LFO_PITCH: usize = 7;
    pub const LFO_AMP: usize = 8;
    pub const LFO_SYNC: usize = 9;
    pub const OSC_SYNC: usize = 10;
    pub const LFO_WAVE: usize = 11;
    pub const TRANSPOSE: usize = 12;
    pub const PITCH_MOD_SENS: usize = 13;
    pub const MONO: usize = 14;
    pub const MONO_PRIORITY: usize = 15;
    pub const TUNE: usize = 16;
    pub const PITCH_RATE: usize = 17;
    pub const PITCH_LEVEL: usize = 21;
    pub const OPS: usize = 25;
    pub const OP_SIZE: usize = 22;
    pub const AFTER_OPS: usize = OPS + 6 * OP_SIZE;
    pub const MOD: usize = AFTER_OPS;
    pub const TRANSPOSE_BY_SCALE: usize = AFTER_OPS + 16;
    pub const GLISSANDO: usize = AFTER_OPS + 17;
    pub const PORTAMENTO: usize = AFTER_OPS + 18;
    pub const ENGINE: usize = AFTER_OPS + 19;
    pub const BEND_UP: usize = AFTER_OPS + 20;
    pub const BEND_DOWN: usize = AFTER_OPS + 21;
    pub const BEND_STEP: usize = AFTER_OPS + 22;
    pub const MPE: usize = AFTER_OPS + 23;
    pub const MPE_BEND: usize = AFTER_OPS + 24;
    pub const ARP: usize = AFTER_OPS + 25;
    pub const CHORDS: usize = ARP + arp::SIZE;
    pub const COUNT: usize = CHORDS + chords::SIZE;

    /// The settings of the chord sequencer, counted from `CHORDS`.
    pub mod chords {
        pub const ON: usize = 0;
        pub const PART: usize = 1;
        pub const KEY: usize = 2;
        pub const SMOOTH: usize = 3;
        pub const STRUM: usize = 4;
        pub const SPREAD: usize = 5;
        pub const LOUDNESS: usize = 6;
        pub const HUMAN: usize = 7;
        pub const OCTAVE: usize = 8;
        pub const BASS: usize = 9;
        pub const KEYS: usize = 10;
        pub const SIZE: usize = 11;
    }

    /// The arp's settings, counted from `ARP`.
    pub mod arp {
        pub const ON: usize = 0;
        pub const HOLD: usize = 1;
        pub const TEMPO: usize = 2;
        pub const RATE: usize = 3;
        pub const START: usize = 4;
        pub const STEPS: usize = 5;
        pub const SWING: usize = 6;
        pub const HUMAN: usize = 7;
        pub const PULSE_ON: usize = 8;
        pub const PULSE_NOTES: usize = 9;
        pub const BEATS: usize = 10;
        pub const TURN: usize = 11;
        pub const PULSE_LENGTH: usize = 12;
        pub const PULSE_LOUDNESS: usize = 13;
        pub const PULSE_OCTAVE: usize = 14;
        pub const RUN_ON: usize = 15;
        pub const SHAPE: usize = 16;
        pub const DENSITY: usize = 17;
        pub const SHIFT: usize = 18;
        pub const OCTAVES: usize = 19;
        pub const RUN_LENGTH: usize = 20;
        pub const RUN_LOUDNESS: usize = 21;
        pub const RUN_OCTAVE: usize = 22;
        pub const EXTRA: usize = 23;
        pub const REPEATS: usize = 24;
        pub const LEAPS: usize = 25;
        pub const ONLY_RUN: usize = 26;
        pub const DICE: usize = 27;
        pub const SIZE: usize = 28;
    }

    /// Within an operator.
    pub mod op {
        pub const RATE: usize = 0;
        pub const LEVEL: usize = 4;
        pub const BREAK_POINT: usize = 8;
        pub const LEFT_DEPTH: usize = 9;
        pub const RIGHT_DEPTH: usize = 10;
        pub const LEFT_CURVE: usize = 11;
        pub const RIGHT_CURVE: usize = 12;
        pub const RATE_SCALING: usize = 13;
        pub const AMP_SENS: usize = 14;
        pub const VELOCITY: usize = 15;
        pub const OUT_LEVEL: usize = 16;
        pub const FIXED: usize = 17;
        pub const COARSE: usize = 18;
        pub const FINE: usize = 19;
        pub const DETUNE: usize = 20;
        pub const SWITCH: usize = 21;
    }

    /// `number` is the operator's number on the panel, 1 to 6.
    pub const fn operator(number: usize, what: usize) -> usize {
        OPS + (number - 1) * OP_SIZE + what
    }

    /// `source` is wheel, foot, breath, aftertouch; `what` is range, pitch, amp, EG bias.
    pub const fn modulation(source: usize, what: usize) -> usize {
        MOD + source * 4 + what
    }
}

fn param(id: &str, name: &str, group: &str, kind: Kind, range: (f32, f32), default: f32, target: Target) -> Param {
    let (min, max) = match kind {
        Kind::Bool => (0.0, 1.0),
        Kind::Choice(c) => (0.0, c.len() as f32 - 1.0),
        _ => range,
    };
    Param { id: id.into(), name: name.into(), group: group.into(), kind, min, max, default, target }
}

fn build() -> Vec<Param> {
    use Kind::*;
    use Target::*;
    use dexide_engine::arp::pattern::{PULSE_NOTES, SHAPES};
    // The synth starts with the first built-in sound, so its values are the defaults.
    let init = dexide_engine::Cartridge::parse(crate::banks::BUILT_IN[0].1).0.unpack(0).0;
    let mut v = Vec::with_capacity(index::COUNT);
    let voice = |id: &str, name: &str, group: &str, kind: Kind, max: f32, pos: usize, shift: i32| {
        let top = max - shift as f32;
        param(id, name, group, kind, (-shift as f32, top), init[pos] as f32 - shift as f32, Voice(pos, shift))
    };

    v.push(param("output", "Volume", "Sound", Float, (0.0, 1.0), 1.0, Volume));
    v.push(param("cutoff", "Filter cutoff", "Sound", Float, (0.0, 1.0), 1.0, Cutoff));
    v.push(param("resonance", "Filter resonance", "Sound", Float, (0.0, 1.0), 0.0, Resonance));
    v.push(voice("algorithm", "Algorithm", "Voice", Int, 31.0, 134, -1));
    v.push(voice("feedback", "Feedback", "Voice", Int, 7.0, 135, 0));
    v.push(voice("lfoRate", "LFO speed", "LFO", Int, 99.0, 137, 0));
    v.push(voice("lfoDelay", "LFO delay", "LFO", Int, 99.0, 138, 0));
    v.push(voice("lfoPmDepth", "LFO pitch depth", "LFO", Int, 99.0, 139, 0));
    v.push(voice("lfoAmpDepth", "LFO amp depth", "LFO", Int, 99.0, 140, 0));
    v.push(voice("lfoKeySync", "LFO key sync", "LFO", Bool, 1.0, 141, 0));
    v.push(voice("oscKeySync", "Oscillator key sync", "Voice", Bool, 1.0, 136, 0));
    v.push(voice("lfoWaveform", "LFO wave", "LFO", Choice(LFO_WAVES), 5.0, 142, 0));
    v.push(voice("transpose", "Transpose", "Voice", Int, 48.0, 144, 24));
    v.push(voice("pitchModSens", "Pitch mod sensitivity", "LFO", Int, 7.0, 143, 0));
    v.push(param("monoMode", "Mono", "Play", Bool, (0.0, 1.0), 0.0, Mono));
    v.push(param("monoPriority", "Mono priority", "Play", Choice(PRIORITIES), (0.0, 0.0), 2.0, MonoPriority));
    v.push(param("masterTuneAdj", "Master tune", "Sound", Float, (-1.0, 1.0), 0.0, Tune));
    for i in 0..4 {
        let n = i + 1;
        v.push(voice(&format!("pitchEgRate{n}"), &format!("Pitch EG rate {n}"), "Pitch EG", Int, 99.0, 126 + i, 0));
    }
    for i in 0..4 {
        let n = i + 1;
        v.push(voice(&format!("pitchEgLevel{n}"), &format!("Pitch EG level {n}"), "Pitch EG", Int, 99.0, 130 + i, 0));
    }

    for op in 1..=6usize {
        let base = (6 - op) * 21;
        let group = format!("Operator {op}");
        let mut add = |id: &str, name: &str, kind: Kind, max: f32, pos: usize, shift: i32| {
            v.push(voice(&format!("op{op}{id}"), &format!("OP{op} {name}"), &group, kind, max, base + pos, shift));
        };
        for i in 0..4 {
            add(&format!("egRate{}", i + 1), &format!("EG rate {}", i + 1), Int, 99.0, i, 0);
        }
        for i in 0..4 {
            add(&format!("egLevel{}", i + 1), &format!("EG level {}", i + 1), Int, 99.0, 4 + i, 0);
        }
        add("breakpoint", "break point", Int, 99.0, 8, 0);
        add("lScaleDepth", "left depth", Int, 99.0, 9, 0);
        add("rScaleDepth", "right depth", Int, 99.0, 10, 0);
        add("lKeyScale", "left curve", Choice(CURVES), 3.0, 11, 0);
        add("rKeyScale", "right curve", Choice(CURVES), 3.0, 12, 0);
        add("rateScaling", "rate scaling", Int, 7.0, 13, 0);
        add("ampModeSens", "amp mod sensitivity", Int, 3.0, 14, 0);
        add("keyVelocity", "velocity sensitivity", Int, 7.0, 15, 0);
        add("outputLevel", "level", Int, 99.0, 16, 0);
        add("mode", "fixed frequency", Bool, 1.0, 17, 0);
        add("frequencyCoarse", "coarse", Int, 31.0, 18, 0);
        add("frequencyFine", "fine", Int, 99.0, 19, 0);
        add("detune", "detune", Int, 14.0, 20, 7);
        v.push(param(&format!("op{op}on"), &format!("OP{op} on"), &group, Bool, (0.0, 1.0), 1.0, OpSwitch(6 - op)));
    }

    for (s, source) in MOD_SOURCES.iter().enumerate() {
        let id = format!("mod{source}");
        v.push(param(&id, &format!("{source} range"), "Modulation", Int, (0.0, 99.0), 0.0, Mod(s, 0)));
        for (w, (what, label)) in [("Pitch", "to pitch"), ("Amp", "to amp"), ("EgBias", "to EG bias")].iter().enumerate() {
            v.push(param(&format!("{id}{what}"), &format!("{source} {label}"), "Modulation", Bool, (0.0, 1.0), 0.0, Mod(s, w + 1)));
        }
    }
    v.push(param("transposeTuningScale", "Transpose by scale", "Play", Bool, (0.0, 1.0), 1.0, TransposeByScale));
    v.push(param("glissando", "Glissando", "Play", Bool, (0.0, 1.0), 0.0, Glissando));
    v.push(param("portamentoTm", "Portamento", "Play", Int, (0.0, 99.0), 0.0, Portamento));
    v.push(param("engineType", "Engine", "Sound", Choice(ENGINES), (0.0, 0.0), 1.0, Engine));
    v.push(param("pitchRangeUp", "Bend range up", "Play", Int, (0.0, 48.0), 3.0, BendUp));
    v.push(param("pitchRangeDown", "Bend range down", "Play", Int, (0.0, 48.0), 3.0, BendDown));
    v.push(param("pitchStep", "Bend step", "Play", Int, (0.0, 12.0), 0.0, BendStep));
    v.push(param("mpeEnabled", "MPE", "Play", Bool, (0.0, 1.0), 0.0, Mpe));
    v.push(param("mpeBendRange", "MPE bend range", "Play", Int, (0.0, 96.0), 48.0, MpeBend));
    let mut arp = |id: &str, name: &str, kind: Kind, min: f32, max: f32, default: f32| {
        v.push(param(&format!("arp{id}"), &format!("Arp {name}"), "Arp", kind, (min, max), default, Arp));
    };
    arp("On", "on", Bool, 0.0, 1.0, 0.0);
    arp("Hold", "after keys", Choice(ARP_HOLDS), 0.0, 0.0, 0.0);
    arp("Tempo", "tempo", Int, 40.0, 240.0, 120.0);
    arp("Rate", "step length", Choice(ARP_RATES), 0.0, 0.0, 3.0);
    arp("Start", "new chord", Choice(ARP_STARTS), 0.0, 0.0, 1.0);
    arp("Steps", "steps", Int, 4.0, 64.0, 16.0);
    arp("Swing", "swing", Int, 50.0, 75.0, 50.0);
    arp("Human", "human", Int, 0.0, 100.0, 10.0);
    arp("PulseOn", "pulse on", Bool, 0.0, 1.0, 1.0);
    arp("PulseNotes", "pulse notes", Choice(PULSE_NOTES), 0.0, 0.0, 0.0);
    arp("Beats", "beats", Int, 0.0, 16.0, 5.0);
    arp("Turn", "turn", Int, 0.0, 15.0, 0.0);
    arp("PulseLength", "pulse length", Int, 10.0, 400.0, 90.0);
    arp("PulseLoudness", "pulse loud", Int, 1.0, 127.0, 104.0);
    arp("PulseOctave", "pulse octave", Int, -2.0, 2.0, 0.0);
    arp("RunOn", "run on", Bool, 0.0, 1.0, 1.0);
    arp("Shape", "shape", Int, 1.0, SHAPES.len() as f32, 7.0);
    arp("Density", "density", Int, 0.0, 100.0, 80.0);
    arp("Shift", "shift", Int, -16.0, 16.0, 0.0);
    arp("Octaves", "octaves", Int, 1.0, 3.0, 2.0);
    arp("RunLength", "run length", Int, 10.0, 400.0, 55.0);
    arp("RunLoudness", "run loud", Int, 1.0, 127.0, 78.0);
    arp("RunOctave", "run octave", Int, -2.0, 2.0, 0.0);
    arp("Extra", "extra notes", Int, 0.0, 100.0, 20.0);
    arp("Repeats", "repeats", Int, 0.0, 100.0, 0.0);
    arp("Leaps", "leaps", Int, 0.0, 100.0, 5.0);
    arp("OnlyRun", "colour run only", Bool, 0.0, 1.0, 1.0);
    arp("Dice", "dice", Int, 0.0, 999.0, 1.0);
    let mut chords = |id: &str, name: &str, kind: Kind, min: f32, max: f32, default: f32| {
        v.push(param(&format!("chords{id}"), &format!("Chords {name}"), "Chords", kind, (min, max), default, Arp));
    };
    chords("On", "on", Bool, 0.0, 1.0, 0.0);
    chords("Part", "part", Choice(CHORD_PARTS), 0.0, 0.0, 0.0);
    chords("Key", "key", Choice(CHORD_KEYS), 0.0, 0.0, 0.0);
    chords("Smooth", "smooth joins", Bool, 0.0, 1.0, 1.0);
    chords("Strum", "strum", Int, 0.0, 100.0, 10.0);
    chords("Spread", "spread", Int, 1.0, 3.0, 1.0);
    chords("Loudness", "loudness", Int, 1.0, 127.0, 90.0);
    chords("Human", "human", Int, 0.0, 100.0, 10.0);
    chords("Octave", "octave", Int, -2.0, 2.0, 0.0);
    chords("Bass", "lowest note", Choice(CHORD_BASS), 0.0, 0.0, 0.0);
    chords("Keys", "keys play them", Bool, 0.0, 1.0, 0.0);
    debug_assert_eq!(v.len(), index::COUNT);
    v
}

pub fn params() -> &'static [Param] {
    static P: OnceLock<Vec<Param>> = OnceLock::new();
    P.get_or_init(build)
}

/// Looks a parameter up by its id.
pub fn find(id: &str) -> Option<usize> {
    static M: OnceLock<HashMap<&'static str, usize>> = OnceLock::new();
    M.get_or_init(|| params().iter().enumerate().map(|(i, p)| (p.id.as_str(), i)).collect()).get(id).copied()
}

/// The voice byte for each parameter that has one.
pub fn param_for_voice_byte(offset: usize) -> Option<usize> {
    static M: OnceLock<[u16; 156]> = OnceLock::new();
    let map = M.get_or_init(|| {
        let mut m = [u16::MAX; 156];
        for (i, p) in params().iter().enumerate() {
            if let Target::Voice(o, _) = p.target {
                m[o] = i as u16;
            }
        }
        m
    });
    map.get(offset).filter(|i| **i != u16::MAX).map(|i| *i as usize)
}

impl Param {
    /// The nearest value the parameter can take.
    pub fn snap(&self, value: f32) -> f32 {
        if value.is_nan() {
            return self.default;
        }
        let v = value.clamp(self.min, self.max);
        // Adding zero turns -0 into 0, which would show its sign.
        (if self.kind == Kind::Float { v } else { v.round() }) + 0.0
    }

    pub fn normalize(&self, value: f32) -> f32 {
        (value - self.min) / (self.max - self.min)
    }

    pub fn denormalize(&self, n: f32) -> f32 {
        self.snap(self.min + n.clamp(0.0, 1.0) * (self.max - self.min))
    }

    pub fn is_stepped(&self) -> bool {
        self.kind != Kind::Float
    }

    pub fn show(&self, value: f32) -> String {
        match (self.kind, self.target) {
            (Kind::Choice(c), _) => c[(value.max(0.0) as usize).min(c.len() - 1)].to_string(),
            (Kind::Bool, _) => ON_OFF[(value > 0.5) as usize].to_string(),
            (_, Target::Voice(134, _)) => format!("{value:.0}"),
            (_, Target::Voice(o, _)) if o < 126 && o % 21 == 8 => key_name(value as i32),
            (_, Target::Voice(144, _)) => note_name(value as i32 + 60),
            (_, Target::Tune) => match (value * 100.0).round() {
                0.0 => "0 cent".into(),
                v => format!("{v:+} cent"),
            },
            (Kind::Float, _) => format!("{:.0}", value * 100.0),
            (_, Target::Arp) if self.min < 0.0 && value > 0.0 => format!("{value:+.0}"),
            (_, Target::Voice(_, 7)) => if value == 0.0 { "0".into() } else { format!("{value:+.0}") },
            _ => format!("{value:.0}"),
        }
    }

    /// Reads back what `show` writes, or a plain number.
    pub fn read(&self, text: &str) -> Option<f32> {
        let t = text.trim();
        match self.kind {
            Kind::Choice(c) => c.iter().position(|x| x.eq_ignore_ascii_case(t)).map(|i| i as f32),
            Kind::Bool => match t.to_ascii_lowercase().as_str() {
                "on" | "1" => Some(1.0),
                "off" | "0" => Some(0.0),
                _ => None,
            },
            Kind::Float => t.split_whitespace().next()?.parse::<f32>().ok().map(|v| self.snap(v / 100.0)),
            Kind::Int => t.parse::<f32>().ok().map(|v| self.snap(v)).or_else(|| {
                (self.min as i32..=self.max as i32).find(|v| self.show(*v as f32).eq_ignore_ascii_case(t)).map(|v| v as f32)
            }),
        }
    }
}

const NOTES: [&str; 12] = ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"];

/// A MIDI note's name, with middle C as C3 as on the DX7.
pub fn note_name(note: i32) -> String {
    format!("{}{}", NOTES[note.rem_euclid(12) as usize], note.div_euclid(12) - 2)
}

/// The break point's key: 0 is A-1.
pub fn key_name(value: i32) -> String {
    const N: [&str; 12] = ["A", "A#", "B", "C", "C#", "D", "D#", "E", "F", "F#", "G", "G#"];
    format!("{}{}", N[value.rem_euclid(12) as usize], (value + 9) / 12 - 1)
}
