//! The Dexide sound engine.
//!
//! A Rust port of the engine of [Dexed](https://github.com/asb2m10/dexed), itself built on Google's
//! music-synthesizer-for-android (msfa). It has no dependencies, no `unsafe` code, no global state,
//! and allocates nothing while it plays.

#![forbid(unsafe_code)]

pub mod control;
pub mod arp;
pub mod chords;
pub mod env;
pub mod fm;
pub mod fx;
pub mod lfo;
pub mod mpe;
pub mod note;
pub mod pitchenv;
pub mod program;
pub mod rate;
pub mod synth;
pub mod tables;
pub mod tuning;

pub use fm::Engine;
pub use program::{Cartridge, Program};
pub use synth::{Event, Host, MonoPriority, NoHost, Synth};
pub use tuning::{LiveTuning, Tuning};

const LG_N: i32 = 6;
/// Samples per block. Envelopes, the LFO and controllers move once per block.
pub const N: usize = 1 << LG_N;
pub const MAX_VOICES: usize = 16;
