//! A client for MTS-ESP, ODDSound's system for tuning several synths together.
//!
//! The library is looked for on the machine and used if it is there. Without it nothing happens.
//! Ported from ODDSound's `libMTSClient.cpp` (0BSD).

#![allow(unsafe_code)]

use std::{ffi::c_char, sync::OnceLock};

use dexide_engine::LiveTuning;
use libloading::Library;

const PATHS: &[&str] = if cfg!(target_os = "macos") {
    &["/Library/Application Support/MTS-ESP/libMTS.dylib"]
} else if cfg!(windows) {
    &["C:\\Program Files\\Common Files\\MTS-ESP\\LIBMTS.dll"]
} else {
    &["/usr/local/lib/libMTS.so"]
};

type Filter = unsafe extern "C" fn(c_char, c_char) -> bool;

struct Api {
    register: unsafe extern "C" fn(),
    deregister: unsafe extern "C" fn(),
    has_master: unsafe extern "C" fn() -> bool,
    filter: Option<Filter>,
    filter_multi: Option<Filter>,
    uses_multi: Option<unsafe extern "C" fn(c_char) -> bool>,
    table: *const f64,
    multi: [*const f64; 16],
    _lib: Library,
}

// SAFETY: the function pointers are plain C functions meant to be called from audio threads, and
// the tables are shared memory that lives as long as the library, which is never unloaded.
unsafe impl Send for Api {}
unsafe impl Sync for Api {}

fn api() -> Option<&'static Api> {
    static API: OnceLock<Option<Api>> = OnceLock::new();
    API.get_or_init(|| PATHS.iter().find_map(|p| load(p))).as_ref()
}

fn load(path: &str) -> Option<Api> {
    // SAFETY: this is ODDSound's published interface; names and signatures are from its header.
    unsafe {
        let lib = Library::new(path).ok()?;
        let table: unsafe extern "C" fn() -> *const f64 = *lib.get(b"MTS_GetTuningTable\0").ok()?;
        let multi: Option<unsafe extern "C" fn(c_char) -> *const f64> =
            lib.get(b"MTS_GetMultiChannelTuningTable\0").ok().map(|s| *s);
        let table = table();
        if table.is_null() {
            return None;
        }
        Some(Api {
            register: *lib.get(b"MTS_RegisterClient\0").ok()?,
            deregister: *lib.get(b"MTS_DeregisterClient\0").ok()?,
            has_master: *lib.get(b"MTS_HasMaster\0").ok()?,
            filter: lib.get(b"MTS_ShouldFilterNote\0").ok().map(|s| *s),
            filter_multi: lib.get(b"MTS_ShouldFilterNoteMultiChannel\0").ok().map(|s| *s),
            uses_multi: lib.get(b"MTS_UseMultiChannelTuning\0").ok().map(|s| *s),
            table,
            multi: std::array::from_fn(|i| multi.map_or(std::ptr::null(), |f| f(i as c_char))),
            _lib: lib,
        })
    }
}

pub struct MtsClient(&'static Api);

impl MtsClient {
    /// None if MTS-ESP is not installed.
    pub fn new() -> Option<Self> {
        let api = api()?;
        // SAFETY: see `load`.
        unsafe { (api.register)() };
        Some(Self(api))
    }

    fn multi_table(&self, channel: i8) -> Option<*const f64> {
        let ch = usize::try_from(channel).ok().filter(|c| *c < 16)?;
        let table = self.0.multi[ch];
        // SAFETY: see `load`.
        (!table.is_null() && unsafe { (self.0.uses_multi?)(channel as c_char) }).then_some(table)
    }
}

impl Drop for MtsClient {
    fn drop(&mut self) {
        // SAFETY: see `load`.
        unsafe { (self.0.deregister)() };
    }
}

impl LiveTuning for MtsClient {
    fn online(&self) -> bool {
        // SAFETY: see `load`.
        unsafe { (self.0.has_master)() }
    }

    fn frequency(&mut self, note: u8, channel: i8) -> f64 {
        let table = self.multi_table(channel).unwrap_or(self.0.table);
        // SAFETY: the tables hold 128 values and may be written by the tuning source at any time.
        unsafe { table.add(note as usize & 127).read_volatile() }
    }

    fn is_filtered(&mut self, note: u8, channel: i8) -> bool {
        let f = if self.multi_table(channel).is_some() { self.0.filter_multi } else { self.0.filter };
        // SAFETY: see `load`.
        f.is_some_and(|f| unsafe { f((note & 127) as c_char, channel as c_char) })
    }
}
