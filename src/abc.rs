// ABC notation output from the neutral representation.
//
// Mapping: unit length L:1/4, middle C is `C`, lowercase is the
// octave above, accidentals ^ _ = (doubled for double), chords
// [CEG], rests z, spacer rests x, multi-measure rests Z, ties -,
// slurs ( ), tuplets (p:q:r, grace notes { }, acciaccatura {/ },
// inline fields [K:...] [M:...] [Q:...]. Unsupported events are an
// error rather than silently dropped.

use std::collections::HashMap;

use crate::types::{
    Attachment, ConversionError, Direction, Duration, Event, GraceKind, Mode, Music, Pitch,
    RepeatKind, Step,
};

// ABC output state.
struct Abc {
    out: String,
    // Alter currently in force per (step, octave) within the bar.
    bar_alters: HashMap<(Step, i32), i32>,
    // Key signature alters per step.
    key_alters: HashMap<Step, i32>,
}

impl Abc {
    // Error helper.
    fn error(message: &str) -> ConversionError {
        ConversionError {
            message: message.to_string(),
        }
    }

    // Pitch in ABC form, with accidental when it differs from the
    // alter in force (key signature plus earlier in the bar).
    fn pitch(&mut self, pitch: Pitch) -> Result<String, ConversionError> {
        if pitch.alter.abs() > 2 {
            return Err(Self::error("alteration beyond double sharp/flat"));
        }
        let mut out = String::new();
        let in_force = self
            .bar_alters
            .get(&(pitch.step, pitch.octave))
            .copied()
            .unwrap_or_else(|| self.key_alters.get(&pitch.step).copied().unwrap_or(0));
        if pitch.alter != in_force {
            out.push_str(match pitch.alter {
                2 => "^^",
                1 => "^",
                0 => "=",
                -1 => "_",
                _ => "__",
            });
            self.bar_alters
                .insert((pitch.step, pitch.octave), pitch.alter);
        }
        // C4..B4 uppercase, C5..B5 lowercase, marks beyond.
        match pitch.octave {
            4 => out.push(pitch.step.upper_name()),
            5 => out.push(pitch.step.name()),
            octave if octave > 5 => {
                out.push(pitch.step.name());
                out.extend(std::iter::repeat_n('\'', (octave - 5) as usize));
            }
            octave => {
                out.push(pitch.step.upper_name());
                out.extend(std::iter::repeat_n(',', (4 - octave) as usize));
            }
        }
        Ok(out)
    }

    // Duration suffix relative to unit length 1/4.
    fn duration(duration: Duration) -> String {
        // Ratio to a quarter note, reduced.
        let ratio = Duration::new(duration.num * 4, duration.den);
        match (ratio.num, ratio.den) {
            (1, 1) => String::new(),
            (num, 1) => format!("{num}"),
            (1, den) => format!("/{den}"),
            (num, den) => format!("{num}/{den}"),
        }
    }

    // Decorations that precede a note in ABC.
    fn decorations(attachments: &[Attachment]) -> Result<String, ConversionError> {
        let mut out = String::new();
        for attachment in attachments {
            match attachment {
                Attachment::Articulation { name, .. } => {
                    out.push_str(match name.as_str() {
                        "staccato" => ".",
                        "fermata" => "H",
                        "accent" => "L",
                        "mordent" => "M",
                        "coda" => "O",
                        "prall" => "P",
                        "segno" => "S",
                        "trill" => "T",
                        "upbow" => "u",
                        "downbow" => "v",
                        "roll" => "~",
                        // Long decoration names where ABC has no
                        // shorthand letter.
                        "turn" => "!turn!",
                        "slide" => "!slide!",
                        "tenuto" => "!tenuto!",
                        "staccatissimo" => "!wedge!",
                        "reverseturn" => "!invertedturn!",
                        "invertedfermata" => "!invertedfermata!",
                        "open" => "!open!",
                        "stopped" => "!+!",
                        "snap" => "!snap!",
                        "arpeggio" => "!arpeggio!",
                        "thumb" => "!thumb!",
                        "breath" => "!breath!",
                        _ => {
                            return Err(Self::error(&format!(
                                "articulation {name} has no ABC mapping"
                            )));
                        }
                    });
                }
                Attachment::Dynamic(name) => {
                    // Only dynamics ABC decoration names cover.
                    match name.as_str() {
                        "ppppp" | "pppp" | "ppp" | "pp" | "p" | "mp" | "mf" | "f" | "ff"
                        | "fff" | "ffff" | "fffff" | "sfz" | "sffz" | "sf" | "spp" | "sp"
                        | "rfz" | "fz" | "fp" => out.push_str(&format!("!{name}!")),
                        _ => {
                            return Err(Self::error(&format!("dynamic {name} has no ABC mapping")));
                        }
                    }
                }
                Attachment::PedalStart | Attachment::PedalEnd => {
                    return Err(Self::error("pedal has no ABC mapping"));
                }
                Attachment::DashesStart { .. }
                | Attachment::DashesEnd { .. }
                | Attachment::BracketStart { .. }
                | Attachment::BracketEnd { .. } => {
                    return Err(Self::error("dashes/bracket span has no ABC mapping"));
                }
                Attachment::TrillStart => out.push_str("!trill(!"),
                Attachment::TrillEnd => out.push_str("!trill)!"),
                Attachment::CrescendoStart => out.push_str("!<(!"),
                Attachment::DecrescendoStart => out.push_str("!>(!"),
                Attachment::HairpinEnd => out.push_str("!<)!"),
                Attachment::Text { direction, text } => {
                    let mark = match direction {
                        Direction::Up => "^",
                        Direction::Down => "_",
                        Direction::Neutral => "",
                    };
                    out.push_str(&format!("\"{mark}{}\"", text.replace('"', "'")));
                }
                // Slurs, phrasing slurs, beams, fingerings are
                // handled by the caller or have no ABC form here.
                Attachment::Fingering(digit) => {
                    out.push_str(&format!("!{digit}!"));
                }
                _ => {}
            }
        }
        Ok(out)
    }

