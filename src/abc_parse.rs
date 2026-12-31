// ABC notation input to the neutral representation.
//
// Supported: header fields (X/T/C/O/R/A/B/D/F/G/H/N/S/Z metadata is
// read and not represented, M metre, L unit length, Q tempo, K key
// with clef, V single voice), inline fields [K:...] [M:...]
// [Q:...] [L:...], notes with ^ _ = accidentals holding within the
// bar over the key signature, chords, rests z, spacer rests x,
// multi-measure rests Z, ties, slurs, tuplets (p:q:r and (p,
// grace notes, decorations and !...! symbols, dynamics and
// hairpins, annotations, broken rhythm > <, bar lines, U: symbol
// redefinition, extended trill !trill(! .. !trill)!, volta
// repeats with endings, m: macros, & voice overlay as
// simultaneous branches, I:linebreak symbols, and comments.
// Multiple voices, lyrics,
// explicit key signatures, and transposition are errors rather
// than silently dropped; they are undefined in the neutral form.

use std::collections::HashMap;

use crate::abc::key_alters;
use crate::parse::ParseError;
use crate::sequence::{Mark, assemble};
use crate::types::{
    Attachment, ChordNote, Direction, Duration, Event, GraceKind, Mode, Music, Pitch, Step,
};

// ABC parser state.
struct Parser {
    chars: Vec<char>,
    pos: usize,
    marks: Vec<Mark>,
    // Unit length L: and whether it was given explicitly.
    unit: Duration,
    unit_explicit: bool,
    meter: Option<(u32, u32)>,
    key_alters: HashMap<Step, i32>,
    bar_alters: HashMap<(Step, i32), i32>,
    // Decorations/slur starts waiting for the next note-like event.
    pending: Vec<Attachment>,
    // Open tuplets, innermost last: (num, den, remaining count,
    // collected events). A nested tuplet counts as one slot of its
    // parent when it closes.
    tuplets: Vec<(u32, u32, usize, Vec<Event>)>,
    // Broken-rhythm factor for the next note duration.
    next_factor: Option<(u32, u32)>,
    body_started: bool,
    voices: Vec<String>,
    // U: user-defined symbols, char to definition (!name! or
    // "text" annotation; !nil! de-assigns).
    user_symbols: HashMap<char, String>,
    // Symbol-line alignment: notes/chords already aligned by a
    // previous s: line, and the start of an adjacent s: stack.
    symbol_cursor: usize,
    symbol_stack_start: Option<usize>,
    // m: macros: pattern chars to replacement chars.
    macros: Vec<(Vec<char>, Vec<char>)>,
    // Macro expansion count, bounded against recursive macros.
    macro_expansions: usize,
    // I:linebreak symbol characters, when any are declared.
    linebreak_chars: Vec<char>,
    // & overlay branches collected so far in the current bar,
    // and the marks index where the current branch segment
    // starts.
    overlay_branches: Option<Vec<Vec<Event>>>,
    overlay_segment_start: usize,
    // Deferred error from a %% directive met while skipping
    // space, which cannot itself fail.
    directive_error: Option<String>,
}

impl Parser {
    // Error at current position (character offset).
    fn error(&self, message: &str) -> ParseError {
        ParseError {
            offset: self.pos,
            message: message.to_string(),
        }
    }

    // Current character.
    fn peek(&self) -> Option<char> {
        self.chars.get(self.pos).copied()
    }

    // Character after the current one.
    fn peek2(&self) -> Option<char> {
        self.chars.get(self.pos + 1).copied()
    }

    // Consume and return the current character.
    fn bump(&mut self) -> Option<char> {
        let current = self.peek();
        if current.is_some() {
            self.pos += 1;
        }
        current
    }

    // Skip whitespace and % comments.
    fn skip_space(&mut self) {
        loop {
            match self.peek() {
                Some(c) if c.is_whitespace() => {
                    self.pos += 1;
                }
                Some('%') => {
                    // %% typesetting directives are not
                    // represented, except %%score/%%staves,
                    // which define multi-voice layout: that
                    // is undefined here, not silently dropped.
                    let start = self.pos;
                    while let Some(c) = self.peek() {
                        if c == '\n' {
                            break;
                        }
                        self.pos += 1;
                    }
                    let line: String = self.chars[start..self.pos].iter().collect();
                    let directive = line
                        .strip_prefix("%%")
                        .and_then(|rest| rest.split_whitespace().next())
                        .unwrap_or("");
                    if matches!(directive, "score" | "staves") {
                        self.directive_error =
                            Some(format!("ABC %%{directive} layout is undefined"));
                    }
                }
                _ => break,
            }
        }
    }

    // Emit an event, collecting it into open tuplets when it is
    // note-like. Grace notes collect without counting as a slot.
    fn emit(&mut self, event: Event) {
        if matches!(event, Event::Note { .. } | Event::Chord { .. }) {
            self.symbol_stack_start = None;
        }
        let counts = matches!(
            event,
            Event::Note { .. }
                | Event::Chord { .. }
                | Event::Rest { .. }
                | Event::Spacer { .. }
                | Event::Tuplet { .. }
        );
        if (counts || matches!(event, Event::Grace { .. })) && !self.tuplets.is_empty() {
            self.emit_into_tuplet(event, counts);
            return;
        }
        self.marks.push(Mark::Event(event));
    }

    // Place an event in the innermost tuplet, closing and
    // cascading outward while slot counts run out.
    fn emit_into_tuplet(&mut self, event: Event, counts: bool) {
        let mut event = event;
        let mut counts = counts;
        loop {
            let Some((_, _, remaining, collected)) = self.tuplets.last_mut() else {
                self.marks.push(Mark::Event(event));
                return;
            };
            collected.push(event);
            if counts {
                *remaining = remaining.saturating_sub(1);
            }
            if *remaining > 0 {
                return;
            }
            let (num, den, _, collected) = self.tuplets.pop().unwrap();
            event = Event::Tuplet {
                num,
                den,
                events: collected,
            };
            counts = true;
        }
    }

    // Emit a non-note event, flushing an open tuplet first.
    fn emit_context(&mut self, event: Event) {
        self.flush_tuplet();
        self.marks.push(Mark::Event(event));
    }

    // Close all open tuplets with however many notes they
    // collected, innermost first.
    fn flush_tuplet(&mut self) {
        while let Some((num, den, _, collected)) = self.tuplets.pop() {
            if collected.is_empty() {
                continue;
            }
            let event = Event::Tuplet {
                num,
                den,
                events: collected,
            };
            match self.tuplets.last_mut() {
                Some((_, _, remaining, parent)) => {
                    parent.push(event);
                    *remaining = remaining.saturating_sub(1);
                }
                None => self.marks.push(Mark::Event(event)),
            }
        }
    }

