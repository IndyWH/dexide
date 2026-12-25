//! What a project remembers, and the settings that hold for every project. Both are JSON.

use std::{collections::BTreeMap, fs, path::PathBuf, sync::atomic::Ordering::*};

use dexide_engine::{Cartridge, Program, program::SYSEX_SIZE};
use serde::{Deserialize, Serialize};

use crate::{
    banks,
    params::{find, params},
    shared::{Bank, Shared},
};

const VERSION: u32 = 1;

/// The first two fields must be there, so that damaged data is not taken for an empty state.
#[derive(Serialize, Deserialize)]
struct State {
    version: u32,
    params: BTreeMap<String, f32>,
    /// The voice in DX7 bytes, in hexadecimal. It holds the name and any out-of-range bytes.
    #[serde(default)]
    voice: String,
    #[serde(default)]
    slot: usize,
    #[serde(default)]
    bank_name: String,
    #[serde(default)]
    bank_path: Option<PathBuf>,
    /// The bank as a sysex dump, in hexadecimal.
    #[serde(default)]
    bank: String,
    #[serde(default)]
    scl: Option<String>,
    #[serde(default)]
    kbm: Option<String>,
    /// Controller number to parameter id.
    #[serde(default)]
    controllers: BTreeMap<u8, String>,
}

fn to_hex(data: &[u8]) -> String {
    data.iter().map(|b| format!("{b:02x}")).collect()
}

fn from_hex(s: &str) -> Option<Vec<u8>> {
    let b = s.as_bytes();
    if b.len() % 2 != 0 {
        return None;
    }
    b.chunks(2).map(|c| u8::from_str_radix(std::str::from_utf8(c).ok()?, 16).ok()).collect()
}

impl Shared {
    /// Everything a project needs to sound the same again.
    pub fn save_state(&self) -> Vec<u8> {
        let bank = self.bank().clone();
        let tuning = self.tuning();
        let state = State {
            version: VERSION,
            params: params().iter().enumerate().map(|(i, p)| (p.id.clone(), self.value(i))).collect(),
            voice: to_hex(&self.program().0),
            slot: self.slot(),
            bank_name: bank.name,
            bank_path: bank.path,
            bank: to_hex(&bank.cartridge.to_sysex()),
            scl: tuning.scl,
            kbm: tuning.kbm,
            controllers: (0..128)
                .filter_map(|cc| self.mapped_param(cc).map(|p| (cc, params()[p].id.clone())))
                .collect(),
        };
        serde_json::to_vec(&state).unwrap_or_default()
    }

    /// Puts a saved state back. Nothing changes if the data cannot be read.
    pub fn load_state(&self, data: &[u8]) -> Result<(), String> {
        let state: State = serde_json::from_slice(data).map_err(|e| e.to_string())?;
        if state.version > VERSION {
            return Err("This was saved by a newer version.".into());
        }
        if let Some(sysex) = from_hex(&state.bank).filter(|b| b.len() == SYSEX_SIZE) {
            self.load_bank(Bank {
                cartridge: Cartridge::parse(&sysex).0,
                name: state.bank_name,
                path: state.bank_path.filter(|p| p.is_file()),
            });
        }
        self.set_slot(state.slot);
        // Parameters this state does not know about go to their defaults.
        for (i, p) in params().iter().enumerate() {
            self.store(i, state.params.get(&p.id).map_or(p.default, |v| p.snap(*v)));
        }
        if let Some(voice) = from_hex(&state.voice).and_then(|v| v.try_into().ok()) {
            self.store_program(&Program(voice));
        }
        self.program_loaded.store(true, Release);
        self.refresh_audio();
        self.rescan.store(true, Release);
        self.clear_cc_map();
        for (cc, id) in &state.controllers {
            if *cc < 128 {
                self.map_cc(*cc, find(id));
            }
        }
        self.set_tuning(state.scl, state.kbm)
    }
}

/// Settings that belong to the user, not to a project.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Settings {
    /// Size of the desktop window, 1 being 1200 by 848.
    pub zoom: f32,
    pub plugin_zoom: f32,
    pub normalize_velocity: bool,
    pub send_edits: bool,
    /// 0..15.
    pub sysex_channel: u8,
    pub audio_output: Option<String>,
    pub buffer_size: Option<u32>,
    /// None until the user makes a choice: then every keyboard is listened to.
    pub midi_inputs: Option<Vec<String>>,
    pub midi_output: Option<String>,
    /// Octave of the computer keyboard's lower row.
    pub keyboard_octave: i32,
    pub keyboard_velocity: u8,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            zoom: 1.0,
            plugin_zoom: 1.0,
            normalize_velocity: false,
            send_edits: false,
            sysex_channel: 0,
            audio_output: None,
            buffer_size: None,
            midi_inputs: None,
            midi_output: None,
            keyboard_octave: 3,
            keyboard_velocity: 100,
        }
    }
}

impl Settings {
    fn path() -> PathBuf {
        banks::data_dir().join("settings.json")
    }

    pub fn load() -> Self {
        fs::read(Self::path()).ok().and_then(|d| serde_json::from_slice(&d).ok()).unwrap_or_default()
    }

    pub fn save(&self) -> std::io::Result<()> {
        fs::create_dir_all(banks::data_dir())?;
        fs::write(Self::path(), serde_json::to_vec_pretty(self)?)
    }

    pub fn listens_to(&self, input: &str) -> bool {
        self.midi_inputs.as_ref().is_none_or(|v| v.iter().any(|n| n == input))
    }

    pub fn apply(&self, shared: &Shared) {
        shared.normalize_velocity.store(self.normalize_velocity, Relaxed);
        shared.send_edits.store(self.send_edits, Relaxed);
        shared.sysex_channel.store(self.sysex_channel & 15, Relaxed);
    }
}
