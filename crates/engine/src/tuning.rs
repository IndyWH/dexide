//! Which frequency each key plays: standard tuning, Scala files, or a live tuning source.
//!
//! The Scala reader follows the Surge Synth Team tuning library (MIT), which Dexed uses.

/// Log frequency of MIDI note 0, Q24 per octave: `(1 << 24) * (log2(440) - 69 / 12)`.
const BASE: i32 = 50857777;
const NOTES: usize = 512;
const MIDI_0_FREQ: f64 = 8.17579891564371;

/// A tuning that another program can change at any moment, such as MTS-ESP.
pub trait LiveTuning: Send {
    fn online(&self) -> bool;
    /// `channel` counts from 0; -1 means no channel.
    fn frequency(&mut self, note: u8, channel: i8) -> f64;
    /// True if the tuning source says that this key plays nothing.
    fn is_filtered(&mut self, note: u8, channel: i8) -> bool;
}

#[derive(Clone, Debug)]
pub struct Tuning {
    table: Option<Box<[f64; NOTES]>>,
    scale_length: i32,
    pub description: String,
}

impl Default for Tuning {
    fn default() -> Self {
        Self { table: None, scale_length: 12, description: "Standard tuning".into() }
    }
}

impl Tuning {
    pub fn is_standard(&self) -> bool {
        self.table.is_none()
    }

    pub fn scale_length(&self) -> i32 {
        self.scale_length
    }

    #[inline]
    pub fn log_freq(&self, note: i32) -> i32 {
        match &self.table {
            None => BASE.wrapping_add(((1 << 24) / 12) * note),
            Some(t) => {
                let ix = (note + 256).clamp(0, NOTES as i32 - 1) as usize;
                (t[ix] * (1 << 24) as f64 + BASE as f64) as i32
            }
        }
    }

    pub fn frequency(&self, note: i32) -> f64 {
        2f64.powf(self.log_freq(note) as f64 / (1 << 24) as f64)
    }

    /// Builds a tuning from the text of a scale file, a keyboard map file, or both. With neither it
    /// is the standard tuning.
    pub fn from_scala(scl: Option<&str>, kbm: Option<&str>) -> Result<Self, String> {
        if scl.is_none() && kbm.is_none() {
            return Ok(Self::default());
        }
        let scale = match scl {
            Some(s) => Scale::parse(s)?,
            None => Scale::equal_12(),
        };
        let map = match kbm {
            Some(k) => KeyMap::parse(k)?,
            None => KeyMap::default(),
        };
        let description = scale.description.trim().to_string();
        let scale_length = scale.cents.len() as i32;
        let table = build(scale, map)?;
        Ok(Self { table: Some(Box::new(table)), scale_length, description })
    }
}

struct Scale {
    description: String,
    cents: Vec<f64>,
}

impl Scale {
    fn equal_12() -> Self {
        Self { description: "12 tone equal temperament".into(), cents: (1..=12).map(|i| i as f64 * 100.0).collect() }
    }

    fn parse(text: &str) -> Result<Self, String> {
        let mut description = None;
        let mut count = None;
        let mut cents = Vec::new();
        for (ix, line) in text.lines().enumerate() {
            if line.starts_with('!') {
                continue;
            }
            match (&description, count) {
                (None, _) => description = Some(line.to_string()),
                (_, None) => {
                    let n = leading_int(line);
                    if n < 1 {
                        return Err("The scale file has no valid note count.".into());
                    }
                    count = Some(n as usize);
                }
                (_, Some(n)) if cents.len() < n && !line.trim().is_empty() => cents.push(tone(line, ix + 1)?),
                _ => {}
            }
        }
        let count = count.ok_or("The scale file ends before its note count.")?;
        if cents.len() != count {
            return Err(format!("The scale file says {count} notes but holds {}.", cents.len()));
        }
        Ok(Self { description: description.unwrap_or_default(), cents })
    }
}

fn leading_int(s: &str) -> i64 {
    let s = s.trim_start();
    let end = s
        .char_indices()
        .find(|(i, c)| !(c.is_ascii_digit() || (*i == 0 && (*c == '-' || *c == '+'))))
        .map_or(s.len(), |(i, _)| i);
    s[..end].parse().unwrap_or(0)
}

fn leading_float(s: &str) -> f64 {
    let s = s.trim_start();
    let end = s
        .char_indices()
        .find(|(i, c)| !(c.is_ascii_digit() || *c == '.' || (*i == 0 && (*c == '-' || *c == '+'))))
        .map_or(s.len(), |(i, _)| i);
    s[..end].parse().unwrap_or(0.0)
}

fn tone(line: &str, line_no: usize) -> Result<f64, String> {
    let text = line.split('!').next().unwrap_or("");
    if text.contains('.') {
        return Ok(leading_float(text));
    }
    let (n, d) = match text.split_once('/') {
        Some((n, d)) => (leading_int(n), leading_int(d)),
        None => (leading_int(text), 1),
    };
    if n <= 0 || d <= 0 {
        return Err(format!("Line {line_no} of the scale file is not a note: {}", text.trim()));
    }
    Ok(1200.0 * (n as f64 / d as f64).ln() / 2f64.ln())
}