    // Attach pending decorations to a note-like event.
    fn take_pending(&mut self, attachments: &mut Vec<Attachment>) {
        let mut pending = std::mem::take(&mut self.pending);
        pending.append(attachments);
        *attachments = pending;
    }

    // Attach an attachment to the last note-like event emitted.
    fn attach_last(&mut self, attachment: Attachment) -> Result<(), ParseError> {
        fn attach(events: &mut [Event], attachment: Attachment) -> bool {
            for event in events.iter_mut().rev() {
                match event {
                    Event::Note { attachments, .. }
                    | Event::Chord { attachments, .. }
                    | Event::Rest { attachments, .. }
                    | Event::Spacer { attachments, .. }
                    | Event::MultiMeasureRest { attachments, .. } => {
                        attachments.push(attachment);
                        return true;
                    }
                    Event::Tuplet { events, .. }
                    | Event::Grace { events, .. }
                    | Event::Repeat { events, .. } => {
                        if attach(events, attachment.clone()) {
                            return true;
                        }
                    }
                    Event::Simultaneous(branches) => {
                        for branch in branches.iter_mut().rev() {
                            if attach(branch, attachment.clone()) {
                                return true;
                            }
                        }
                    }
                    _ => {}
                }
            }
            false
        }
        for (_, _, _, collected) in self.tuplets.iter_mut().rev() {
            if attach(collected, attachment.clone()) {
                return Ok(());
            }
        }
        for mark in self.marks.iter_mut().rev() {
            if let Mark::Event(event) = mark
                && attach(std::slice::from_mut(event), attachment.clone())
            {
                return Ok(());
            }
        }
        Err(self.error("slur end with no preceding note"))
    }

    // Scale the last note-like duration by a factor (broken rhythm).
    fn scale_last_duration(&mut self, num: u32, den: u32) -> Result<(), ParseError> {
        fn scale(events: &mut [Event], num: u32, den: u32) -> bool {
            for event in events.iter_mut().rev() {
                match event {
                    Event::Note { duration, .. }
                    | Event::Chord { duration, .. }
                    | Event::Rest { duration, .. }
                    | Event::Spacer { duration, .. } => {
                        *duration = Duration::new(duration.num * num, duration.den * den);
                        return true;
                    }
                    Event::Tuplet { events, .. } => {
                        if scale(events, num, den) {
                            return true;
                        }
                    }
                    _ => {}
                }
            }
            false
        }
        for (_, _, _, collected) in self.tuplets.iter_mut().rev() {
            if scale(collected, num, den) {
                return Ok(());
            }
        }
        for mark in self.marks.iter_mut().rev() {
            if let Mark::Event(event) = mark
                && scale(std::slice::from_mut(event), num, den)
            {
                return Ok(());
            }
        }
        Err(self.error("broken rhythm with no preceding note"))
    }

    // Parse an unsigned integer if present.
    fn integer(&mut self) -> Option<u32> {
        let start = self.pos;
        let mut value: u64 = 0;
        while let Some(c) = self.peek() {
            if let Some(digit) = c.to_digit(10) {
                value = value * 10 + u64::from(digit);
                if value > u64::from(u32::MAX) {
                    return None;
                }
                self.pos += 1;
            } else {
                break;
            }
        }
        if self.pos == start {
            None
        } else {
            Some(value as u32)
        }
    }

    // Duration ratio after a note: n, n/m, /m, /, //, n/.
    fn duration_ratio(&mut self) -> Result<(u32, u32), ParseError> {
        let numerator = self.integer();
        if self.peek() != Some('/') {
            return Ok((numerator.unwrap_or(1), 1));
        }
        let mut slashes = 0u32;
        while self.peek() == Some('/') {
            slashes += 1;
            self.pos += 1;
        }
        if let Some(denominator) = self.integer() {
            if slashes > 1 || denominator == 0 {
                return Err(self.error("invalid duration"));
            }
            Ok((numerator.unwrap_or(1), denominator))
        } else if slashes > 16 {
            Err(self.error("invalid duration"))
        } else {
            // Each bare slash halves: / is 1/2, // is 1/4.
            Ok((numerator.unwrap_or(1), 1u32 << slashes))
        }
    }

    // Note duration: unit length times ratio times broken factor.
    fn note_duration(&mut self) -> Result<Duration, ParseError> {
        let (num, den) = self.duration_ratio()?;
        let mut duration = Duration::new(self.unit.num * num, self.unit.den * den);
        if let Some((factor_num, factor_den)) = self.next_factor.take() {
            duration = Duration::new(duration.num * factor_num, duration.den * factor_den);
        }
        Ok(duration)
    }

    // Accidental prefix: ^ ^^ _ __ =.
    fn accidental(&mut self) -> Option<i32> {
        match self.peek() {
            Some('^') => {
                self.pos += 1;
                if self.peek() == Some('^') {
                    self.pos += 1;
                    Some(2)
                } else {
                    Some(1)
                }
            }
            Some('_') => {
                self.pos += 1;
                if self.peek() == Some('_') {
                    self.pos += 1;
                    Some(-2)
                } else {
                    Some(-1)
                }
            }
            Some('=') => {
                self.pos += 1;
                Some(0)
            }
            _ => None,
        }
    }

    // Pitch after an optional accidental: letter and octave marks.
    // Explicit accidentals hold within the bar; otherwise the bar
    // state, then the key signature, determines the alteration.
    fn pitch(&mut self) -> Result<Option<Pitch>, ParseError> {
        let explicit = self.accidental();
        let letter = match self.peek() {
            Some(c @ ('A'..='G' | 'a'..='g')) => c,
            _ => {
                if explicit.is_some() {
                    return Err(self.error("accidental with no note"));
                }
                return Ok(None);
            }
        };
        self.pos += 1;
        let step = match letter.to_ascii_uppercase() {
            'C' => Step::C,
            'D' => Step::D,
            'E' => Step::E,
            'F' => Step::F,
            'G' => Step::G,
            'A' => Step::A,
            _ => Step::B,
        };
        let mut octave = if letter.is_ascii_uppercase() { 4 } else { 5 };
        loop {
            match self.peek() {
                Some('\'') => {
                    octave += 1;
                    self.pos += 1;
                }
                Some(',') => {
                    octave -= 1;
                    self.pos += 1;
                }
                _ => break,
            }
        }
        let alter = match explicit {
            Some(alter) => {
                self.bar_alters.insert((step, octave), alter);
                alter
            }
            None => self
                .bar_alters
                .get(&(step, octave))
                .copied()
                .unwrap_or_else(|| self.key_alters.get(&step).copied().unwrap_or(0)),
        };
        Ok(Some(Pitch {
            step,
            alter,
            octave,
        }))
    }

