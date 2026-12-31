// LilyPond music parser for the supported subset.

use crate::types::{
    Attachment, ChordNote, Direction, Duration, Event, GraceKind, Mode, Music, Pitch, RepeatKind,
    Step,
};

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

// Octave entry mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum OctaveMode {
    Absolute,
    Relative,
    // Fixed reference octave offset from unmarked octave 3.
    Fixed(i32),
}

// Parser state.
struct Parser<'a> {
    bytes: &'a [u8],
    pos: usize,
    mode: OctaveMode,
    // Reference pitch for relative octave resolution.
    reference: Option<Pitch>,
    // Last explicit duration, inherited by following events.
    last_duration: Duration,
    // Last chord notes for q repetition.
    last_chord: Option<Vec<ChordNote>>,
}

// Named articulations and ornaments accepted after a note.
const ARTICULATIONS: &[&str] = &[
    "accent",
    "arpeggio",
    // ABC-origin ornament names with no LilyPond script; kept as
    // neutral articulation names so canonical printing round-trips.
    "breath",
    "coda",
    "downbow",
    "espressivo",
    "fermata",
    "flageolet",
    "halfopen",
    "harmonic",
    "invertedfermata",
    "heel",
    "lheel",
    "longfermata",
    "ltoe",
    "marcato",
    "mordent",
    "open",
    "portato",
    "prall",
    "pralldown",
    "prallmordent",
    "prallprall",
    "prallup",
    "reverseturn",
    "roll",
    "rheel",
    "rtoe",
    "segno",
    "shortfermata",
    "slide",
    "snap",
    "staccatissimo",
    "staccato",
    "stopped",
    "tenuto",
    "thumb",
    "toe",
    "trill",
    "turn",
    "upbow",
    "upmordent",
    "upprall",
    "varcoda",
    "verylongfermata",
];

// Dynamic marks accepted after a note.
const DYNAMICS: &[&str] = &[
    "ppppp", "pppp", "ppp", "pp", "p", "mp", "mf", "fffff", "ffff", "fff", "ff", "f", "sfz",
    "sffz", "sf", "spp", "sp", "rfz", "fz", "fp", "n",
];

