//! LilyPond parsing, printing, and conversion.
//!
//! The long-term goal is mutual conversion between LilyPond, ABC, and
//! MusicXML. This crate parses a core subset of LilyPond music
//! notation into a neutral representation, prints it back in
//! canonical absolute-octave form, and converts it to and from ABC and
//! MusicXML.

mod abc;
mod abc_parse;
mod musicxml;
mod musicxml_parse;
mod parse;
mod print;
mod sequence;
mod types;

pub use abc::print_abc;
pub use abc_parse::parse_abc;
pub use musicxml::print_musicxml;
pub use musicxml_parse::parse_musicxml;
pub use parse::{ParseError, parse_music};
pub use print::print_music;
pub use types::{
    Attachment, ChordNote, ConversionError, Direction, Duration, Event, GraceKind, Mode, Music,
    Pitch, RepeatKind, Step,
};