    // Tie marker after a note or chord.
    fn tie(&mut self) -> bool {
        if self.peek() == Some('-') {
            self.pos += 1;
            true
        } else {
            false
        }
    }

    // One note, chord, or rest at the current position, with
    // pending decorations attached. Returns false when the current
    // position starts none of these.
    fn note_like(&mut self) -> Result<bool, ParseError> {
        match self.peek() {
            Some('[') => {
                // Chord: [ pitches ] duration tie.
                self.pos += 1;
                let mut notes = Vec::new();
                let mut inner_duration = None;
                loop {
                    self.skip_space();
                    if self.peek() == Some(']') {
                        self.pos += 1;
                        break;
                    }
                    let Some(pitch) = self.pitch()? else {
                        return Err(self.error("expected pitch in chord"));
                    };
                    let (num, den) = self.duration_ratio()?;
                    if (num, den) != (1, 1) && inner_duration.is_none() {
                        inner_duration =
                            Some(Duration::new(self.unit.num * num, self.unit.den * den));
                    }
                    let tie = self.tie();
                    notes.push(ChordNote { pitch, tie });
                }
                if notes.is_empty() {
                    return Err(self.error("empty chord"));
                }
                let mut duration = self.note_duration()?;
                if duration == self.unit
                    && let Some(inner) = inner_duration
                {
                    duration = inner;
                }
                let tie = self.tie();
                let mut attachments = Vec::new();
                self.take_pending(&mut attachments);
                self.body_started = true;
                self.emit(Event::Chord {
                    notes,
                    duration,
                    tie,
                    attachments,
                });
                Ok(true)
            }
            Some('z' | 'x' | 'Z' | 'X' | 'y') => {
                let letter = self.bump().unwrap();
                let duration = if letter == 'y' {
                    // Invisible spacing spacer, no time value.
                    Duration::new(0, 1)
                } else if letter == 'Z' || letter == 'X' {
                    // Multi-measure rest: the count is in whole
                    // notes, matching print_abc.
                    let (num, den) = self.duration_ratio()?;
                    Duration::new(num, den)
                } else {
                    self.note_duration()?
                };
                let mut attachments = Vec::new();
                self.take_pending(&mut attachments);
                self.body_started = true;
                if letter == 'Z' || letter == 'X' {
                    // A multi-measure rest spans bar lines, so
                    // accidental state resets across it.
                    self.bar_alters.clear();
                }
                self.emit(match letter {
                    'z' => Event::Rest {
                        duration,
                        attachments,
                    },
                    'x' | 'y' => Event::Spacer {
                        duration,
                        attachments,
                    },
                    _ => Event::MultiMeasureRest {
                        duration,
                        attachments,
                    },
                });
                Ok(true)
            }
            Some(_) => {
                let Some(pitch) = self.pitch()? else {
                    return Ok(false);
                };
                let duration = self.note_duration()?;
                let tie = self.tie();
                let mut attachments = Vec::new();
                self.take_pending(&mut attachments);
                self.body_started = true;
                self.emit(Event::Note {
                    pitch,
                    duration,
                    tie,
                    attachments,
                });
                Ok(true)
            }
            None => Ok(false),
        }
    }

    // Grace notes { ... } or acciaccatura {/ ... }.
    fn grace(&mut self) -> Result<(), ParseError> {
        self.pos += 1; // {
        let kind = if self.peek() == Some('/') {
            self.pos += 1;
            GraceKind::Acciaccatura
        } else {
            GraceKind::Grace
        };
        let mut events = Vec::new();
        loop {
            self.skip_space();
            match self.peek() {
                Some('}') => {
                    self.pos += 1;
                    break;
                }
                Some('[') => {
                    self.pos += 1;
                    let mut notes = Vec::new();
                    loop {
                        self.skip_space();
                        if self.peek() == Some(']') {
                            self.pos += 1;
                            break;
                        }
                        let Some(pitch) = self.pitch()? else {
                            return Err(self.error("expected pitch in grace chord"));
                        };
                        let _ = self.duration_ratio()?;
                        notes.push(ChordNote { pitch, tie: false });
                    }
                    let duration = self.note_duration()?;
                    events.push(Event::Chord {
                        notes,
                        duration,
                        tie: false,
                        attachments: Vec::new(),
                    });
                }
                Some(_) => {
                    let Some(pitch) = self.pitch()? else {
                        return Err(self.error("expected grace note"));
                    };
                    let duration = self.note_duration()?;
                    events.push(Event::Note {
                        pitch,
                        duration,
                        tie: false,
                        attachments: Vec::new(),
                    });
                }
                None => return Err(self.error("unterminated grace notes")),
            }
        }
        if events.is_empty() {
            return Err(self.error("empty grace notes"));
        }
        self.body_started = true;
        // Grace notes attach to the following note and do not count
        // toward a tuplet; pending decorations stay for that note.
        self.emit(Event::Grace { kind, events });
        Ok(())
    }

    // Decoration letter before a note.
    fn decoration(&mut self, letter: char) {
        let name = match letter {
            '.' => "staccato",
            'H' => "fermata",
            'L' => "accent",
            'M' => "mordent",
            'O' => "coda",
            'P' => "prall",
            'S' => "segno",
            'T' => "trill",
            'u' => "upbow",
            'v' => "downbow",
            '~' => "roll",
            // Non-standard shorthand in common use: R roll,
            // J slide up to the note.
            'R' => "roll",
            'J' => "slide",
            _ => return,
        };
        self.pending.push(Attachment::Articulation {
            name: name.to_string(),
            direction: Direction::Neutral,
        });
    }

    // !...! or +...+ symbol before a note.
    fn symbol(&mut self, closer: char) -> Result<(), ParseError> {
        self.pos += 1; // opener
        let mut name = String::new();
        while let Some(c) = self.peek() {
            if c == closer {
                break;
            }
            name.push(c);
            self.pos += 1;
        }
        if self.peek() != Some(closer) {
            return Err(self.error("unterminated decoration symbol"));
        }
        self.pos += 1;
        let attachment = self.decoration_named(&name)?;
        self.pending.push(attachment);
        Ok(())
    }

