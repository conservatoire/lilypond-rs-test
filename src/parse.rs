// LilyPond music parser for the supported subset.

use crate::types::{Duration, Event, Music, Pitch, Step};

/// Parse failure with byte offset.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParseError {
    pub offset: usize,
    pub message: String,
}

impl std::fmt::Display for ParseError {
    // Human-readable parse error.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "parse error at byte {}: {}", self.offset, self.message)
    }
}

impl std::error::Error for ParseError {}

// Parser state.
struct Parser<'a> {
    bytes: &'a [u8],
    pos: usize,
    relative: bool,
    // Reference pitch for relative octave resolution.
    reference: Option<Pitch>,
    // Last explicit duration, inherited by following events.
    last_duration: Duration,
    // Last chord pitches for q repetition.
    last_chord: Option<Vec<Pitch>>,
}

/// Parse a LilyPond music expression.
///
/// Supported: `\version "..."`, `\relative <pitch> { ... }`, bare
/// `{ ... }`, notes with `is`/`es` accidentals and `'`/`,` octave
/// marks, rests `r`, chords `< ... >`, chord repetition `q`,
/// durations with dots and `*n/m` scaling, ties `~`, bar checks `|`,
/// and `%` line comments. Without `\relative`, octaves are absolute:
/// `c` is the C below middle C, `c'` is middle C.
pub fn parse_music(source: &str) -> Result<Music, ParseError> {
    let mut parser = Parser {
        bytes: source.as_bytes(),
        pos: 0,
        relative: false,
        reference: None,
        last_duration: Duration::new(1, 4),
        last_chord: None,
    };
    parser.parse_top()
}