struct KeyMap {
    middle: i32,
    constant_note: i32,
    pitch: f64,
    octave_degrees: i32,
    /// Scale degree for each key, -1 for a key that plays nothing.
    keys: Vec<i32>,
}

impl Default for KeyMap {
    fn default() -> Self {
        Self { middle: 60, constant_note: 60, pitch: 32.0, octave_degrees: 0, keys: Vec::new() }
    }
}

impl KeyMap {
    fn parse(text: &str) -> Result<Self, String> {
        let mut head = Vec::new();
        let mut keys = Vec::new();
        let mut freq = 0.0;
        for (ix, line) in text.lines().enumerate() {
            if line.starts_with('!') {
                continue;
            }
            if head.len() == 7 && keys.len() == head[0] as usize {
                break;
            }
            let line = line.trim_end();
            if line != "x" && (line.is_empty() || !line.chars().all(|c| c == ' ' || c == '.' || c.is_ascii_digit())) {
                return Err(format!("Line {} of the keyboard map is not a number: {line}", ix + 1));
            }
            let v = if line == "x" { -1 } else { leading_int(line) as i32 };
            if head.len() < 7 {
                if head.len() == 5 {
                    freq = leading_float(line);
                }
                head.push(v);
            } else {
                keys.push(v);
            }
        }
        if head.len() < 7 {
            return Err("The keyboard map ends too early.".into());
        }
        if keys.len() != head[0] as usize {
            return Err(format!("The keyboard map says {} keys but holds {}.", head[0], keys.len()));
        }
        if freq <= 0.0 {
            return Err("The keyboard map has no valid reference frequency.".into());
        }
        Ok(Self {
            middle: head[3],
            constant_note: head[4],
            pitch: freq / MIDI_0_FREQ,
            octave_degrees: head[6],
            keys,
        })
    }
}

/// Log2 of each note's frequency relative to MIDI note 0.
fn build(scale: Scale, mut map: KeyMap) -> Result<[f64; NOTES], String> {
    let mut cents = scale.cents;
    let mut count = cents.len() as i32;
    let size = map.keys.len() as i32;

    let mut middle = map.middle;
    if size > 0 {
        while middle > map.constant_note {
            middle -= size;
        }
        while middle + size < map.constant_note {
            middle += size;
        }
    }

    // A map can name degrees past the end of the scale; then the scale is repeated to reach them.
    let turns = map.keys.iter().map(|k| (*k as f64 / count as f64).ceil() as i32).fold(1, i32::max);
    if turns > 1 {
        let one = cents.clone();
        let period = one[one.len() - 1];
        let mut push = period;
        for _ in 1..turns {
            cents.extend(one.iter().map(|c| c + push));
            push += period;
        }
        count *= turns;
        map.octave_degrees *= turns;
        if map.octave_degrees == 0 {
            map.octave_degrees = count;
        }
    }
    if map.octave_degrees > count {
        return Err(format!("The keyboard map needs {} notes but the scale has {count}.", map.octave_degrees));
    }
    // Degrees are kept with 1 added, as in the original library, so that both round alike.
    let degrees: Vec<f64> = cents.iter().map(|c| c / 1200.0 + 1.0).collect();
    let period = degrees[count as usize - 1] - 1.0;
    let log_ref = map.pitch.ln() / 2f64.ln() - 1.0;

    let mut centre = map.constant_note - middle;
    if size > 0 {
        centre = map.keys[centre.rem_euclid(size) as usize];
        if centre == -1 {
            return Err(format!("The keyboard map tunes key {}, but gives that key no note.", map.constant_note));
        }
    }
    let centre_offset = if centre == 0 {
        0.0
    } else {
        let mut shift = 0.0;
        while centre < 0 {
            centre += count;
            shift += period;
        }
        while centre > count {
            centre -= count;
            shift -= period;
        }
        if centre == 0 { -shift } else { degrees[centre as usize - 1] - 1.0 - shift }
    };

    let mut table = [0f64; NOTES];
    for (i, slot) in table.iter_mut().enumerate() {
        let note = i as i32 - 256;
        let from_scale = note - middle;
        let pitch = if note == map.constant_note {
            1.0
        } else {
            let (mut rounds, mut round);
            if size == 0 {
                rounds = (from_scale - 1) / count;
                round = (from_scale - 1) % count;
            } else {
                let key = from_scale.rem_euclid(size);
                let degree = map.keys[key as usize];
                if degree < 0 {
                    *slot = log_ref;
                    continue;
                }
                if map.octave_degrees > 0 && map.octave_degrees != size {
                    rounds = from_scale.div_euclid(size);
                    round = degree - 1;
                    if round < 0 {
                        round = map.octave_degrees - 1;
                        rounds -= 1;
                    }
                } else {
                    let push = key - degree;
                    rounds = (from_scale - push - 1) / count;
                    round = (from_scale - push - 1) % count;
                }
            }
            if round < 0 {
                round += count;
                rounds -= 1;
            }
            degrees[round as usize] + rounds as f64 * period - centre_offset
        };
        *slot = pitch + log_ref;
    }
    Ok(table)
}
