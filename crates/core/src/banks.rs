//! The banks that come with the synth, and the folder for the user's own.

use std::{
    fs, io,
    path::{Path, PathBuf},
};

use dexide_engine::{Cartridge, program::LoadResult};

use crate::shared::Bank;

/// The 33 banks that come with Dexed. The SynprezFM banks were compiled by Jean-Marc Desprez.
pub const BUILT_IN: [(&str, &[u8]); 33] = [
    ("Dexed 01", include_bytes!("../../../assets/banks/Dexed_01.syx")),
    ("SynprezFM 01", include_bytes!("../../../assets/banks/SynprezFM_01.syx")),
    ("SynprezFM 02", include_bytes!("../../../assets/banks/SynprezFM_02.syx")),
    ("SynprezFM 03", include_bytes!("../../../assets/banks/SynprezFM_03.syx")),
    ("SynprezFM 04", include_bytes!("../../../assets/banks/SynprezFM_04.syx")),
    ("SynprezFM 05", include_bytes!("../../../assets/banks/SynprezFM_05.syx")),
    ("SynprezFM 06", include_bytes!("../../../assets/banks/SynprezFM_06.syx")),
    ("SynprezFM 07", include_bytes!("../../../assets/banks/SynprezFM_07.syx")),
    ("SynprezFM 08", include_bytes!("../../../assets/banks/SynprezFM_08.syx")),
    ("SynprezFM 09", include_bytes!("../../../assets/banks/SynprezFM_09.syx")),
    ("SynprezFM 10", include_bytes!("../../../assets/banks/SynprezFM_10.syx")),
    ("SynprezFM 11", include_bytes!("../../../assets/banks/SynprezFM_11.syx")),
    ("SynprezFM 12", include_bytes!("../../../assets/banks/SynprezFM_12.syx")),
    ("SynprezFM 13", include_bytes!("../../../assets/banks/SynprezFM_13.syx")),
    ("SynprezFM 14", include_bytes!("../../../assets/banks/SynprezFM_14.syx")),
    ("SynprezFM 15", include_bytes!("../../../assets/banks/SynprezFM_15.syx")),
    ("SynprezFM 16", include_bytes!("../../../assets/banks/SynprezFM_16.syx")),
    ("SynprezFM 17", include_bytes!("../../../assets/banks/SynprezFM_17.syx")),
    ("SynprezFM 18", include_bytes!("../../../assets/banks/SynprezFM_18.syx")),
    ("SynprezFM 19", include_bytes!("../../../assets/banks/SynprezFM_19.syx")),
    ("SynprezFM 20", include_bytes!("../../../assets/banks/SynprezFM_20.syx")),
    ("SynprezFM 21", include_bytes!("../../../assets/banks/SynprezFM_21.syx")),
    ("SynprezFM 22", include_bytes!("../../../assets/banks/SynprezFM_22.syx")),
    ("SynprezFM 23", include_bytes!("../../../assets/banks/SynprezFM_23.syx")),
    ("SynprezFM 24", include_bytes!("../../../assets/banks/SynprezFM_24.syx")),
    ("SynprezFM 25", include_bytes!("../../../assets/banks/SynprezFM_25.syx")),
    ("SynprezFM 26", include_bytes!("../../../assets/banks/SynprezFM_26.syx")),
    ("SynprezFM 27", include_bytes!("../../../assets/banks/SynprezFM_27.syx")),
    ("SynprezFM 28", include_bytes!("../../../assets/banks/SynprezFM_28.syx")),
    ("SynprezFM 29", include_bytes!("../../../assets/banks/SynprezFM_29.syx")),
    ("SynprezFM 30", include_bytes!("../../../assets/banks/SynprezFM_30.syx")),
    ("SynprezFM 31", include_bytes!("../../../assets/banks/SynprezFM_31.syx")),
    ("SynprezFM 32", include_bytes!("../../../assets/banks/SynprezFM_32.syx")),
];

/// The user's data folder, where banks and settings are kept.
pub fn data_dir() -> PathBuf {
    base_dir().join("Dexide")
}

fn base_dir() -> PathBuf {
    let home = || PathBuf::from(std::env::var_os("HOME").unwrap_or_default());
    if cfg!(target_os = "macos") {
        home().join("Library/Application Support")
    } else if cfg!(windows) {
        std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_default()
    } else {
        std::env::var_os("XDG_DATA_HOME")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .unwrap_or_else(|| home().join(".local/share"))
    }
}

pub fn bank_dir() -> PathBuf {
    data_dir().join("Banks")
}

/// Where an installed Dexed keeps its banks, if there is one.
pub fn dexed_bank_dir() -> Option<PathBuf> {
    Some(base_dir().join("DigitalSuburban/Dexed/Cartridges")).filter(|p| p.is_dir())
}

/// All .syx files in a folder and the folders inside it, in alphabetical order.
pub fn list(dir: &Path) -> Vec<PathBuf> {
    fn walk(dir: &Path, depth: usize, out: &mut Vec<PathBuf>) {
        let Ok(entries) = fs::read_dir(dir) else { return };
        for path in entries.flatten().map(|e| e.path()) {
            if path.is_dir() && depth < 6 {
                walk(&path, depth + 1, out);
            } else if path.extension().is_some_and(|e| e.eq_ignore_ascii_case("syx")) && out.len() < 5000 {
                out.push(path);
            }
        }
    }
    let mut out = Vec::new();
    walk(dir, 0, &mut out);
    out.sort_by_key(|p| p.to_string_lossy().to_lowercase());
    out
}

pub fn built_in(ix: usize) -> Bank {
    let (name, data) = BUILT_IN[ix];
    Bank { cartridge: Cartridge::parse(data).0, name: name.into(), path: None }
}

/// Reads a bank. The second value is a warning for the user, if there is anything to warn about.
pub fn open(path: &Path) -> io::Result<(Bank, Option<&'static str>)> {
    let (cartridge, result) = Cartridge::parse(&fs::read(path)?);
    let name = path.file_stem().unwrap_or_default().to_string_lossy().replace('_', " ");
    let warning = match result {
        LoadResult::Ok => None,
        LoadResult::BadChecksum => Some("The checksum of this bank is wrong. Some sounds may be damaged."),
        LoadResult::NotDx7 => Some("This does not look like a DX7 bank. The sounds may be random."),
    };
    Ok((Bank { cartridge, name, path: Some(path.into()) }, warning))
}

/// Writes a bank under a temporary name first, so that a failure cannot damage an existing file.
pub fn save(cartridge: &Cartridge, path: &Path) -> io::Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension("syx.tmp");
    fs::write(&tmp, cartridge.to_sysex())?;
    fs::rename(&tmp, path)
}