    // Attachment for a decoration name, as in !name!.
    fn decoration_named(&self, name: &str) -> Result<Attachment, ParseError> {
        let name = name.to_string();
        let attachment = match name.as_str() {
            "ppppp" | "pppp" | "ppp" | "pp" | "p" | "mp" | "mf" | "f" | "ff" | "fff" | "ffff"
            | "fffff" | "sfz" | "sffz" | "sf" | "spp" | "sp" | "rfz" | "fz" | "fp" => {
                Attachment::Dynamic(name)
            }
            "trill(" => Attachment::TrillStart,
            "trill)" => Attachment::TrillEnd,
            "<(" | "crescendo(" => Attachment::CrescendoStart,
            ">(" | "diminuendo(" => Attachment::DecrescendoStart,
            "<)" | "crescendo)" | ">)" | "diminuendo)" => Attachment::HairpinEnd,
            "0" | "1" | "2" | "3" | "4" | "5" => Attachment::Fingering(name.parse().unwrap()),
            "staccato" | "fermata" | "invertedfermata" | "accent" | "tenuto" | "trill"
            | "mordent" | "turn" | "upbow" | "downbow" | "segno" | "coda" | "open" | "thumb"
            | "roll" | "slide" | "breath" | "snap" | "arpeggio" => Attachment::Articulation {
                name,
                direction: Direction::Neutral,
            },
            // ABC decoration names for the mordent family and the
            // inverted turn, under their neutral names.
            "lowermordent" => Attachment::Articulation {
                name: "mordent".to_string(),
                direction: Direction::Neutral,
            },
            "uppermordent" | "pralltriller" => Attachment::Articulation {
                name: "prall".to_string(),
                direction: Direction::Neutral,
            },
            "invertedturn" => Attachment::Articulation {
                name: "reverseturn".to_string(),
                direction: Direction::Neutral,
            },
            "wedge" => Attachment::Articulation {
                name: "staccatissimo".to_string(),
                direction: Direction::Neutral,
            },
            ">" | "emphasis" => Attachment::Articulation {
                name: "accent".to_string(),
                direction: Direction::Neutral,
            },
            "+" | "plus" => Attachment::Articulation {
                name: "stopped".to_string(),
                direction: Direction::Neutral,
            },
            _ => return Err(self.error(&format!("unsupported decoration !{name}!"))),
        };
        Ok(attachment)
    }

    // Quoted annotation "..." before a note. A leading ^ or _
    // gives placement; plain text is a chord symbol in ABC and is
    // represented as neutral text (undefined distinction).
    fn annotation(&mut self) -> Result<(), ParseError> {
        self.pos += 1; // "
        let mut text = String::new();
        while let Some(c) = self.peek() {
            if c == '"' {
                break;
            }
            text.push(c);
            self.pos += 1;
        }
        if self.peek() != Some('"') {
            return Err(self.error("unterminated annotation"));
        }
        self.pos += 1;
        self.pending.push(text_attachment(&text));
        Ok(())
    }

    // Tuplet marker (p, (p:q, or (p:q:r.
    fn tuplet_marker(&mut self) -> Result<bool, ParseError> {
        // '(' followed by a digit is a tuplet; otherwise slur start.
        if !self.peek2().is_some_and(|c| c.is_ascii_digit()) {
            return Ok(false);
        }
        self.pos += 1; // (
        let num = self.integer().unwrap();
        let mut den = None;
        let mut count = None;
        for slot in [&mut den, &mut count] {
            if self.peek() == Some(':') {
                self.pos += 1;
                *slot = self.integer();
            }
        }
        // Default q: triplets in simple time, duplets in compound.
        let den = den.unwrap_or(match num {
            2 => 3,
            3 => 2,
            4 => 3,
            6 => 4,
            8 => 6,
            _ => num - 1,
        });
        if num == 0 || den == 0 {
            return Err(self.error("invalid tuplet"));
        }
        // A tuplet marker inside an open tuplet nests; it counts
        // as one slot of the parent when it closes.
        self.tuplets
            .push((num, den, count.unwrap_or(num) as usize, Vec::new()));
        Ok(true)
    }

    // Bar line or repeat/ending marker at |, :, [, or ].
    fn barline(&mut self) -> Result<bool, ParseError> {
        let rest: String = self.chars[self.pos..].iter().take(3).collect();
        let (mark, len): (Option<Mark>, usize) = if rest.starts_with(":|:") {
            // Repeat end and start: two marks.
            self.flush_tuplet();
            self.bar_alters.clear();
            self.marks.push(Mark::RepeatEnd { count: None });
            self.marks.push(Mark::RepeatStart { count: 2 });
            self.pos += 3;
            self.body_started = true;
            return Ok(true);
        } else if rest.starts_with("|:") {
            (Some(Mark::RepeatStart { count: 2 }), 2)
        } else if rest.starts_with(":|") {
            (Some(Mark::RepeatEnd { count: None }), 2)
        } else if rest.starts_with("::") {
            self.flush_tuplet();
            self.bar_alters.clear();
            self.marks.push(Mark::RepeatEnd { count: None });
            self.marks.push(Mark::RepeatStart { count: 2 });
            self.pos += 2;
            self.body_started = true;
            return Ok(true);
        } else if rest.starts_with("||") {
            (Some(Mark::Event(Event::BarLine("||".to_string()))), 2)
        } else if rest.starts_with("|]") {
            (Some(Mark::Event(Event::BarLine("|.".to_string()))), 2)
        } else if rest.starts_with("[|") {
            (Some(Mark::Event(Event::BarLine(".|".to_string()))), 2)
        } else if rest.starts_with('|') || rest.starts_with('[') {
            // Ending |1 / [1, or a plain bar check.
            let digit = rest.chars().nth(1).and_then(|c| c.to_digit(10));
            match digit {
                Some(number) => (Some(Mark::EndingStart(number)), 2),
                None if rest.starts_with('|') => (Some(Mark::Event(Event::BarCheck)), 1),
                None => return Ok(false),
            }
        } else {
            return Ok(false);
        };
        self.flush_tuplet();
        self.bar_alters.clear();
        if let Some(mark) = mark {
            self.marks.push(mark);
        }
        self.pos += len;
        self.body_started = true;
        Ok(true)
    }

    // Field value to end of line or closing bracket.
    fn field_value(&mut self, inline: bool) -> String {
        let mut value = String::new();
        while let Some(c) = self.peek() {
            if c == '\n' || (inline && c == ']') {
                break;
            }
            value.push(c);
            self.pos += 1;
        }
        value.trim().to_string()
    }

