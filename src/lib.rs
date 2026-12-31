//! LilyPond parsing, printing, and conversion.
//!
//! The long-term goal is mutual conversion between LilyPond, ABC, and
//! MusicXML. This crate parses a core subset of LilyPond music
//! notation into a neutral representation, prints it back in
//! canonical absolute-octave form, and converts it to ABC and
//! MusicXML.

mod abc;
mod musicxml;
mod parse;
mod print;
mod types;

pub use abc::print_abc;
pub use musicxml::print_musicxml;
pub use parse::{ParseError, parse_music};
pub use print::print_music;
pub use types::{
    Attachment, ChordNote, ConversionError, Direction, Duration, Event, GraceKind, Mode, Music,
    Pitch, RepeatKind, Step,
};