    // Slur/phrasing-slur starts before a note; beams are spacing in
    // ABC and are not emitted.
    fn slur_starts(attachments: &[Attachment]) -> String {
        let mut out = String::new();
        for attachment in attachments {
            if matches!(
                attachment,
                Attachment::SlurStart | Attachment::PhrasingSlurStart
            ) {
                out.push('(');
            }
        }
        out
    }

    // Slur/phrasing-slur ends after a note.
    fn slur_ends(attachments: &[Attachment]) -> String {
        let mut out = String::new();
        for attachment in attachments {
            if matches!(
                attachment,
                Attachment::SlurEnd | Attachment::PhrasingSlurEnd
            ) {
                out.push(')');
            }
        }
        out
    }

    // Append events.
    fn events(&mut self, events: &[Event]) -> Result<(), ConversionError> {
        for event in events {
            self.event(event)?;
        }
        Ok(())
    }

    // Append one event.
    fn event(&mut self, event: &Event) -> Result<(), ConversionError> {
        match event {
            Event::Note {
                pitch,
                duration,
                tie,
                attachments,
            } => {
                let mut part = Self::decorations(attachments)?;
                part.push_str(&Self::slur_starts(attachments));
                part.push_str(&self.pitch(*pitch)?);
                part.push_str(&Self::duration(*duration));
                if *tie {
                    part.push('-');
                }
                part.push_str(&Self::slur_ends(attachments));
                self.push_token(&part);
            }
            Event::Chord {
                notes,
                duration,
                tie,
                attachments,
            } => {
                let mut part = Self::decorations(attachments)?;
                part.push_str(&Self::slur_starts(attachments));
                part.push('[');
                for note in notes {
                    part.push_str(&self.pitch(note.pitch)?);
                    if note.tie {
                        part.push('-');
                    }
                }
                part.push(']');
                part.push_str(&Self::duration(*duration));
                if *tie {
                    part.push('-');
                }
                part.push_str(&Self::slur_ends(attachments));
                self.push_token(&part);
            }
            Event::Rest {
                duration,
                attachments,
            } => self.rest('z', *duration, attachments)?,
            Event::Spacer {
                duration,
                attachments,
            } => self.rest('x', *duration, attachments)?,
            Event::MultiMeasureRest {
                duration,
                attachments,
            } => {
                // Z counts whole measures; with no metre known the
                // duration is taken as a count of whole notes.
                let mut part = Self::decorations(attachments)?;
                part.push('Z');
                // The count after Z is in whole notes directly.
                if *duration != Duration::new(1, 1) {
                    if duration.den == 1 {
                        part.push_str(&format!("{}", duration.num));
                    } else {
                        part.push_str(&format!("{}/{}", duration.num, duration.den));
                    }
                }
                self.push_token(&part);
                self.bar_alters.clear();
            }
            Event::BarCheck => {
                self.out.push_str(" |");
                self.bar_alters.clear();
            }
            Event::BarLine(kind) => {
                let bar = match kind.as_str() {
                    "|" => "|",
                    "||" => "||",
                    "|." => "|]",
                    ".|" => "[|",
                    ":|." | ":|" => ":|",
                    ".|:" | "|:" => "|:",
                    _ => return Err(Self::error(&format!("bar line {kind} has no ABC mapping"))),
                };
                self.out.push_str(&format!(" {bar}"));
                self.bar_alters.clear();
            }
            Event::Clef(clef) => {
                let name = match clef.as_str() {
                    "treble" | "G" | "violin" => "treble",
                    "bass" | "F" => "bass",
                    "alto" => "alto",
                    "tenor" => "tenor",
                    _ => return Err(Self::error(&format!("clef {clef} has no ABC mapping"))),
                };
                self.push_token(&format!("[K: clef={name}]"));
            }
            Event::Key { pitch, mode } => {
                self.key_alters = key_alters(*pitch, *mode);
                self.bar_alters.clear();
                self.push_token(&format!("[K:{}]", key_name(*pitch, *mode)?));
            }
            Event::Time { num, den } => {
                self.push_token(&format!("[M:{num}/{den}]"));
            }
            Event::Partial(_) => {
                // Pickup length is implicit in ABC bar content.
            }
            Event::Tempo {
                text,
                duration,
                bpm,
            } => {
                if let (Some(duration), Some(bpm)) = (duration, bpm) {
                    let text = text
                        .as_ref()
                        .map(|text| format!("\"{}\" ", text.replace('"', "'")))
                        .unwrap_or_default();
                    self.push_token(&format!(
                        "[Q:{text}{}/{}={}]",
                        duration.num, duration.den, bpm
                    ));
                } else if let Some(text) = text {
                    self.push_token(&format!("[Q:\"{}\"]", text.replace('"', "'")));
                }
            }
            Event::Tuplet { num, den, events } => {
                let count = count_tuplet_notes(events);
                self.out.push_str(&format!(" ({num}:{den}:{count}"));
                self.events(events)?;
            }
            Event::Repeat {
                kind,
                count,
                events,
                alternatives,
            } => match kind {
                RepeatKind::Volta => {
                    if *count != 2 {
                        return Err(Self::error("ABC repeat count other than 2"));
                    }
                    self.out.push_str(" |:");
                    // Repeat bar lines reset accidental state.
                    self.bar_alters.clear();
                    self.events(events)?;
                    if alternatives.is_empty() {
                        self.out.push_str(" :|");
                    } else {
                        for (index, alternative) in alternatives.iter().enumerate() {
                            self.out.push_str(&format!(" |{}", index + 1));
                            self.bar_alters.clear();
                            self.events(alternative)?;
                            if index + 1 < alternatives.len() {
                                self.out.push_str(" :|");
                            }
                        }
                    }
                    self.bar_alters.clear();
                }
                RepeatKind::Unfold => {
                    for _ in 0..*count {
                        self.events(events)?;
                    }
                }
                RepeatKind::Percent | RepeatKind::Tremolo => {
                    return Err(Self::error("percent/tremolo repeat has no ABC mapping"));
                }
            },
            Event::Grace { kind, events } => {
                let slash = match kind {
                    GraceKind::Acciaccatura | GraceKind::SlashedGrace => "/",
                    GraceKind::Grace | GraceKind::Appoggiatura => "",
                };
                let mut part = format!("{{{slash}");
                // Grace durations are written explicitly; they
                // carry no time value in ABC.
                for grace_event in events {
                    match grace_event {
                        Event::Note {
                            pitch, duration, ..
                        } => {
                            part.push_str(&self.pitch(*pitch)?);
                            part.push_str(&Self::duration(*duration));
                        }
                        Event::Chord {
                            notes, duration, ..
                        } => {
                            part.push('[');
                            for note in notes {
                                part.push_str(&self.pitch(note.pitch)?);
                            }
                            part.push(']');
                            part.push_str(&Self::duration(*duration));
                        }
                        _ => return Err(Self::error("non-note grace event has no ABC mapping")),
                    }
                }
                part.push('}');
                // Grace attaches to the following note: no space.
                self.out.push_str(&part);
            }
            Event::Simultaneous(_) => {
                return Err(Self::error("simultaneous branches have no ABC mapping yet"));
            }
            Event::Ottava(_) => {
                return Err(Self::error("octave shift has no ABC mapping"));
            }
            Event::LineBreak | Event::PageBreak => {
                self.out.push('\n');
            }
        }
        Ok(())
    }