    // One header/inline field.
    fn field(&mut self, letter: char, value: &str) -> Result<(), ParseError> {
        match letter {
            'X' => {
                if self.body_started {
                    return Err(self.error("multiple ABC tunes are undefined"));
                }
            }
            // Metadata fields are read, not represented.
            'T' | 'C' | 'O' | 'R' | 'A' | 'B' | 'D' | 'F' | 'G' | 'H' | 'N' | 'S' | 'Z' => {}
            'I' => self.instruction_field(value)?,
            'm' => self.macro_field(value)?,
            'M' => {
                if value == "none" {
                    self.meter = None;
                } else {
                    let (num, den) =
                        parse_meter(value).ok_or_else(|| self.error("invalid metre field"))?;
                    self.meter = Some((num, den));
                    if !self.unit_explicit {
                        self.unit = default_unit(self.meter);
                    }
                    self.emit_context(Event::Time { num, den });
                }
            }
            'L' => {
                self.unit =
                    parse_fraction(value).ok_or_else(|| self.error("invalid unit length field"))?;
                self.unit_explicit = true;
            }
            'Q' => {
                let tempo = parse_tempo(value).ok_or_else(|| self.error("invalid tempo field"))?;
                self.emit_context(tempo);
            }
            'K' => self.key_field(value)?,
            'V' => {
                let voice = value.split_whitespace().next().unwrap_or("").to_string();
                if !self.voices.contains(&voice) {
                    self.voices.push(voice);
                }
                if self.voices.len() > 1 {
                    return Err(self.error("multiple ABC voices are undefined"));
                }
            }
            'U' => self.user_symbol_field(value)?,
            's' => self.symbol_line(value)?,
            'W' | 'w' => {
                return Err(self.error("ABC lyrics are undefined"));
            }
            'P' => {
                return Err(self.error("ABC parts are undefined"));
            }
            _ => return Err(self.error(&format!("unsupported ABC field {letter}:"))),
        }
        Ok(())
    }

    // I: instruction field. Only linebreak is represented:
    // `I:linebreak $` makes $ a line-break symbol in the body.
    // Options $, !, <EOL>, and <none> may combine, as in
    // `I:linebreak <EOL> $`; <EOL> is the default typesetting
    // break and <none> automatic breaking, neither a neutral
    // event. Other instructions are read, not represented.
    fn instruction_field(&mut self, value: &str) -> Result<(), ParseError> {
        if let Some(rest) = value.strip_prefix("linebreak") {
            self.linebreak_chars.clear();
            for option in rest.split_whitespace() {
                match option {
                    "<none>" | "<EOL>" => {}
                    "$" | "!" => self.linebreak_chars.push(option.chars().next().unwrap()),
                    _ => return Err(self.error("invalid I:linebreak option")),
                }
            }
        }
        Ok(())
    }

    // m: macro field: `m: ~g2 = {g}g2` replaces the pattern
    // with the replacement wherever it occurs in the body.
    // A later definition of the same pattern replaces it.
    fn macro_field(&mut self, value: &str) -> Result<(), ParseError> {
        let (pattern, replacement) = value
            .split_once('=')
            .ok_or_else(|| self.error("invalid m: field"))?;
        let pattern = pattern.trim();
        let replacement = replacement.trim();
        if pattern.is_empty() || pattern.chars().any(char::is_whitespace) {
            return Err(self.error("m: pattern must be one token"));
        }
        if replacement.is_empty() {
            return Err(self.error("m: replacement must not be empty"));
        }
        let pattern: Vec<char> = pattern.chars().collect();
        self.macros.retain(|(existing, _)| *existing != pattern);
        self.macros.push((pattern, replacement.chars().collect()));
        Ok(())
    }

    // Expand one macro at the current position, longest match
    // first. A pattern may contain `n` as a note placeholder,
    // as in `m: On/ = [n/n,/]`: it matches one note name with
    // accidental and octave marks, and each `n` in the
    // replacement is replaced by that note. True when a macro
    // expanded.
    fn expand_macro(&mut self) -> Result<bool, ParseError> {
        // Match one pattern at the current position, returning
        // the consumed length and the placeholder note, if any.
        fn match_pattern(pattern: &[char], chars: &[char]) -> Option<(usize, Option<Vec<char>>)> {
            let mut pos = 0;
            let mut note: Option<Vec<char>> = None;
            for &want in pattern {
                if want == 'n' {
                    if let Some(note) = &note {
                        // A repeated placeholder matches the
                        // same note again.
                        if !chars[pos..].starts_with(note) {
                            return None;
                        }
                        pos += note.len();
                        continue;
                    }
                    let start = pos;
                    if matches!(chars.get(pos), Some('^' | '_' | '=')) {
                        // Double accidentals are two marks.
                        pos += 1;
                        if chars.get(pos) == chars.get(start)
                            && matches!(chars.get(pos), Some('^' | '_'))
                        {
                            pos += 1;
                        }
                    }
                    if !matches!(chars.get(pos), Some('A'..='G' | 'a'..='g')) {
                        return None;
                    }
                    pos += 1;
                    while matches!(chars.get(pos), Some('\'' | ',')) {
                        pos += 1;
                    }
                    note = Some(chars[start..pos].to_vec());
                } else {
                    if chars.get(pos) != Some(&want) {
                        return None;
                    }
                    pos += 1;
                }
            }
            Some((pos, note))
        }
        let matched = self
            .macros
            .iter()
            .filter_map(|(pattern, replacement)| {
                match_pattern(pattern, &self.chars[self.pos..])
                    .map(|(length, note)| (length, replacement.clone(), note))
            })
            .max_by_key(|(length, _, _)| *length);
        let Some((length, replacement, note)) = matched else {
            return Ok(false);
        };
        self.macro_expansions += 1;
        if self.macro_expansions > 10_000 {
            return Err(self.error("ABC macro expansion limit exceeded"));
        }
        let expanded: Vec<char> = match &note {
            Some(note) => replacement
                .iter()
                .flat_map(|&c| if c == 'n' { note.clone() } else { vec![c] })
                .collect(),
            None => replacement,
        };
        self.chars.splice(self.pos..self.pos + length, expanded);
        Ok(true)
    }

    // Events of a marks segment, which must hold plain events
    // only (no repeat or ending marks inside an overlay).
    fn segment_events(&self, start: usize) -> Result<Vec<Event>, ParseError> {
        self.marks[start..]
            .iter()
            .map(|mark| match mark {
                Mark::Event(event) => Ok(event.clone()),
                _ => Err(self.error("repeat or ending inside ABC overlay is undefined")),
            })
            .collect()
    }