/// Parse a LilyPond music expression.
///
/// Supported: `\version`, absolute/`\relative`/`\fixed`/`\absolute`
/// octave entry, notes with `is`/`es` accidentals (including the
/// contracted `es`/`as`) and octave marks, rests/spacers/multi-measure
/// rests, chords with per-note ties, `q` repetition, durations with
/// dots and repeated `*n/m` scaling, ties, slurs, phrasing slurs,
/// beams, articulations, dynamics, fingerings, bar checks and bar
/// lines, `\clef`, `\key`, `\time`, `\partial`, `\tempo`, `\tuplet`,
/// `\times`, `\repeat` with `\alternative`, grace notes, simultaneous
/// branches, line/page breaks, and line/block comments.
pub fn parse_music(source: &str) -> Result<Music, ParseError> {
    let mut parser = Parser {
        bytes: source.as_bytes(),
        pos: 0,
        mode: OctaveMode::Absolute,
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

    // Skip whitespace and line/block comments.
    fn skip_space(&mut self) {
        loop {
            while self.pos < self.bytes.len() && self.bytes[self.pos].is_ascii_whitespace() {
                self.pos += 1;
            }
            if self.bytes[self.pos..].starts_with(b"%{") {
                // Block comments nest.
                let mut depth = 0usize;
                while self.pos < self.bytes.len() {
                    if self.bytes[self.pos..].starts_with(b"%{") {
                        depth += 1;
                        self.pos += 2;
                    } else if self.bytes[self.pos..].starts_with(b"%}") {
                        depth -= 1;
                        self.pos += 2;
                        if depth == 0 {
                            break;
                        }
                    } else {
                        self.pos += 1;
                    }
                }
            } else if self.pos < self.bytes.len() && self.bytes[self.pos] == b'%' {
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

    // Consume a literal if present after whitespace.
    fn eat(&mut self, literal: &str) -> bool {
        self.skip_space();
        if self.bytes[self.pos..].starts_with(literal.as_bytes()) {
            self.pos += literal.len();
            true
        } else {
            false
        }
    }

    // Consume a backslash command word if present.
    fn eat_command(&mut self, name: &str) -> bool {
        self.skip_space();
        let rest = &self.bytes[self.pos..];
        if rest.starts_with(b"\\")
            && rest[1..].starts_with(name.as_bytes())
            && !rest
                .get(1 + name.len())
                .is_some_and(|b| b.is_ascii_alphabetic())
        {
            self.pos += 1 + name.len();
            true
        } else {
            false
        }
    }

    // Read a backslash command word at the current position.
    fn read_command(&mut self) -> Option<String> {
        self.skip_space();
        if self.bytes.get(self.pos) != Some(&b'\\') {
            return None;
        }
        let start = self.pos + 1;
        let mut end = start;
        while end < self.bytes.len() && self.bytes[end].is_ascii_alphabetic() {
            end += 1;
        }
        if end == start {
            return None;
        }
        let name = String::from_utf8_lossy(&self.bytes[start..end]).into_owned();
        self.pos = end;
        Some(name)
    }

    // Quoted string with backslash escapes.
    fn parse_string(&mut self) -> Result<String, ParseError> {
        self.skip_space();
        if self.bytes.get(self.pos) != Some(&b'"') {
            return Err(self.error("expected string"));
        }
        self.pos += 1;
        let mut out = String::new();
        loop {
            match self.bytes.get(self.pos) {
                None => return Err(self.error("unterminated string")),
                Some(b'"') => {
                    self.pos += 1;
                    return Ok(out);
                }
                Some(b'\\') => {
                    self.pos += 1;
                    match self.bytes.get(self.pos) {
                        Some(b'n') => out.push('\n'),
                        Some(b't') => out.push('\t'),
                        Some(&b) => out.push(b as char),
                        None => return Err(self.error("unterminated string")),
                    }
                    self.pos += 1;
                }
                Some(_) => {
                    // Copy one UTF-8 character.
                    let rest = &self.bytes[self.pos..];
                    let text = std::str::from_utf8(rest)
                        .map_err(|_| self.error("invalid UTF-8 in string"))?;
                    let ch = text.chars().next().unwrap();
                    out.push(ch);
                    self.pos += ch.len_utf8();
                }
            }
        }
    }

    // Bare word of letters, digits, and hyphens.
    fn parse_word(&mut self) -> Result<String, ParseError> {
        self.skip_space();
        let start = self.pos;
        while self.pos < self.bytes.len()
            && (self.bytes[self.pos].is_ascii_alphanumeric() || self.bytes[self.pos] == b'-')
        {
            self.pos += 1;
        }
        if self.pos == start {
            return Err(self.error("expected word"));
        }
        Ok(String::from_utf8_lossy(&self.bytes[start..self.pos]).into_owned())
    }

    // Top level: optional \version, then one music expression.
    fn parse_top(&mut self) -> Result<Music, ParseError> {
        if self.eat_command("version") {
            self.parse_string()?;
        }
        let events = self.parse_expression()?;
        if self.peek().is_some() {
            return Err(self.error("trailing input"));
        }
        Ok(Music { events })
    }

    // One music expression: block, simultaneous, command form, or
    // a single event.
    fn parse_expression(&mut self) -> Result<Vec<Event>, ParseError> {
        match self.peek() {
            Some(b'{') => {
                self.pos += 1;
                let events = self.parse_sequence()?;
                if !self.eat("}") {
                    return Err(self.error("expected }"));
                }
                Ok(events)
            }
            Some(b'<') if self.bytes[self.pos..].starts_with(b"<<") => self.parse_simultaneous(),
            Some(b'\\') => self.parse_command_expression(),
            _ => Ok(vec![self.parse_single_event()?]),
        }
    }

    // Simultaneous branches separated by \\.
    fn parse_simultaneous(&mut self) -> Result<Vec<Event>, ParseError> {
        self.pos += 2; // <<
        let saved_reference = self.reference;
        let saved_duration = self.last_duration;
        let saved_chord = self.last_chord.clone();
        let mut branches = Vec::new();
        loop {
            self.reference = saved_reference;
            self.last_duration = saved_duration;
            self.last_chord = saved_chord.clone();
            branches.push(self.parse_expression()?);
            if self.eat("\\\\") {
                continue;
            }
            if self.eat(">>") {
                break;
            }
            return Err(self.error("expected \\\\ or >> in simultaneous music"));
        }
        self.reference = saved_reference;
        self.last_duration = saved_duration;
        self.last_chord = saved_chord;
        Ok(vec![Event::Simultaneous(branches)])
    }

    // Command forms that produce music.
    fn parse_command_expression(&mut self) -> Result<Vec<Event>, ParseError> {
        let saved_pos = self.pos;
        let name = self
            .read_command()
            .ok_or_else(|| self.error("expected command"))?;
        match name.as_str() {
            "relative" => {
                // No start pitch: first note is absolute, which is
                // equivalent to reference pitch f.
                let start = if matches!(self.peek(), Some(b'a'..=b'g')) {
                    self.parse_pitch_name()?
                } else {
                    Pitch {
                        step: Step::F,
                        alter: 0,
                        octave: 3,
                    }
                };
                let saved_mode = self.mode;
                let saved_reference = self.reference;
                self.mode = OctaveMode::Relative;
                self.reference = Some(start);
                let events = self.parse_expression()?;
                self.mode = saved_mode;
                self.reference = saved_reference;
                Ok(events)
            }
            "fixed" => {
                let start = self.parse_pitch_name()?;
                let saved_mode = self.mode;
                self.mode = OctaveMode::Fixed(start.octave - 3);
                let events = self.parse_expression()?;
                self.mode = saved_mode;
                Ok(events)
            }
            "absolute" => {
                let saved_mode = self.mode;
                self.mode = OctaveMode::Absolute;
                let events = self.parse_expression()?;
                self.mode = saved_mode;
                Ok(events)
            }
            "tuplet" => {
                let num = self.parse_uint()?;
                if !self.eat("/") {
                    return Err(self.error("expected / in \\tuplet ratio"));
                }
                let den = self.parse_uint()?;
                if num == 0 || den == 0 {
                    return Err(self.error("tuplet ratio must be positive"));
                }
                // Optional tuplet span duration is accepted and not
                // retained; grouping follows the music expression.
                let _span = self.try_parse_duration()?;
                let events = self.parse_expression()?;
                Ok(vec![Event::Tuplet { num, den, events }])
            }
            "times" => {
                let scale_num = self.parse_uint()?;
                if !self.eat("/") {
                    return Err(self.error("expected / in \\times fraction"));
                }
                let scale_den = self.parse_uint()?;
                if scale_num == 0 || scale_den == 0 {
                    return Err(self.error("times fraction must be positive"));
                }
                let events = self.parse_expression()?;
                Ok(vec![Event::Tuplet {
                    num: scale_den,
                    den: scale_num,
                    events,
                }])
            }
            "grace" | "acciaccatura" | "appoggiatura" | "slashedGrace" => {
                let kind = match name.as_str() {
                    "grace" => GraceKind::Grace,
                    "acciaccatura" => GraceKind::Acciaccatura,
                    "appoggiatura" => GraceKind::Appoggiatura,
                    _ => GraceKind::SlashedGrace,
                };
                let events = self.parse_expression()?;
                Ok(vec![Event::Grace { kind, events }])
            }
            "repeat" => {
                let kind_word = self.parse_word()?;
                let kind = match kind_word.as_str() {
                    "volta" => RepeatKind::Volta,
                    "unfold" => RepeatKind::Unfold,
                    "percent" => RepeatKind::Percent,
                    "tremolo" => RepeatKind::Tremolo,
                    _ => return Err(self.error("unknown repeat kind")),
                };
                let count = self.parse_uint()?;
                let events = self.parse_expression()?;
                let mut alternatives = Vec::new();
                if self.eat_command("alternative") {
                    // Each alternative starts from the state after the
                    // repeated body.
                    let body_reference = self.reference;
                    let body_duration = self.last_duration;
                    let body_chord = self.last_chord.clone();
                    if !self.eat("{") {
                        return Err(self.error("expected { after \\alternative"));
                    }
                    loop {
                        if self.eat("}") {
                            break;
                        }
                        self.reference = body_reference;
                        self.last_duration = body_duration;
                        self.last_chord = body_chord.clone();
                        alternatives.push(self.parse_expression()?);
                    }
                }
                Ok(vec![Event::Repeat {
                    kind,
                    count,
                    events,
                    alternatives,
                }])
            }
            _ => {
                // Context commands and breaks are single events.
                self.pos = saved_pos;
                Ok(vec![self.parse_single_event()?])
            }
        }
    }

    // Sequence of events until } or end of input.
    fn parse_sequence(&mut self) -> Result<Vec<Event>, ParseError> {
        let mut events = Vec::new();
        loop {
            match self.peek() {
                None | Some(b'}') => break,
                Some(b'{') => events.extend(self.parse_expression()?),
                Some(b'<') if self.bytes[self.pos..].starts_with(b"<<") => {
                    events.extend(self.parse_simultaneous()?);
                }
                Some(b'\\')
                    if self.command_ahead(&[
                        "relative",
                        "fixed",
                        "absolute",
                        "tuplet",
                        "times",
                        "grace",
                        "acciaccatura",
                        "appoggiatura",
                        "slashedGrace",
                        "repeat",
                    ]) =>
                {
                    events.extend(self.parse_command_expression()?);
                }
                _ => events.push(self.parse_single_event()?),
            }
        }
        Ok(events)
    }

    // Whether the next command is one of the given names.
    fn command_ahead(&mut self, names: &[&str]) -> bool {
        self.skip_space();
        let rest = &self.bytes[self.pos..];
        names.iter().any(|name| {
            rest.starts_with(b"\\")
                && rest[1..].starts_with(name.as_bytes())
                && !rest
                    .get(1 + name.len())
                    .is_some_and(|b| b.is_ascii_alphabetic())
        })
    }

    // One event: note, chord, rest, bar check, or context command.
    fn parse_single_event(&mut self) -> Result<Event, ParseError> {
        match self.peek() {
            Some(b'|') => {
                self.pos += 1;
                Ok(Event::BarCheck)
            }
            Some(b'<') => self.parse_chord(),
            Some(b'q') => {
                self.pos += 1;
                let notes = self
                    .last_chord
                    .clone()
                    .ok_or_else(|| self.error("q without preceding chord"))?;
                let duration = self.parse_duration()?;
                let (tie, attachments) = self.parse_attachments()?;
                Ok(Event::Chord {
                    notes,
                    duration,
                    tie,
                    attachments,
                })
            }
            Some(b'r') | Some(b's') | Some(b'R') => {
                let kind = self.bytes[self.pos];
                self.pos += 1;
                let duration = self.parse_duration()?;
                let (tie, attachments) = self.parse_attachments()?;
                if tie {
                    return Err(self.error("tie on rest"));
                }
                Ok(match kind {
                    b'r' => Event::Rest {
                        duration,
                        attachments,
                    },
                    b's' => Event::Spacer {
                        duration,
                        attachments,
                    },
                    _ => Event::MultiMeasureRest {
                        duration,
                        attachments,
                    },
                })
            }
            Some(b'a'..=b'g') => {
                let pitch = self.parse_pitch()?;
                self.reference = Some(pitch);
                self.last_chord = None;
                let duration = self.parse_duration()?;
                let (tie, attachments) = self.parse_attachments()?;
                Ok(Event::Note {
                    pitch,
                    duration,
                    tie,
                    attachments,
                })
            }
            Some(b'\\') => self.parse_context_command(),
            _ => Err(self.error("unexpected character")),
        }
    }

    // Context commands producing one event.
    fn parse_context_command(&mut self) -> Result<Event, ParseError> {
        let name = self
            .read_command()
            .ok_or_else(|| self.error("expected command"))?;
        match name.as_str() {
            "clef" => {
                let clef = if self.peek() == Some(b'"') {
                    self.parse_string()?
                } else {
                    self.parse_word()?
                };
                Ok(Event::Clef(clef))
            }
            "key" => {
                let pitch = self.parse_pitch_name()?;
                let mode_name = self
                    .read_command()
                    .ok_or_else(|| self.error("expected mode after \\key pitch"))?;
                let mode = match mode_name.as_str() {
                    "major" => Mode::Major,
                    "minor" => Mode::Minor,
                    "ionian" => Mode::Ionian,
                    "dorian" => Mode::Dorian,
                    "phrygian" => Mode::Phrygian,
                    "lydian" => Mode::Lydian,
                    "mixolydian" => Mode::Mixolydian,
                    "aeolian" => Mode::Aeolian,
                    "locrian" => Mode::Locrian,
                    _ => return Err(self.error("unknown key mode")),
                };
                Ok(Event::Key { pitch, mode })
            }
            "time" => {
                let num = self.parse_uint()?;
                if !self.eat("/") {
                    return Err(self.error("expected / in \\time"));
                }
                let den = self.parse_uint()?;
                if num == 0 || den == 0 {
                    return Err(self.error("time signature must be positive"));
                }
                Ok(Event::Time { num, den })
            }
            "partial" => {
                let duration = self
                    .try_parse_duration()?
                    .ok_or_else(|| self.error("expected duration after \\partial"))?;
                Ok(Event::Partial(duration))
            }
            "tempo" => self.parse_tempo(),
            "bar" => Ok(Event::BarLine(self.parse_string()?)),
            "ottava" => {
                // \ottava #n, n in octaves, 0 ends the shift.
                if !self.eat("#") {
                    return Err(self.error("expected # after \\ottava"));
                }
                let sign = if self.eat("-") { -1 } else { 1 };
                Ok(Event::Ottava(sign * self.parse_uint()? as i32))
            }
            "break" => Ok(Event::LineBreak),
            "pageBreak" => Ok(Event::PageBreak),
            _ => Err(self.error("unsupported command")),
        }
    }

    // Tempo: optional text, optional duration = bpm.
    fn parse_tempo(&mut self) -> Result<Event, ParseError> {
        let text = if self.peek() == Some(b'"') {
            Some(self.parse_string()?)
        } else {
            None
        };
        let duration = self.try_parse_duration()?;
        let bpm = if duration.is_some() {
            if !self.eat("=") {
                return Err(self.error("expected = in \\tempo"));
            }
            Some(self.parse_uint()?)
        } else {
            None
        };
        if text.is_none() && duration.is_none() {
            return Err(self.error("expected text or duration after \\tempo"));
        }
        Ok(Event::Tempo {
            text,
            duration,
            bpm,
        })
    }

    // Chord < pitches > duration, per-note ties inside.
    fn parse_chord(&mut self) -> Result<Event, ParseError> {
        self.pos += 1; // <
        let mut notes = Vec::new();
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
                    self.reference = Some(pitch);
                    let tie = self.eat("~");
                    notes.push(ChordNote { pitch, tie });
                }
                _ => return Err(self.error("expected pitch or > in chord")),
            }
        }
        if notes.is_empty() {
            return Err(self.error("empty chord"));
        }
        // After a chord, the reference is its first note.
        self.reference = if self.mode == OctaveMode::Relative {
            Some(notes[0].pitch)
        } else {
            outer_reference
        };
        self.last_chord = Some(notes.clone());
        let duration = self.parse_duration()?;
        let (tie, attachments) = self.parse_attachments()?;
        Ok(Event::Chord {
            notes,
            duration,
            tie,
            attachments,
        })
    }

    // Postfix tie, slurs, beams, articulations, dynamics, fingerings.
    fn parse_attachments(&mut self) -> Result<(bool, Vec<Attachment>), ParseError> {
        let mut tie = false;
        let mut attachments = Vec::new();
        loop {
            self.skip_space();
            let rest = &self.bytes[self.pos..];
            if rest.starts_with(b"~") {
                tie = true;
                self.pos += 1;
            } else if rest.starts_with(b"\\(") {
                attachments.push(Attachment::PhrasingSlurStart);
                self.pos += 2;
            } else if rest.starts_with(b"\\)") {
                attachments.push(Attachment::PhrasingSlurEnd);
                self.pos += 2;
            } else if rest.starts_with(b"\\<") {
                attachments.push(Attachment::CrescendoStart);
                self.pos += 2;
            } else if rest.starts_with(b"\\>") {
                attachments.push(Attachment::DecrescendoStart);
                self.pos += 2;
            } else if rest.starts_with(b"\\!") {
                attachments.push(Attachment::HairpinEnd);
                self.pos += 2;
            } else if rest.starts_with(b"(") {
                attachments.push(Attachment::SlurStart);
                self.pos += 1;
            } else if rest.starts_with(b")") {
                attachments.push(Attachment::SlurEnd);
                self.pos += 1;
            } else if rest.starts_with(b"[") {
                attachments.push(Attachment::BeamStart);
                self.pos += 1;
            } else if rest.starts_with(b"]") {
                attachments.push(Attachment::BeamEnd);
                self.pos += 1;
            } else if rest.starts_with(b"-") || rest.starts_with(b"^") || rest.starts_with(b"_") {
                let direction = match rest[0] {
                    b'^' => Direction::Up,
                    b'_' => Direction::Down,
                    _ => Direction::Neutral,
                };
                self.pos += 1;
                attachments.push(self.parse_script(direction)?);
            } else if rest.starts_with(b"\\") && rest.get(1).is_some_and(|b| b.is_ascii_digit()) {
                // String number \1 .. \6, kept as fingering.
                attachments.push(Attachment::Fingering(rest[1] - b'0'));
                self.pos += 2;
            } else if rest.starts_with(b"\\") {
                // Bare named articulation or dynamic; stop at any
                // other command so sequence parsing can handle it.
                let saved = self.pos;
                match self.read_command() {
                    Some(name) if name == "startTrillSpan" => {
                        attachments.push(Attachment::TrillStart);
                    }
                    Some(name) if name == "stopTrillSpan" => {
                        attachments.push(Attachment::TrillEnd);
                    }
                    Some(name) if name == "sustainOn" => {
                        attachments.push(Attachment::PedalStart);
                    }
                    Some(name) if name == "sustainOff" => {
                        attachments.push(Attachment::PedalEnd);
                    }
                    // Literal span forms from MusicXML dashes
                    // and bracket directions.
                    Some(name)
                        if matches!(
                            name.as_str(),
                            "dashesStart" | "dashesEnd" | "bracketStart" | "bracketEnd"
                        ) =>
                    {
                        attachments.push(self.parse_span(&name)?);
                    }
                    Some(name) if ARTICULATIONS.contains(&name.as_str()) => {
                        attachments.push(Attachment::Articulation {
                            name,
                            direction: Direction::Neutral,
                        });
                    }
                    Some(name) if DYNAMICS.contains(&name.as_str()) => {
                        attachments.push(Attachment::Dynamic(name));
                    }
                    _ => {
                        self.pos = saved;
                        break;
                    }
                }
            } else {
                break;
            }
        }
        Ok((tie, attachments))
    }

    // Span suffix: optional #number, optional quoted line-end.
    fn parse_span(&mut self, name: &str) -> Result<Attachment, ParseError> {
        let number = if self.bytes.get(self.pos) == Some(&b'#') {
            self.pos += 1;
            Some(self.parse_uint()?)
        } else {
            None
        };
        let line_end = if self.bytes.get(self.pos) == Some(&b'"') {
            Some(self.parse_string()?)
        } else {
            None
        };
        Ok(match name {
            "dashesStart" => Attachment::DashesStart { number },
            "dashesEnd" => Attachment::DashesEnd { number },
            "bracketStart" => Attachment::BracketStart { number, line_end },
            _ => Attachment::BracketEnd { number, line_end },
        })
    }

    // Script after -, ^, or _: articulation symbol/name, fingering,
    // or quoted text.
    fn parse_script(&mut self, direction: Direction) -> Result<Attachment, ParseError> {
        match self.bytes.get(self.pos) {
            Some(b'.') => self.articulation("staccato", direction),
            Some(b'>') => self.articulation("accent", direction),
            Some(b'-') => self.articulation("tenuto", direction),
            Some(b'^') => self.articulation("marcato", direction),
            Some(b'_') => self.articulation("portato", direction),
            Some(b'+') => self.articulation("stopped", direction),
            Some(b'|') => self.articulation("staccatissimo", direction),
            Some(&b) if b.is_ascii_digit() => {
                self.pos += 1;
                Ok(Attachment::Fingering(b - b'0'))
            }
            Some(b'"') => Ok(Attachment::Text {
                direction,
                text: self.parse_string()?,
            }),
            Some(b'\\') => {
                let name = self
                    .read_command()
                    .ok_or_else(|| self.error("expected articulation name"))?;
                if ARTICULATIONS.contains(&name.as_str()) {
                    Ok(Attachment::Articulation { name, direction })
                } else if DYNAMICS.contains(&name.as_str()) {
                    Ok(Attachment::Dynamic(name))
                } else {
                    Err(self.error("unknown articulation"))
                }
            }
            _ => Err(self.error("expected articulation after direction")),
        }
    }

    // Consume one articulation symbol character.
    fn articulation(&mut self, name: &str, direction: Direction) -> Result<Attachment, ParseError> {
        self.pos += 1;
        Ok(Attachment::Articulation {
            name: name.to_string(),
            direction,
        })
    }

    // Pitch with octave-mode resolution.
    fn parse_pitch(&mut self) -> Result<Pitch, ParseError> {
        let raw = self.parse_pitch_name()?;
        match self.mode {
            OctaveMode::Absolute => Ok(raw),
            OctaveMode::Fixed(offset) => Ok(Pitch {
                octave: raw.octave + offset,
                ..raw
            }),
            OctaveMode::Relative => {
                let reference = self.reference.unwrap_or(Pitch {
                    step: Step::F,
                    alter: 0,
                    octave: 3,
                });
                // Choose the octave placing the step within a fourth
                // of the reference, then apply explicit octave marks.
                let marks = raw.octave - 3;
                let mut best = raw;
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
        }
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
        let mut alter: i32 = 0;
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
            } else if matches!(step, Step::E | Step::A) && self.bytes.get(self.pos) == Some(&b's') {
                // Contracted es/as (also ases/eses via the es branch
                // after the first contraction).
                alter -= 1;
                self.pos += 1;
            } else {
                break;
            }
            if alter.abs() > 2 {
                return Err(self.error("alteration beyond double sharp/flat"));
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

    // Optional duration; inherited when omitted. Scaling factors are
    // part of the duration and are inherited with it.
    fn parse_duration(&mut self) -> Result<Duration, ParseError> {
        match self.try_parse_duration()? {
            Some(duration) => {
                self.last_duration = duration;
                Ok(duration)
            }
            None => Ok(self.last_duration),
        }
    }

    // Explicit duration if present: reciprocal number or \breve,
    // \longa, \maxima, dots, and repeated *n/m scaling.
    fn try_parse_duration(&mut self) -> Result<Option<Duration>, ParseError> {
        self.skip_space();
        let mut duration = if self.eat_command("breve") {
            Duration::new(2, 1)
        } else if self.eat_command("longa") {
            Duration::new(4, 1)
        } else if self.eat_command("maxima") {
            Duration::new(8, 1)
        } else if self.bytes.get(self.pos).is_some_and(|b| b.is_ascii_digit()) {
            let value = self.parse_uint()?;
            if value == 0 || !value.is_power_of_two() {
                return Err(self.error("duration must be a power of two"));
            }
            Duration::new(1, value)
        } else {
            return Ok(None);
        };
        // Dots add half the previous dot value each time.
        let mut dot = duration;
        while self.bytes.get(self.pos) == Some(&b'.') {
            self.pos += 1;
            dot = dot
                .scaled(1, 2)
                .ok_or_else(|| self.error("duration overflow"))?;
            duration =
                add_duration(duration, dot).ok_or_else(|| self.error("duration overflow"))?;
        }
        // Scaling factors may be combined: *2*3/2.
        while self.bytes.get(self.pos) == Some(&b'*') {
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
            duration = duration
                .scaled(scale_num, scale_den)
                .ok_or_else(|| self.error("duration overflow"))?;
        }
        Ok(Some(duration))
    }

    // Unsigned integer.
    fn parse_uint(&mut self) -> Result<u32, ParseError> {
        self.skip_space();
        let start = self.pos;
        let mut value: u32 = 0;
        while let Some(b @ b'0'..=b'9') = self.bytes.get(self.pos) {
            value = value
                .checked_mul(10)
                .and_then(|v| v.checked_add(u32::from(b - b'0')))
                .ok_or_else(|| self.error("number overflow"))?;
            self.pos += 1;
        }
        if self.pos == start {
            return Err(self.error("expected number"));
        }
        Ok(value)
    }
}

// Sum of two durations, checked.
fn add_duration(a: Duration, b: Duration) -> Option<Duration> {
    let num = a
        .num
        .checked_mul(b.den)?
        .checked_add(b.num.checked_mul(a.den)?)?;
    let den = a.den.checked_mul(b.den)?;
    Some(Duration::new(num, den))
}