    // Rest-like event.
    fn rest(
        &mut self,
        letter: char,
        duration: Duration,
        attachments: &[Attachment],
    ) -> Result<(), ConversionError> {
        let mut part = Self::decorations(attachments)?;
        if letter == 'x' && duration.num == 0 {
            // Zero-length spacer is the ABC spacing spacer y.
            part.push('y');
            self.push_token(&part);
            return Ok(());
        }
        part.push(letter);
        part.push_str(&Self::duration(duration));
        self.push_token(&part);
        Ok(())
    }

    // Space-separated token.
    fn push_token(&mut self, token: &str) {
        if !self.out.is_empty() && !self.out.ends_with([' ', '\n', '{', '}']) {
            self.out.push(' ');
        }
        self.out.push_str(token);
    }
}

// Slots directly inside a tuplet, for the r count. A nested
// tuplet is one slot; grace notes are not slots.
fn count_tuplet_notes(events: &[Event]) -> usize {
    events
        .iter()
        .filter(|event| {
            matches!(
                event,
                Event::Note { .. }
                    | Event::Chord { .. }
                    | Event::Rest { .. }
                    | Event::Spacer { .. }
                    | Event::Tuplet { .. }
            )
        })
        .count()
        .max(1)
}

/// Key signature fifths for a tonic and mode.
pub(crate) fn key_fifths(pitch: Pitch, mode: Mode) -> i32 {
    let step_fifths = match pitch.step {
        Step::F => -1,
        Step::C => 0,
        Step::G => 1,
        Step::D => 2,
        Step::A => 3,
        Step::E => 4,
        Step::B => 5,
    };
    let mode_offset = match mode {
        Mode::Major | Mode::Ionian => 0,
        Mode::Dorian => -2,
        Mode::Phrygian => -4,
        Mode::Lydian => 1,
        Mode::Mixolydian => -1,
        Mode::Minor | Mode::Aeolian => -3,
        Mode::Locrian => -5,
    };
    step_fifths + pitch.alter * 7 + mode_offset
}