    // & voice overlay: the music since the last bar line (or
    // context events) becomes one simultaneous branch and the
    // following music, up to the bar line, another. A second &
    // adds a third branch.
    fn overlay(&mut self) -> Result<(), ParseError> {
        self.flush_tuplet();
        if !self.pending.is_empty() {
            return Err(self.error("decoration before ABC overlay &"));
        }
        if self.overlay_branches.is_none() {
            let mut start = self
                .marks
                .iter()
                .rposition(|mark| {
                    !matches!(mark, Mark::Event(_))
                        || matches!(mark, Mark::Event(Event::BarCheck | Event::BarLine(_)))
                })
                .map_or(0, |index| index + 1);
            // Leading context stays outside the overlay.
            while matches!(
                self.marks.get(start),
                Some(Mark::Event(
                    Event::Clef(_)
                        | Event::Key { .. }
                        | Event::Time { .. }
                        | Event::Tempo { .. }
                        | Event::Partial(_)
                ))
            ) {
                start += 1;
            }
            let branch = self.segment_events(start)?;
            if branch.is_empty() {
                return Err(self.error("ABC overlay & with no preceding music"));
            }
            self.marks.truncate(start);
            self.overlay_branches = Some(vec![branch]);
        } else {
            let branch = self.segment_events(self.overlay_segment_start)?;
            if branch.is_empty() {
                return Err(self.error("ABC overlay & with empty branch"));
            }
            self.marks.truncate(self.overlay_segment_start);
            if let Some(branches) = &mut self.overlay_branches {
                branches.push(branch);
            }
        }
        self.overlay_segment_start = self.marks.len();
        Ok(())
    }

    // Close an open overlay at a bar line, field line, or the
    // end of the tune, emitting simultaneous branches.
    fn finalize_overlay(&mut self) -> Result<(), ParseError> {
        if self.overlay_branches.is_none() {
            return Ok(());
        }
        self.flush_tuplet();
        if !self.pending.is_empty() {
            return Err(self.error("decoration at end of ABC overlay branch"));
        }
        let branch = self.segment_events(self.overlay_segment_start)?;
        if branch.is_empty() {
            return Err(self.error("ABC overlay with empty last branch"));
        }
        self.marks.truncate(self.overlay_segment_start);
        let mut branches = self.overlay_branches.take().unwrap();
        branches.push(branch);
        self.marks.push(Mark::Event(Event::Simultaneous(branches)));
        Ok(())
    }

    // U: field: assign a redefinable symbol (H-W, h-w, ~) to a
    // decoration or annotation, as in `U: T = !accent!` or
    // `U: p = "^+"`. `!nil!` / `!none!` de-assigns the symbol.
    fn user_symbol_field(&mut self, value: &str) -> Result<(), ParseError> {
        let (symbol, definition) = value
            .split_once('=')
            .ok_or_else(|| self.error("invalid U: field"))?;
        let mut symbol_chars = symbol.trim().chars();
        let symbol = symbol_chars
            .next()
            .filter(|_| symbol_chars.next().is_none())
            .ok_or_else(|| self.error("U: symbol must be one character"))?;
        if !matches!(symbol, 'H'..='W' | 'h'..='w' | '~') {
            return Err(self.error("U: symbol is not redefinable (H-W, h-w, ~)"));
        }
        let definition = definition.trim();
        if let Some(name) = definition
            .strip_prefix('!')
            .and_then(|rest| rest.strip_suffix('!'))
            .or_else(|| {
                definition
                    .strip_prefix('+')
                    .and_then(|rest| rest.strip_suffix('+'))
            })
        {
            if name.is_empty() {
                return Err(self.error("U: empty decoration"));
            }
            // Reject unknown decorations at the definition;
            // nil/none de-assign instead.
            if name != "nil" && name != "none" {
                self.decoration_named(name)?;
            }
            self.user_symbols.insert(symbol, format!("!{name}!"));
        } else if definition.starts_with('"') && definition.ends_with('"') && definition.len() >= 2
        {
            self.user_symbols.insert(symbol, definition.to_string());
        } else {
            return Err(self.error("U: definition must be !name! or \"text\""));
        }
        Ok(())
    }

    // Attachment for a U: definition used in the body. None for
    // a de-assigned (!nil!) symbol.
    fn user_symbol_attachment(&self, definition: &str) -> Result<Option<Attachment>, ParseError> {
        if let Some(name) = definition
            .strip_prefix('!')
            .and_then(|rest| rest.strip_suffix('!'))
        {
            if name == "nil" || name == "none" {
                return Ok(None);
            }
            return self.decoration_named(name).map(Some);
        }
        let text = definition
            .strip_prefix('"')
            .and_then(|rest| rest.strip_suffix('"'))
            .ok_or_else(|| self.error("invalid U: definition"))?;
        Ok(Some(text_attachment(text)))
    }

    // s: symbol line: decorations and annotations aligned on
    // the notes/chords before it, as lyrics align. `*` skips
    // one note, `|` advances to the next bar; grace notes,
    // rests, and spacers take no symbol. Adjacent s: lines
    // stack on the same notes; a later s: line continues after
    // the notes the previous one aligned.
    fn symbol_line(&mut self, value: &str) -> Result<(), ParseError> {
        self.flush_tuplet();
        let start = self.symbol_stack_start.unwrap_or(self.symbol_cursor);
        let mut index = start;
        let mut chars = value.chars().peekable();
        while let Some(c) = chars.next() {
            match c {
                c if c.is_whitespace() => {}
                '*' => index += 1,
                '|' => index = self.next_bar_note_index(index),
                '!' | '+' => {
                    let mut name = String::new();
                    for next in chars.by_ref() {
                        if next == c {
                            break;
                        }
                        name.push(next);
                    }
                    let attachment = self.decoration_named(&name)?;
                    self.attach_symbol(index, attachment)?;
                    index += 1;
                }
                '"' => {
                    let mut text = String::new();
                    for next in chars.by_ref() {
                        if next == '"' {
                            break;
                        }
                        text.push(next);
                    }
                    self.attach_symbol(index, text_attachment(&text))?;
                    index += 1;
                }
                _ => return Err(self.error("unsupported symbol in s: line")),
            }
        }
        // All notes before this line are aligned, blank or not.
        self.symbol_cursor = self.note_chord_count();
        self.symbol_stack_start = Some(start);
        Ok(())
    }

    // Count of alignment targets (notes and chords) so far.
    fn note_chord_count(&self) -> usize {
        fn count(events: &[Event]) -> usize {
            events
                .iter()
                .map(|event| match event {
                    Event::Note { .. } | Event::Chord { .. } => 1,
                    Event::Tuplet { events, .. } => count(events),
                    Event::Simultaneous(branches) => {
                        branches.iter().map(|branch| count(branch)).sum()
                    }
                    _ => 0,
                })
                .sum()
        }
        self.marks
            .iter()
            .map(|mark| match mark {
                Mark::Event(event) => count(std::slice::from_ref(event)),
                _ => 0,
            })
            .sum()
    }

