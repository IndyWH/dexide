//! What the Dexide plugin and the desktop app have in common, apart from the window.

#![deny(unsafe_code)]

pub mod arp;
pub mod audio;
pub mod banks;
pub mod chords;
mod denormals;
mod mts;
pub mod params;
pub mod shared;
pub mod state;

pub use audio::{AudioCore, Transport};
pub use dexide_engine as engine;
pub use shared::{Bank, Command, HostEvent, Shared};
pub use state::Settings;