// Alter per step imposed by a key signature.
pub(crate) fn key_alters(pitch: Pitch, mode: Mode) -> HashMap<Step, i32> {
    let fifths = key_fifths(pitch, mode);
    let sharp_order = [
        Step::F,
        Step::C,
        Step::G,
        Step::D,
        Step::A,
        Step::E,
        Step::B,
    ];
    let flat_order = [
        Step::B,
        Step::E,
        Step::A,
        Step::D,
        Step::G,
        Step::C,
        Step::F,
    ];
    let mut alters = HashMap::new();
    if fifths > 0 {
        for step in sharp_order.iter().take(fifths.min(7) as usize) {
            alters.insert(*step, 1);
        }
    } else if fifths < 0 {
        for step in flat_order.iter().take((-fifths).min(7) as usize) {
            alters.insert(*step, -1);
        }
    }
    alters
}

// ABC key name, e.g. G, Bb, Am, Ddor.
fn key_name(pitch: Pitch, mode: Mode) -> Result<String, ConversionError> {
    let mut name = String::new();
    name.push(pitch.step.upper_name());
    match pitch.alter {
        1 => name.push('#'),
        -1 => name.push('b'),
        0 => {}
        _ => return Err(Abc::error("key tonic alteration beyond sharp/flat")),
    }
    name.push_str(match mode {
        Mode::Major | Mode::Ionian => "",
        Mode::Minor | Mode::Aeolian => "m",
        Mode::Dorian => "dor",
        Mode::Phrygian => "phr",
        Mode::Lydian => "lyd",
        Mode::Mixolydian => "mix",
        Mode::Locrian => "loc",
    });
    Ok(name)
}

/// Tonic pitch (octave 3) for a key signature fifths count and
/// mode, choosing the spelling with alteration in -1..=1.
pub(crate) fn key_tonic(fifths: i32, mode: Mode) -> Option<Pitch> {
    for alter in [0, 1, -1] {
        for step in [
            Step::C,
            Step::D,
            Step::E,
            Step::F,
            Step::G,
            Step::A,
            Step::B,
        ] {
            let pitch = Pitch {
                step,
                alter,
                octave: 3,
            };
            if key_fifths(pitch, mode) == fifths {
                return Some(pitch);
            }
        }
    }
    None
}

/// Print music as an ABC tune body with unit length 1/4.
pub fn print_abc(music: &Music) -> Result<String, ConversionError> {
    let mut abc = Abc {
        out: String::new(),
        bar_alters: HashMap::new(),
        key_alters: HashMap::new(),
    };
    abc.events(&music.events)?;
    Ok(format!("L:1/4\n{}\n", abc.out.trim_start()))
}