    // Index of the first note/chord after the next bar line at
    // or after the given alignment index.
    fn next_bar_note_index(&self, from: usize) -> usize {
        fn scan(events: &[Event], index: &mut usize, from: usize) -> Option<usize> {
            for event in events {
                match event {
                    Event::Note { .. } | Event::Chord { .. } => *index += 1,
                    Event::Tuplet { events, .. } => {
                        if let Some(found) = scan(events, index, from) {
                            return Some(found);
                        }
                    }
                    Event::Simultaneous(branches) => {
                        for branch in branches {
                            if let Some(found) = scan(branch, index, from) {
                                return Some(found);
                            }
                        }
                    }
                    Event::BarCheck | Event::BarLine(_) if *index >= from => {
                        return Some(*index);
                    }
                    _ => {}
                }
            }
            None
        }
        let mut index = 0;
        for mark in &self.marks {
            if let Mark::Event(event) = mark
                && let Some(found) = scan(std::slice::from_ref(event), &mut index, from)
            {
                return found;
            }
        }
        index
    }

    // Attach a symbol-line attachment to the index-th note/chord.
    fn attach_symbol(&mut self, target: usize, attachment: Attachment) -> Result<(), ParseError> {
        fn attach(
            events: &mut [Event],
            index: &mut usize,
            target: usize,
            attachment: &Attachment,
        ) -> bool {
            for event in events {
                match event {
                    Event::Note { attachments, .. } | Event::Chord { attachments, .. } => {
                        if *index == target {
                            attachments.push(attachment.clone());
                            return true;
                        }
                        *index += 1;
                    }
                    Event::Tuplet { events, .. } => {
                        if attach(events, index, target, attachment) {
                            return true;
                        }
                    }
                    Event::Simultaneous(branches) => {
                        for branch in branches {
                            if attach(branch, index, target, attachment) {
                                return true;
                            }
                        }
                    }
                    _ => {}
                }
            }
            false
        }
        let mut index = 0;
        for mark in &mut self.marks {
            if let Mark::Event(event) = mark
                && attach(std::slice::from_mut(event), &mut index, target, &attachment)
            {
                return Ok(());
            }
        }
        Err(self.error("s: symbol with no note to align on"))
    }

    // Key field: tonic/mode, clef=, none. Explicit accidentals and
    // transposition are undefined in the neutral form.
    fn key_field(&mut self, value: &str) -> Result<(), ParseError> {
        let mut clef = None;
        let mut key = None;
        for token in value.split_whitespace() {
            if let Some(name) = token.strip_prefix("clef=") {
                clef = Some(name.to_string());
            } else if token == "exp" || token.starts_with('^') || token.starts_with('_') {
                return Err(self.error("explicit ABC key signature is undefined"));
            } else if token.starts_with("transpose=") {
                if token != "transpose=0" {
                    return Err(self.error("ABC transposition is undefined"));
                }
            } else if token == "none" {
                key = None;
                self.key_alters.clear();
            } else if key.is_none() {
                key = Some(parse_key_name(token).ok_or_else(|| self.error("invalid key field"))?);
            } else {
                return Err(self.error("invalid key field"));
            }
        }
        self.bar_alters.clear();
        if let Some((pitch, mode)) = key {
            self.key_alters = key_alters(pitch, mode);
            self.emit_context(Event::Key { pitch, mode });
        }
        if let Some(clef) = clef {
            self.emit_context(Event::Clef(clef));
        }
        Ok(())
    }

    // Main parse loop.
    fn parse(mut self) -> Result<Music, ParseError> {
        loop {
            self.skip_space();
            if let Some(message) = self.directive_error.take() {
                return Err(self.error(&message));
            }
            let Some(c) = self.peek() else {
                break;
            };
            // Field line: letter followed by ':'.
            if c.is_ascii_alphabetic() && self.peek2() == Some(':') {
                self.finalize_overlay()?;
                self.pos += 2;
                let value = self.field_value(false);
                self.field(c, &value)?;
                continue;
            }
            // m: macro expansion at the current position.
            if self.expand_macro()? {
                continue;
            }
            // I:linebreak symbol is a line break event.
            if self.linebreak_chars.contains(&c) {
                self.finalize_overlay()?;
                self.pos += 1;
                self.emit_context(Event::LineBreak);
                continue;
            }
            // U: redefined symbol replaces its built-in meaning.
            if let Some(definition) = self.user_symbols.get(&c).cloned() {
                self.pos += 1;
                if let Some(attachment) = self.user_symbol_attachment(&definition)? {
                    self.pending.push(attachment);
                }
                continue;
            }
            match c {
                '[' if self.peek2().is_some_and(|n| n.is_ascii_alphabetic())
                    && self.chars.get(self.pos + 2) == Some(&':') =>
                {
                    // Inline field [K:...].
                    let letter = self.peek2().unwrap();
                    self.pos += 3;
                    let value = self.field_value(true);
                    if self.peek() != Some(']') {
                        return Err(self.error("unterminated inline field"));
                    }
                    self.pos += 1;
                    self.field(letter, &value)?;
                }
                '&' => {
                    self.pos += 1;
                    self.overlay()?;
                }
                '{' => self.grace()?,
                '(' => {
                    if !self.tuplet_marker()? {
                        self.pos += 1;
                        self.pending.push(Attachment::SlurStart);
                    }
                }
                ')' => {
                    self.pos += 1;
                    self.attach_last(Attachment::SlurEnd)?;
                }
                '.' | 'H' | 'L' | 'M' | 'O' | 'P' | 'S' | 'T' | 'u' | 'v' | 'R' | '~' | 'J' => {
                    self.pos += 1;
                    self.decoration(c);
                }
                '!' => self.symbol('!')?,
                '+' => self.symbol('+')?,
                '"' => self.annotation()?,
                '>' | '<' => {
                    // Broken rhythm: > dots the previous note and
                    // halves the next; < is the reverse. Repeated
                    // marks compound.
                    let mut count = 0u32;
                    while self.peek() == Some(c) {
                        count += 1;
                        self.pos += 1;
                    }
                    let dotted = (1u32 << (count + 1)) - 1;
                    let plain = 1u32 << count;
                    if c == '>' {
                        self.scale_last_duration(dotted, plain)?;
                        self.next_factor = Some((1, plain));
                    } else {
                        self.scale_last_duration(1, plain)?;
                        self.next_factor = Some((dotted, plain));
                    }
                }
                '|' | ':' | '[' => {
                    // A bar line (not a chord) closes an overlay.
                    if c != '[' || self.peek2().is_some_and(|n| n.is_ascii_digit()) {
                        self.finalize_overlay()?;
                    }
                    if !self.barline()? && !self.note_like()? {
                        return Err(self.error("unexpected character in ABC body"));
                    }
                }
                _ => {
                    if !self.note_like()? {
                        return Err(self.error(&format!("unexpected character {c:?} in ABC")));
                    }
                }
            }
        }
        self.finalize_overlay()?;
        self.flush_tuplet();
        if !self.pending.is_empty() {
            return Err(self.error("decoration with no following note"));
        }
        let events = assemble(self.marks, false).map_err(|message| ParseError {
            offset: self.pos,
            message,
        })?;
        Ok(Music { events })
    }
}

