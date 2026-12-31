//! LilyPond parsing and printing.
//!
//! The long-term goal is mutual conversion between LilyPond, ABC, and
//! MusicXML. This crate currently covers a core subset of LilyPond
//! music notation: pitches, accidentals, octave marks, durations,
//! rests, chords, chord repetition, and absolute/relative octave mode.

mod parse;
mod print;
mod types;

pub use parse::{ParseError, parse_music};
pub use print::print_music;
pub use types::{Duration, Event, Music, Pitch, Step};