impl Parser<'_> {
    // Error at current position.
    fn error(&self, message: &str) -> ParseError {
        ParseError {
            offset: self.pos,
            message: message.to_string(),
        }
    }

    // Skip whitespace and line comments.
    fn skip_space(&mut self) {
        loop {
            while self.pos < self.bytes.len() && self.bytes[self.pos].is_ascii_whitespace() {
                self.pos += 1;
            }
            if self.pos < self.bytes.len() && self.bytes[self.pos] == b'%' {
                while self.pos < self.bytes.len() && self.bytes[self.pos] != b'\n' {
                    self.pos += 1;
                }
            } else {
                break;
            }
        }
    }

    // Peek next byte after whitespace.
    fn peek(&mut self) -> Option<u8> {
        self.skip_space();
        self.bytes.get(self.pos).copied()
    }

    // Consume a literal if present.
    fn eat(&mut self, literal: &str) -> bool {
        self.skip_space();
        if self.bytes[self.pos..].starts_with(literal.as_bytes()) {
            self.pos += literal.len();
            true
        } else {
            false
        }
    }

    // Top level: optional \version, then one music expression.
    fn parse_top(&mut self) -> Result<Music, ParseError> {
        if self.eat("\\version") {
            self.skip_space();
            if self.peek() != Some(b'"') {
                return Err(self.error("expected version string"));
            }
            self.pos += 1;
            while self.pos < self.bytes.len() && self.bytes[self.pos] != b'"' {
                self.pos += 1;
            }
            if self.pos >= self.bytes.len() {
                return Err(self.error("unterminated version string"));
            }
            self.pos += 1;
        }
        let music = self.parse_expression()?;
        if self.peek().is_some() {
            return Err(self.error("trailing input"));
        }
        Ok(music)
    }

    // \relative pitch { ... } or { ... } or a bare sequence.
    fn parse_expression(&mut self) -> Result<Music, ParseError> {
        if self.eat("\\relative") {
            let start = self.parse_pitch_name()?;
            self.relative = true;
            self.reference = Some(start);
            if !self.eat("{") {
                return Err(self.error("expected { after \\relative pitch"));
            }
            let music = self.parse_sequence()?;
            if !self.eat("}") {
                return Err(self.error("expected }"));
            }
            return Ok(music);
        }
        if self.eat("{") {
            let music = self.parse_sequence()?;
            if !self.eat("}") {
                return Err(self.error("expected }"));
            }
            return Ok(music);
        }
        self.parse_sequence()
    }

    // Sequence of events until } or end of input.
    fn parse_sequence(&mut self) -> Result<Music, ParseError> {
        let mut events = Vec::new();
        loop {
            match self.peek() {
                None | Some(b'}') => break,
                Some(b'|') => {
                    self.pos += 1;
                    events.push(Event::BarCheck);
                }
                Some(b'<') => events.push(self.parse_chord()?),
                Some(b'q') => {
                    self.pos += 1;
                    let pitches = self
                        .last_chord
                        .clone()
                        .ok_or_else(|| self.error("q without preceding chord"))?;
                    let duration = self.parse_duration()?;
                    let tie = self.eat("~");
                    events.push(Event::Chord {
                        pitches,
                        duration,
                        tie,
                    });
                }
                Some(b'r') => {
                    self.pos += 1;
                    let duration = self.parse_duration()?;
                    events.push(Event::Rest { duration });
                }
                Some(b'a'..=b'g') => {
                    let pitch = self.parse_pitch()?;
                    self.reference = Some(pitch);
                    self.last_chord = None;
                    let duration = self.parse_duration()?;
                    let tie = self.eat("~");
                    events.push(Event::Note {
                        pitch,
                        duration,
                        tie,
                    });
                }
                Some(_) => return Err(self.error("unexpected character")),
            }
        }
        Ok(Music { events })
    }

    // Chord < pitches > duration.
    fn parse_chord(&mut self) -> Result<Event, ParseError> {
        self.pos += 1; // <
        let mut pitches = Vec::new();
        // In relative mode the first chord note is relative to the
        // reference before the chord; later notes are relative to the
        // previous note inside the chord.
        let outer_reference = self.reference;
        loop {
            match self.peek() {
                Some(b'>') => {
                    self.pos += 1;
                    break;
                }
                Some(b'a'..=b'g') => {
                    let pitch = self.parse_pitch()?;
                    pitches.push(pitch);
                    self.reference = Some(pitch);
                }
                _ => return Err(self.error("expected pitch or > in chord")),
            }
        }
        if pitches.is_empty() {
            return Err(self.error("empty chord"));
        }
        // After a chord, the reference is its first note.
        self.reference = if self.relative {
            Some(pitches[0])
        } else {
            outer_reference
        };
        self.last_chord = Some(pitches.clone());
        let duration = self.parse_duration()?;
        let tie = self.eat("~");
        Ok(Event::Chord {
            pitches,
            duration,
            tie,
        })
    }

    // Pitch with relative/absolute octave resolution.
    fn parse_pitch(&mut self) -> Result<Pitch, ParseError> {
        let raw = self.parse_pitch_name()?;
        if !self.relative {
            return Ok(raw);
        }
        let reference = self.reference.unwrap_or(Pitch {
            step: Step::C,
            alter: 0,
            octave: 4,
        });
        // Choose the octave placing the step within a fourth of the
        // reference, then apply explicit octave marks.
        let marks = raw.octave - 3; // marks relative to unmarked octave 3
        let mut best = raw;
        best.octave = reference.octave;
        let mut best_distance = i32::MAX;
        for octave in reference.octave - 1..=reference.octave + 1 {
            let candidate = Pitch { octave, ..raw };
            let distance = (candidate.diatonic() - reference.diatonic()).abs();
            if distance < best_distance {
                best_distance = distance;
                best = candidate;
            }
        }
        best.octave += marks;
        Ok(best)
    }

    // Note name, accidentals, and octave marks; unmarked octave is 3.
    fn parse_pitch_name(&mut self) -> Result<Pitch, ParseError> {
        self.skip_space();
        let step = match self.bytes.get(self.pos) {
            Some(b'c') => Step::C,
            Some(b'd') => Step::D,
            Some(b'e') => Step::E,
            Some(b'f') => Step::F,
            Some(b'g') => Step::G,
            Some(b'a') => Step::A,
            Some(b'b') => Step::B,
            _ => return Err(self.error("expected note name")),
        };
        self.pos += 1;
        let mut alter = 0;
        loop {
            if self.bytes[self.pos..].starts_with(b"isis") {
                alter += 2;
                self.pos += 4;
            } else if self.bytes[self.pos..].starts_with(b"eses") {
                alter -= 2;
                self.pos += 4;
            } else if self.bytes[self.pos..].starts_with(b"is") {
                alter += 1;
                self.pos += 2;
            } else if self.bytes[self.pos..].starts_with(b"es") {
                alter -= 1;
                self.pos += 2;
            } else {
                break;
            }
        }
        let mut octave = 3;
        loop {
            match self.bytes.get(self.pos) {
                Some(b'\'') => {
                    octave += 1;
                    self.pos += 1;
                }
                Some(b',') => {
                    octave -= 1;
                    self.pos += 1;
                }
                _ => break,
            }
        }
        Ok(Pitch {
            step,
            alter,
            octave,
        })
    }

    // Optional duration: number, dots, *n/m scaling; else inherited.
    fn parse_duration(&mut self) -> Result<Duration, ParseError> {
        self.skip_space();
        let start = self.pos;
        let mut value: u32 = 0;
        while let Some(b @ b'0'..=b'9') = self.bytes.get(self.pos) {
            value = value * 10 + u32::from(b - b'0');
            self.pos += 1;
        }
        if self.pos == start {
            return Ok(self.last_duration);
        }
        if value == 0 || !value.is_power_of_two() {
            return Err(self.error("duration must be a power of two"));
        }
        let mut num = 1u32;
        let mut den = value;
        let mut dot_num = 1u32;
        let mut dot_den = value;
        while self.bytes.get(self.pos) == Some(&b'.') {
            self.pos += 1;
            dot_den *= 2;
            num = num * dot_den + dot_num * den;
            den *= dot_den;
            let d = Duration::new(num, den);
            num = d.num;
            den = d.den;
            dot_num = 1;
        }
        if self.bytes.get(self.pos) == Some(&b'*') {
            self.pos += 1;
            let scale_num = self.parse_uint()?;
            let scale_den = if self.bytes.get(self.pos) == Some(&b'/') {
                self.pos += 1;
                self.parse_uint()?
            } else {
                1
            };
            if scale_num == 0 || scale_den == 0 {
                return Err(self.error("duration scaling must be positive"));
            }
            num *= scale_num;
            den *= scale_den;
        }
        let duration = Duration::new(num, den);
        self.last_duration = duration;
        Ok(duration)
    }

    // Unsigned integer for duration scaling.
    fn parse_uint(&mut self) -> Result<u32, ParseError> {
        let start = self.pos;
        let mut value: u32 = 0;
        while let Some(b @ b'0'..=b'9') = self.bytes.get(self.pos) {
            value = value * 10 + u32::from(b - b'0');
            self.pos += 1;
        }
        if self.pos == start {
            return Err(self.error("expected number"));
        }
        Ok(value)
    }
}