// Attachment for quoted annotation/chord-symbol text. A leading
// ^ or _ gives placement; plain text is neutral (the chord
// symbol distinction is undefined in the neutral form).
fn text_attachment(text: &str) -> Attachment {
    let (direction, text) = match text.strip_prefix('^') {
        Some(rest) => (Direction::Up, rest.to_string()),
        None => match text.strip_prefix('_') {
            Some(rest) => (Direction::Down, rest.to_string()),
            None => (Direction::Neutral, text.to_string()),
        },
    };
    Attachment::Text { direction, text }
}

// Default unit length for a metre: 1/16 below 3/4, else 1/8.
fn default_unit(meter: Option<(u32, u32)>) -> Duration {
    match meter {
        Some((num, den)) if num * 4 < den * 3 => Duration::new(1, 16),
        _ => Duration::new(1, 8),
    }
}

// Fraction "n/m" or "n".
fn parse_fraction(value: &str) -> Option<Duration> {
    let value = value.trim();
    match value.split_once('/') {
        Some((num, den)) => {
            let num: u32 = num.trim().parse().ok()?;
            let den: u32 = den.trim().parse().ok()?;
            if num == 0 || den == 0 {
                None
            } else {
                Some(Duration::new(num, den))
            }
        }
        None => {
            let num: u32 = value.parse().ok()?;
            (num > 0).then(|| Duration::new(num, 1))
        }
    }
}

// Metre field: C, C|, n/m, (3+2)/8.
fn parse_meter(value: &str) -> Option<(u32, u32)> {
    let value = value.trim();
    match value {
        "C" => return Some((4, 4)),
        "C|" => return Some((2, 2)),
        _ => {}
    }
    let (num, den) = value.split_once('/')?;
    let num = num.trim().trim_start_matches('(').trim_end_matches(')');
    let total: u32 = num
        .split('+')
        .map(|part| part.trim().parse::<u32>().ok())
        .sum::<Option<u32>>()?;
    let den: u32 = den.trim().parse().ok()?;
    if total == 0 || den == 0 {
        None
    } else {
        Some((total, den))
    }
}

// Tempo field: "text", n/m=bpm, "text" n/m=bpm, or bare bpm
// (quarter-note beats).
fn parse_tempo(value: &str) -> Option<Event> {
    let mut rest = value.trim();
    let mut text = None;
    if let Some(quoted) = rest.strip_prefix('"') {
        let end = quoted.find('"')?;
        text = Some(quoted[..end].to_string());
        rest = quoted[end + 1..].trim();
    }
    if rest.is_empty() {
        return text.map(|text| Event::Tempo {
            text: Some(text),
            duration: None,
            bpm: None,
        });
    }
    let Some((beat, bpm)) = rest.split_once('=') else {
        // Bare bpm counts quarter-note beats.
        let bpm: u32 = rest.parse().ok()?;
        return Some(Event::Tempo {
            text,
            duration: Some(Duration::new(1, 4)),
            bpm: Some(bpm),
        });
    };
    let duration = parse_fraction(beat.trim())?;
    let bpm: u32 = bpm.trim().parse().ok()?;
    Some(Event::Tempo {
        text,
        duration: Some(duration),
        bpm: Some(bpm),
    })
}

// Key name: tonic letter, optional #/b, optional mode suffix.
fn parse_key_name(token: &str) -> Option<(Pitch, Mode)> {
    let mut chars = token.chars();
    let letter = chars.next()?;
    let step = match letter {
        'C' => Step::C,
        'D' => Step::D,
        'E' => Step::E,
        'F' => Step::F,
        'G' => Step::G,
        'A' => Step::A,
        'B' => Step::B,
        _ => return None,
    };
    let mut rest = chars.as_str();
    let alter = if let Some(stripped) = rest.strip_prefix('#') {
        rest = stripped;
        1
    } else if let Some(stripped) = rest.strip_prefix('b') {
        // "Bb" is B flat, but "B" followed by a mode starting with
        // b does not occur; a lone trailing b is the flat.
        rest = stripped;
        -1
    } else {
        0
    };
    let mode = match rest.to_ascii_lowercase().as_str() {
        "" | "maj" | "major" | "ion" | "ionian" => Mode::Major,
        "m" | "min" | "minor" | "aeo" | "aeolian" => Mode::Minor,
        "dor" | "dorian" => Mode::Dorian,
        "phr" | "phrygian" => Mode::Phrygian,
        "lyd" | "lydian" => Mode::Lydian,
        "mix" | "mixolydian" => Mode::Mixolydian,
        "loc" | "locrian" => Mode::Locrian,
        _ => return None,
    };
    Some((
        Pitch {
            step,
            alter,
            octave: 3,
        },
        mode,
    ))
}

/// Parse an ABC tune (header and body) into the neutral form.
///
/// The key signature and accidentals holding within a bar are
/// resolved into pitch alterations. Header metadata other than
/// metre, unit length, tempo, and key is read but not represented.
pub fn parse_abc(source: &str) -> Result<Music, ParseError> {
    Parser {
        chars: source.chars().collect(),
        pos: 0,
        marks: Vec::new(),
        unit: Duration::new(1, 8),
        unit_explicit: false,
        meter: None,
        key_alters: HashMap::new(),
        bar_alters: HashMap::new(),
        pending: Vec::new(),
        tuplets: Vec::new(),
        next_factor: None,
        body_started: false,
        voices: Vec::new(),
        user_symbols: HashMap::new(),
        symbol_cursor: 0,
        symbol_stack_start: None,
        macros: Vec::new(),
        macro_expansions: 0,
        linebreak_chars: Vec::new(),
        overlay_branches: None,
        overlay_segment_start: 0,
        directive_error: None,
    }
    .parse()
}
