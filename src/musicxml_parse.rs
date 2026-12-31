// MusicXML score-partwise input to the neutral representation.
//
// Supported: one part, measures, divisions, key/time/clef
// attributes, pitched notes and rests with tie, chord notes, grace
// notes, tuplet time-modification with tuplet notation bounds,
// voices with backup/forward as simultaneous branches, dynamics,
// hairpin wedges, words and metronome directions, slur/articulation/
// ornament/technical notations, beams, repeat and ending barlines,
// and print breaks. Multiple parts or staves, transposition,
// unpitched notes, lyrics, harmony, and figured bass are errors
// rather than silently dropped; they are undefined in the neutral
// form. Measures are separated by bar checks unless an explicit
// barline or repeat marker already separates them.

use crate::abc::key_tonic;
use crate::parse::ParseError;
use crate::sequence::{Mark, assemble, sounding_duration};
use crate::types::{
    Attachment, ChordNote, Direction, Duration, Event, GraceKind, Mode, Music, Pitch, Step,
};

// Minimal XML tree node.
#[derive(Debug, Default)]
struct Node {
    name: String,
    attrs: Vec<(String, String)>,
    children: Vec<Node>,
    text: String,
}

impl Node {
    // Attribute value.
    fn attr(&self, name: &str) -> Option<&str> {
        self.attrs
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.as_str())
    }

    // First child element with a name.
    fn child(&self, name: &str) -> Option<&Node> {
        self.children.iter().find(|child| child.name == name)
    }

    // Child elements with a name.
    fn children_named<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a Node> + 'a {
        self.children.iter().filter(move |child| child.name == name)
    }

    // Trimmed text of a child element.
    fn child_text(&self, name: &str) -> Option<String> {
        self.child(name).map(|child| child.text.trim().to_string())
    }

    // Integer text of a child element.
    fn child_int(&self, name: &str) -> Option<i64> {
        self.child_text(name)?.parse().ok()
    }
}

// XML parser over characters.
struct XmlParser {
    chars: Vec<char>,
    pos: usize,
}

impl XmlParser {
    // Error with character offset.
    fn error(&self, message: &str) -> ParseError {
        ParseError {
            offset: self.pos,
            message: message.to_string(),
        }
    }

    // Whether the input at the position starts with a string.
    fn starts_with(&self, text: &str) -> bool {
        text.chars()
            .enumerate()
            .all(|(index, c)| self.chars.get(self.pos + index) == Some(&c))
    }

    // Skip whitespace.
    fn skip_space(&mut self) {
        while self.chars.get(self.pos).is_some_and(|c| c.is_whitespace()) {
            self.pos += 1;
        }
    }

    // Skip declarations, comments, processing instructions, doctype.
    fn skip_misc(&mut self) -> Result<(), ParseError> {
        loop {
            self.skip_space();
            if self.starts_with("<!--") {
                self.skip_until("-->")?;
            } else if self.starts_with("<?") {
                self.skip_until("?>")?;
            } else if self.starts_with("<!DOCTYPE") {
                // Doctype may carry an internal subset in brackets.
                let mut depth = 0i32;
                while let Some(c) = self.chars.get(self.pos).copied() {
                    self.pos += 1;
                    match c {
                        '[' => depth += 1,
                        ']' => depth -= 1,
                        '>' if depth <= 0 => break,
                        _ => {}
                    }
                }
            } else {
                return Ok(());
            }
        }
    }

    // Skip through a terminator string.
    fn skip_until(&mut self, terminator: &str) -> Result<(), ParseError> {
        while self.pos < self.chars.len() {
            if self.starts_with(terminator) {
                self.pos += terminator.chars().count();
                return Ok(());
            }
            self.pos += 1;
        }
        Err(self.error("unterminated XML markup"))
    }

    // Element or attribute name, namespace prefix stripped.
    fn name(&mut self) -> Result<String, ParseError> {
        let start = self.pos;
        while let Some(c) = self.chars.get(self.pos).copied() {
            if c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | ':') {
                self.pos += 1;
            } else {
                break;
            }
        }
        if self.pos == start {
            return Err(self.error("expected XML name"));
        }
        let raw: String = self.chars[start..self.pos].iter().collect();
        Ok(raw.rsplit(':').next().unwrap().to_string())
    }

    // Quoted attribute value with entities decoded.
    fn attribute_value(&mut self) -> Result<String, ParseError> {
        let quote = self.chars.get(self.pos).copied();
        if quote != Some('"') && quote != Some('\'') {
            return Err(self.error("expected quoted attribute value"));
        }
        let quote = quote.unwrap();
        self.pos += 1;
        let mut value = String::new();
        while let Some(c) = self.chars.get(self.pos).copied() {
            if c == quote {
                self.pos += 1;
                return Ok(decode_entities(&value));
            }
            value.push(c);
            self.pos += 1;
        }
        Err(self.error("unterminated attribute value"))
    }

    // One element.
    fn element(&mut self) -> Result<Node, ParseError> {
        if self.chars.get(self.pos) != Some(&'<') {
            return Err(self.error("expected XML element"));
        }
        self.pos += 1;
        let mut node = Node {
            name: self.name()?,
            ..Node::default()
        };
        loop {
            self.skip_space();
            match self.chars.get(self.pos).copied() {
                Some('/') => {
                    self.pos += 1;
                    if self.chars.get(self.pos) != Some(&'>') {
                        return Err(self.error("expected /> in XML"));
                    }
                    self.pos += 1;
                    return Ok(node);
                }
                Some('>') => {
                    self.pos += 1;
                    break;
                }
                Some(_) => {
                    let key = self.name()?;
                    self.skip_space();
                    if self.chars.get(self.pos) != Some(&'=') {
                        return Err(self.error("expected = in XML attribute"));
                    }
                    self.pos += 1;
                    self.skip_space();
                    let value = self.attribute_value()?;
                    node.attrs.push((key, value));
                }
                None => return Err(self.error("unterminated XML element")),
            }
        }
        // Content: text, child elements, comments, CDATA.
        loop {
            match self.chars.get(self.pos).copied() {
                None => return Err(self.error("unterminated XML element")),
                Some('<') if self.starts_with("</") => {
                    self.pos += 2;
                    let closing = self.name()?;
                    self.skip_space();
                    if self.chars.get(self.pos) != Some(&'>') {
                        return Err(self.error("expected > in closing tag"));
                    }
                    self.pos += 1;
                    if closing != node.name {
                        return Err(self.error("mismatched XML closing tag"));
                    }
                    node.text = decode_entities(&node.text);
                    return Ok(node);
                }
                Some('<') if self.starts_with("<!--") || self.starts_with("<?") => {
                    self.skip_misc()?;
                }
                Some('<') if self.starts_with("<![CDATA[") => {
                    self.pos += "<![CDATA[".len();
                    let start = self.pos;
                    self.skip_until("]]>")?;
                    let end = self.pos - 3;
                    node.text.extend(&self.chars[start..end]);
                }
                Some('<') => {
                    let child = self.element()?;
                    node.children.push(child);
                }
                Some(c) => {
                    node.text.push(c);
                    self.pos += 1;
                }
            }
        }
    }

    // Whole document root element.
    fn document(mut self) -> Result<Node, ParseError> {
        // Byte order mark.
        if self.chars.first() == Some(&'\u{feff}') {
            self.pos += 1;
        }
        self.skip_misc()?;
        let root = self.element()?;
        self.skip_misc()?;
        if self.pos < self.chars.len() {
            return Err(self.error("trailing content after XML root"));
        }
        Ok(root)
    }
}

// Decode the predefined XML entities and numeric references.
fn decode_entities(text: &str) -> String {
    if !text.contains('&') {
        return text.to_string();
    }
    let mut out = String::new();
    let mut rest = text;
    while let Some(index) = rest.find('&') {
        out.push_str(&rest[..index]);
        let Some(end) = rest[index..].find(';') else {
            out.push_str(&rest[index..]);
            return out;
        };
        let entity = &rest[index + 1..index + end];
        match entity {
            "amp" => out.push('&'),
            "lt" => out.push('<'),
            "gt" => out.push('>'),
            "quot" => out.push('"'),
            "apos" => out.push('\''),
            _ => {
                let code = entity
                    .strip_prefix("#x")
                    .and_then(|hex| u32::from_str_radix(hex, 16).ok())
                    .or_else(|| entity.strip_prefix('#').and_then(|dec| dec.parse().ok()));
                match code.and_then(char::from_u32) {
                    Some(c) => out.push(c),
                    None => {
                        out.push('&');
                        out.push_str(entity);
                        out.push(';');
                    }
                }
            }
        }
        rest = &rest[index + end + 1..];
    }
    out.push_str(rest);
    out
}

// Tuplet bracket start: (number, bracket ratio if given).
type TupletStart = (Option<u32>, Option<(u32, u32)>);

// One open tuplet level.
struct OpenTuplet {
    number: Option<u32>,
    num: u32,
    den: u32,
    collected: Vec<Event>,
    // Explicit bracket bounds, versus inferred from ratio alone.
    explicit: bool,
}

// One parsed note element before emission.
struct ParsedNote {
    event: Event,
    chord: bool,
    grace: Option<GraceKind>,
    voice: String,
    tuplet_starts: Vec<TupletStart>,
    tuplet_stops: Vec<Option<u32>>,
    // Combined time-modification ratio over all open levels.
    ratio: Option<(u32, u32)>,
}

// Greatest common divisor.
fn gcd64(mut a: u64, mut b: u64) -> u64 {
    while b != 0 {
        let r = a % b;
        a = b;
        b = r;
    }
    if a == 0 { 1 } else { a }
}

// Reduced ratio from numerator and denominator.
fn reduce_ratio(num: u64, den: u64) -> (u32, u32) {
    let g = gcd64(num, den);
    ((num / g) as u32, (den / g) as u32)
}

// MusicXML interpretation state.
struct Interpreter {
    divisions: Option<u64>,
    marks: Vec<Mark>,
    // Current measure items tagged by voice segment key.
    measure: Vec<(String, Mark)>,
    current_voice: String,
    pending: Vec<Attachment>,
    grace: Option<(GraceKind, Vec<Event>)>,
    // Open tuplet levels, innermost last.
    tuplets: Vec<OpenTuplet>,
    multiple_rest: Option<u32>,
}

impl Interpreter {
    // Error without a useful offset.
    fn error(message: &str) -> ParseError {
        ParseError {
            offset: 0,
            message: message.to_string(),
        }
    }

    // Append a mark to the current measure under the current voice.
    fn push_measure(&mut self, mark: Mark) {
        self.measure.push((self.current_voice.clone(), mark));
    }

    // Emit an event into the current measure.
    fn emit(&mut self, event: Event) {
        self.push_measure(Mark::Event(event));
    }

    // Flush collected grace notes as one Grace event.
    fn flush_grace(&mut self) {
        if let Some((kind, events)) = self.grace.take()
            && !events.is_empty()
        {
            let event = Event::Grace { kind, events };
            match self.tuplets.last_mut() {
                Some(open) => open.collected.push(event),
                None => self.emit(event),
            }
        }
    }

    // Combined actual/normal ratio of all open tuplet levels.
    fn tuplet_product(&self) -> (u32, u32) {
        let mut num = 1u64;
        let mut den = 1u64;
        for open in &self.tuplets {
            num *= u64::from(open.num);
            den *= u64::from(open.den);
            let g = gcd64(num, den);
            num /= g;
            den /= g;
        }
        (num as u32, den as u32)
    }

    // Place an event in the innermost tuplet, or the measure.
    fn place(&mut self, event: Event) {
        match self.tuplets.last_mut() {
            Some(open) => open.collected.push(event),
            None => self.emit(event),
        }
    }

    // Close the innermost tuplet level into its parent.
    fn close_tuplet(&mut self) {
        if let Some(open) = self.tuplets.pop()
            && !open.collected.is_empty()
        {
            self.place(Event::Tuplet {
                num: open.num,
                den: open.den,
                events: open.collected,
            });
        }
    }

    // Flush all open tuplet levels, innermost first.
    fn flush_tuplet(&mut self) {
        while !self.tuplets.is_empty() {
            self.close_tuplet();
        }
    }

    // Emit a context event, closing grace and tuplet first.
    fn emit_context(&mut self, event: Event) {
        self.flush_grace();
        self.flush_tuplet();
        self.emit(event);
    }

    // Attach pending direction attachments to an event.
    fn take_pending(&mut self, event: &mut Event) {
        let attachments = match event {
            Event::Note { attachments, .. }
            | Event::Chord { attachments, .. }
            | Event::Rest { attachments, .. }
            | Event::Spacer { attachments, .. }
            | Event::MultiMeasureRest { attachments, .. } => attachments,
            _ => return,
        };
        let mut pending = std::mem::take(&mut self.pending);
        pending.append(attachments);
        *attachments = pending;
    }

    // Last emitted note-like event, for chord merging.
    fn last_event_mut(&mut self) -> Option<&mut Event> {
        if let Some((_, events)) = &mut self.grace
            && let Some(event) = events.last_mut()
        {
            return Some(event);
        }
        for open in self.tuplets.iter_mut().rev() {
            if let Some(event) = open.collected.last_mut() {
                return Some(event);
            }
        }
        self.measure
            .iter_mut()
            .rev()
            .find_map(|(_, mark)| match mark {
                Mark::Event(event) => Some(event),
                _ => None,
            })
    }

    // Emit one parsed note, handling grace, chord, and tuplet
    // collection.
    fn emit_note(&mut self, parsed: ParsedNote) -> Result<(), ParseError> {
        self.current_voice = parsed.voice.clone();
        if let Some(kind) = parsed.grace {
            let mut event = parsed.event;
            if parsed.chord {
                self.merge_chord(event)?;
            } else {
                self.take_pending(&mut event);
                match &mut self.grace {
                    Some((_, events)) => events.push(event),
                    None => self.grace = Some((kind, vec![event])),
                }
            }
            return Ok(());
        }
        self.flush_grace();
        let mut event = parsed.event;
        if parsed.chord {
            // Chord notes join the previous note; tuplet bounds on
            // the chord were carried by its first note.
            return self.merge_chord(event);
        }
        self.take_pending(&mut event);
        // Tuplet collection over the open-level stack.
        let ratio = parsed
            .ratio
            .filter(|(actual, normal)| actual != normal)
            .map(|(actual, normal)| {
                let g = gcd64(u64::from(actual), u64::from(normal)) as u32;
                (actual / g, normal / g)
            });
        if !parsed.tuplet_starts.is_empty() {
            for (index, (number, bracket)) in parsed.tuplet_starts.iter().enumerate() {
                // A start reusing an open level's number ends that
                // level first: sequential tuplets share a number,
                // nested tuplets carry distinct numbers.
                if let Some(number) = number
                    && let Some(position) = self
                        .tuplets
                        .iter()
                        .position(|open| open.number == Some(*number))
                {
                    while self.tuplets.len() > position {
                        self.close_tuplet();
                    }
                }
                // An unnumbered start that does not nest by ratio
                // ends the open tuplet, as in single-level files.
                if number.is_none()
                    && !self.tuplets.is_empty()
                    && bracket.is_none_or(|(num, den)| {
                        let product = self.tuplet_product();
                        ratio
                            != Some(reduce_ratio(
                                u64::from(product.0) * u64::from(num),
                                u64::from(product.1) * u64::from(den),
                            ))
                    })
                {
                    self.flush_tuplet();
                }
                let (num, den) = match bracket {
                    Some(ratio) => *ratio,
                    None => {
                        // Derive this level from the combined
                        // time-modification over the levels below.
                        let product = self.tuplet_product();
                        let Some(combined) = ratio else {
                            return Err(Self::error("tuplet notation without time-modification"));
                        };
                        if index + 1 != parsed.tuplet_starts.len() {
                            return Err(Self::error(
                                "nested tuplet notation without bracket ratio",
                            ));
                        }
                        reduce_ratio(
                            u64::from(combined.0) * u64::from(product.1),
                            u64::from(combined.1) * u64::from(product.0),
                        )
                    }
                };
                if num == 0 || den == 0 {
                    return Err(Self::error("invalid tuplet ratio"));
                }
                self.tuplets.push(OpenTuplet {
                    number: *number,
                    num,
                    den,
                    collected: Vec::new(),
                    explicit: true,
                });
            }
        } else {
            // A combined ratio beyond the open levels infers a
            // nested level without bracket notation, when the
            // extra factor is a tuplet ratio proper (more notes
            // in the time of fewer). Any other ratio change
            // closes inferred levels first, so sequential
            // bracketless tuplets stay sequential.
            let deeper = ratio.and_then(|combined| {
                let product = self.tuplet_product();
                if combined == product {
                    return None;
                }
                let (num, den) = reduce_ratio(
                    u64::from(combined.0) * u64::from(product.1),
                    u64::from(combined.1) * u64::from(product.0),
                );
                (num > den && den > 1).then_some((num, den))
            });
            if deeper.is_none() {
                while self.tuplets.last().is_some_and(|open| !open.explicit)
                    && ratio != Some(self.tuplet_product())
                {
                    self.close_tuplet();
                }
            }
            match ratio {
                Some(combined) if combined != self.tuplet_product() => {
                    let (num, den) = match deeper {
                        Some(level) => level,
                        None => {
                            // Ratio unrelated to the open explicit
                            // levels: they ended without a stop.
                            self.flush_tuplet();
                            combined
                        }
                    };
                    self.tuplets.push(OpenTuplet {
                        number: None,
                        num,
                        den,
                        collected: Vec::new(),
                        explicit: false,
                    });
                }
                _ => {}
            }
        }
        self.place(event);
        // Bracket stops close levels innermost first.
        for stop in &parsed.tuplet_stops {
            match stop {
                Some(number) => {
                    let Some(position) = self
                        .tuplets
                        .iter()
                        .rposition(|open| open.number == Some(*number))
                    else {
                        return Err(Self::error("tuplet stop without matching start"));
                    };
                    while self.tuplets.len() > position {
                        self.close_tuplet();
                    }
                }
                None => {
                    if self.tuplets.is_empty() {
                        return Err(Self::error("tuplet stop without matching start"));
                    }
                    self.close_tuplet();
                }
            }
        }
        Ok(())
    }

    // Merge a chord note into the previous note event.
    fn merge_chord(&mut self, event: Event) -> Result<(), ParseError> {
        let Event::Note {
            pitch,
            tie,
            attachments,
            ..
        } = event
        else {
            return Err(Self::error("chord element on a rest"));
        };
        let Some(previous) = self.last_event_mut() else {
            return Err(Self::error("chord note with no preceding note"));
        };
        match previous {
            Event::Note {
                pitch: first_pitch,
                duration,
                tie: first_tie,
                attachments: first_attachments,
            } => {
                let notes = vec![
                    ChordNote {
                        pitch: *first_pitch,
                        tie: *first_tie,
                    },
                    ChordNote { pitch, tie },
                ];
                let mut merged_attachments = std::mem::take(first_attachments);
                merged_attachments.extend(attachments);
                *previous = Event::Chord {
                    notes,
                    duration: *duration,
                    tie: false,
                    attachments: merged_attachments,
                };
            }
            Event::Chord {
                notes,
                attachments: chord_attachments,
                ..
            } => {
                notes.push(ChordNote { pitch, tie });
                chord_attachments.extend(attachments);
            }
            _ => return Err(Self::error("chord note after a non-note event")),
        }
        Ok(())
    }

    // Sounding duration from a duration element value.
    fn sounding(&self, value: i64) -> Result<Duration, ParseError> {
        let divisions = self
            .divisions
            .ok_or_else(|| Self::error("note duration before divisions"))?;
        if value < 0 {
            return Err(Self::error("negative note duration"));
        }
        // Duration counts divisions per quarter note.
        Ok(Duration::new(value as u32, (divisions * 4) as u32))
    }

    // Attributes element: divisions, key, time, clef.
    fn attributes(&mut self, node: &Node) -> Result<(), ParseError> {
        for child in &node.children {
            match child.name.as_str() {
                "divisions" => {
                    let value: i64 = child
                        .text
                        .trim()
                        .parse()
                        .map_err(|_| Self::error("invalid divisions"))?;
                    if value <= 0 {
                        return Err(Self::error("invalid divisions"));
                    }
                    self.divisions = Some(value as u64);
                }
                "key" => {
                    let fifths = child
                        .child_int("fifths")
                        .ok_or_else(|| Self::error("key without fifths"))?
                        as i32;
                    let mode = match child.child_text("mode").as_deref() {
                        None | Some("major") => Mode::Major,
                        Some("minor") => Mode::Minor,
                        Some("ionian") => Mode::Ionian,
                        Some("dorian") => Mode::Dorian,
                        Some("phrygian") => Mode::Phrygian,
                        Some("lydian") => Mode::Lydian,
                        Some("mixolydian") => Mode::Mixolydian,
                        Some("aeolian") => Mode::Aeolian,
                        Some("locrian") => Mode::Locrian,
                        Some(other) => {
                            return Err(Self::error(&format!("unsupported key mode {other}")));
                        }
                    };
                    let pitch = key_tonic(fifths, mode)
                        .ok_or_else(|| Self::error("key fifths out of range"))?;
                    self.emit_context(Event::Key { pitch, mode });
                }
                "time" => {
                    if let Some(symbol) = child.attr("symbol")
                        && child.child("beats").is_none()
                    {
                        let (num, den) = match symbol {
                            "common" => (4, 4),
                            "cut" => (2, 2),
                            _ => return Err(Self::error("unsupported time symbol")),
                        };
                        self.emit_context(Event::Time { num, den });
                        continue;
                    }
                    let beats: Vec<&Node> = child.children_named("beats").collect();
                    let beat_types: Vec<&Node> = child.children_named("beat-type").collect();
                    if beats.len() != 1 || beat_types.len() != 1 {
                        return Err(Self::error("compound time signature is undefined"));
                    }
                    let num: u32 = beats[0]
                        .text
                        .split('+')
                        .map(|part| part.trim().parse::<u32>())
                        .sum::<Result<u32, _>>()
                        .map_err(|_| Self::error("invalid beats"))?;
                    let den: u32 = beat_types[0]
                        .text
                        .trim()
                        .parse()
                        .map_err(|_| Self::error("invalid beat-type"))?;
                    if num == 0 || den == 0 {
                        return Err(Self::error("invalid time signature"));
                    }
                    self.emit_context(Event::Time { num, den });
                }
                "clef" => {
                    let sign = child
                        .child_text("sign")
                        .ok_or_else(|| Self::error("clef without sign"))?;
                    let line = child.child_int("line");
                    let name = match (sign.as_str(), line) {
                        ("G", Some(2)) | ("G", None) => "treble",
                        ("F", Some(4)) | ("F", None) => "bass",
                        ("C", Some(1)) => "soprano",
                        ("C", Some(2)) => "mezzosoprano",
                        ("C", Some(3)) => "alto",
                        ("C", Some(4)) => "tenor",
                        ("F", Some(3)) => "baritone",
                        ("percussion", _) => "percussion",
                        ("TAB", _) => "tab",
                        _ => return Err(Self::error("unsupported clef sign/line")),
                    };
                    let mut name = name.to_string();
                    match child.child_int("clef-octave-change") {
                        Some(-1) => name.push_str("_8"),
                        Some(1) => name.push_str("^8"),
                        Some(_) => return Err(Self::error("unsupported clef octave change")),
                        None => {}
                    }
                    self.emit_context(Event::Clef(name));
                }
                "transpose" => {
                    // Zero transposition is no transposition;
                    // a real transposition needs a written/
                    // sounding pitch distinction, undefined here.
                    let nonzero = ["diatonic", "chromatic", "octave-change"]
                        .iter()
                        .any(|name| child.child_int(name).is_some_and(|value| value != 0))
                        || child.child("double").is_some();
                    if nonzero {
                        return Err(Self::error("MusicXML transposition is undefined"));
                    }
                }
                "measure-style" => {
                    if let Some(count) = child.child_int("multiple-rest") {
                        self.multiple_rest = Some(count.max(1) as u32);
                    }
                }
                "staff-details" | "part-symbol" | "instruments" | "directive" => {}
                _ => {}
            }
        }
        Ok(())
    }

    // Direction element: dynamics, wedge, words, metronome,
    // segno/coda, rehearsal. Words in a direction that also
    // carries a metronome (in any of its direction-type elements)
    // or a sound tempo are tempo text, not a text attachment;
    // words alone are a text attachment on the next note.
    fn direction(&mut self, node: &Node) -> Result<(), ParseError> {
        let placement = node.attr("placement");
        let text_direction = match placement {
            Some("below") => Direction::Down,
            Some("above") => Direction::Up,
            _ => Direction::Neutral,
        };
        // Items in encounter order; words stay undecided until the
        // whole direction is scanned for a metronome.
        enum Item {
            Attach(Attachment),
            Words(String),
            Ottava(i32),
        }
        let mut items: Vec<Item> = Vec::new();
        let mut metronome: Option<(Duration, u32)> = None;
        for direction_type in node.children_named("direction-type") {
            for child in &direction_type.children {
                match child.name.as_str() {
                    "dynamics" => {
                        for dynamic in &child.children {
                            let name = if dynamic.name == "other-dynamics" {
                                dynamic.text.trim().to_string()
                            } else {
                                dynamic.name.clone()
                            };
                            items.push(Item::Attach(Attachment::Dynamic(name)));
                        }
                    }
                    "wedge" => items.push(Item::Attach(match child.attr("type") {
                        Some("crescendo") => Attachment::CrescendoStart,
                        Some("diminuendo") => Attachment::DecrescendoStart,
                        Some("stop") => Attachment::HairpinEnd,
                        _ => return Err(Self::error("unsupported wedge type")),
                    })),
                    "words" => items.push(Item::Words(child.text.trim().to_string())),
                    "metronome" => {
                        // Metronome-note form (note relations) has
                        // no beat unit; it is undefined here.
                        let beat_unit = child
                            .child_text("beat-unit")
                            .ok_or_else(|| Self::error("metronome without beat-unit"))?;
                        let dots = child.children_named("beat-unit-dot").count();
                        let duration = type_duration(&beat_unit, dots)
                            .ok_or_else(|| Self::error("unsupported metronome beat-unit"))?;
                        let bpm: u32 = child
                            .child_text("per-minute")
                            .and_then(|text| text.parse().ok())
                            .ok_or_else(|| Self::error("metronome without per-minute"))?;
                        metronome = Some((duration, bpm));
                    }
                    "segno" | "coda" => items.push(Item::Attach(Attachment::Articulation {
                        name: child.name.clone(),
                        direction: Direction::Neutral,
                    })),
                    "pedal" => items.push(Item::Attach(match child.attr("type") {
                        Some("start") => Attachment::PedalStart,
                        Some("stop") => Attachment::PedalEnd,
                        // change/discontinue/resume and sostenuto
                        // have no neutral form yet.
                        _ => {
                            return Err(Self::error("unsupported pedal type is undefined"));
                        }
                    })),
                    "octave-shift" => {
                        let size: i32 = child
                            .attr("size")
                            .and_then(|size| size.parse().ok())
                            .unwrap_or(8);
                        let octaves = match (child.attr("type"), size) {
                            (Some("down"), 8) => 1,
                            (Some("down"), 15) => 2,
                            (Some("up"), 8) => -1,
                            (Some("up"), 15) => -2,
                            (Some("stop"), _) => 0,
                            _ => {
                                return Err(Self::error("unsupported octave-shift is undefined"));
                            }
                        };
                        items.push(Item::Ottava(octaves));
                    }
                    // Dashes/bracket spans; continue is a span
                    // interior marker, no event.
                    "dashes" | "bracket" => {
                        let number = child
                            .attr("number")
                            .and_then(|value| value.parse::<u32>().ok());
                        // line-end="none" is the unspecified
                        // neutral form.
                        let line_end = child
                            .attr("line-end")
                            .filter(|value| *value != "none")
                            .map(str::to_string);
                        let attachment = match (child.name.as_str(), child.attr("type")) {
                            (_, Some("continue")) => None,
                            ("dashes", Some("start")) => Some(Attachment::DashesStart { number }),
                            ("dashes", Some("stop")) => Some(Attachment::DashesEnd { number }),
                            ("bracket", Some("start")) => {
                                Some(Attachment::BracketStart { number, line_end })
                            }
                            ("bracket", Some("stop")) => {
                                Some(Attachment::BracketEnd { number, line_end })
                            }
                            _ => {
                                return Err(Self::error(
                                    "unsupported dashes/bracket type is undefined",
                                ));
                            }
                        };
                        if let Some(attachment) = attachment {
                            items.push(Item::Attach(attachment));
                        }
                    }
                    "rehearsal" => items.push(Item::Attach(Attachment::Text {
                        direction: text_direction,
                        text: child.text.trim().to_string(),
                    })),
                    other => {
                        return Err(Self::error(&format!(
                            "unsupported direction type {other} is undefined"
                        )));
                    }
                }
            }
        }
        // Sound tempo without a metronome still makes the words
        // tempo text; its beat unit is the quarter note.
        let sound_bpm = match node.child("sound").and_then(|sound| sound.attr("tempo")) {
            Some(tempo) => {
                let value: f64 = tempo
                    .parse()
                    .map_err(|_| Self::error("invalid sound tempo"))?;
                if value.fract() != 0.0 || value <= 0.0 {
                    return Err(Self::error("non-integral sound tempo is undefined"));
                }
                Some(value as u32)
            }
            None => None,
        };
        let is_tempo = metronome.is_some() || sound_bpm.is_some();
        let mut words: Vec<String> = Vec::new();
        for item in items {
            match item {
                Item::Attach(attachment) => self.pending.push(attachment),
                Item::Ottava(octaves) => self.emit_context(Event::Ottava(octaves)),
                Item::Words(text) => {
                    if is_tempo {
                        words.push(text);
                    } else {
                        self.pending.push(Attachment::Text {
                            direction: text_direction,
                            text,
                        });
                    }
                }
            }
        }
        if is_tempo {
            let text = (!words.is_empty()).then(|| words.join(" "));
            let (duration, bpm) = match metronome {
                Some((duration, bpm)) => (Some(duration), Some(bpm)),
                None => (None, sound_bpm),
            };
            self.emit_context(Event::Tempo {
                text,
                duration,
                bpm,
            });
        }
        Ok(())
    }

    // Barline element: repeat, ending, or explicit bar style.
    fn barline(&mut self, node: &Node) -> Result<(), ParseError> {
        self.flush_grace();
        self.flush_tuplet();
        let repeat = node.child("repeat");
        let repeat_direction = repeat.and_then(|repeat| repeat.attr("direction"));
        let repeat_count = repeat
            .and_then(|repeat| repeat.attr("times"))
            .and_then(|times| times.parse::<u32>().ok());
        if let Some(ending) = node.child("ending") {
            match ending.attr("type") {
                Some("start") => {
                    let number: u32 = ending
                        .attr("number")
                        .and_then(|number| number.split(',').next())
                        .and_then(|number| number.trim().parse().ok())
                        .ok_or_else(|| Self::error("ending without number"))?;
                    self.push_measure(Mark::EndingStart(number));
                }
                Some("stop") | Some("discontinue") => {
                    self.push_measure(Mark::EndingEnd {
                        repeat: repeat_direction == Some("backward"),
                        count: repeat_count,
                    });
                }
                _ => return Err(Self::error("unsupported ending type")),
            }
            return Ok(());
        }
        match repeat_direction {
            Some("forward") => {
                self.push_measure(Mark::RepeatStart {
                    count: repeat_count.unwrap_or(2),
                });
                return Ok(());
            }
            Some("backward") => {
                self.push_measure(Mark::RepeatEnd {
                    count: repeat_count,
                });
                return Ok(());
            }
            Some(_) => return Err(Self::error("unsupported repeat direction")),
            None => {}
        }
        if let Some(style) = node.child_text("bar-style") {
            if style == "regular" {
                self.emit(Event::BarCheck);
                return Ok(());
            }
            let kind = match style.as_str() {
                "light-light" => "|",
                "light-heavy" => "|.",
                "heavy-light" => ".|",
                "heavy-heavy" => "||",
                "none" => return Ok(()),
                _ => return Err(Self::error("unsupported bar style")),
            };
            self.emit(Event::BarLine(kind.to_string()));
        }
        Ok(())
    }

    // Notations element into attachments and tuplet bounds.
    fn notations(
        node: &Node,
        attachments: &mut Vec<Attachment>,
        tuplet_starts: &mut Vec<TupletStart>,
        tuplet_stops: &mut Vec<Option<u32>>,
    ) -> Result<(), ParseError> {
        for child in &node.children {
            match child.name.as_str() {
                "tied" => {}
                "slur" => match child.attr("type") {
                    Some("start") => attachments.push(Attachment::SlurStart),
                    Some("stop") => attachments.push(Attachment::SlurEnd),
                    _ => {}
                },
                "tuplet" => {
                    let number = child
                        .attr("number")
                        .and_then(|number| number.parse::<u32>().ok());
                    match child.attr("type") {
                        Some("start") => {
                            // Bracket ratio from tuplet-actual and
                            // tuplet-normal, when both are given.
                            let actual = child
                                .child("tuplet-actual")
                                .and_then(|actual| actual.child_int("tuplet-number"));
                            let normal = child
                                .child("tuplet-normal")
                                .and_then(|normal| normal.child_int("tuplet-number"));
                            let bracket = match (actual, normal) {
                                (Some(actual), Some(normal)) if actual > 0 && normal > 0 => {
                                    Some((actual as u32, normal as u32))
                                }
                                _ => None,
                            };
                            tuplet_starts.push((number, bracket));
                        }
                        Some("stop") => tuplet_stops.push(number),
                        _ => {}
                    }
                }
                "fermata" => attachments.push(Attachment::Articulation {
                    name: if child.text.trim() == "inverted" {
                        "invertedfermata".to_string()
                    } else {
                        "fermata".to_string()
                    },
                    direction: placement_direction(child.attr("placement")),
                }),
                "arpeggiate" => attachments.push(Attachment::Articulation {
                    name: "arpeggio".to_string(),
                    direction: placement_direction(child.attr("placement")),
                }),
                "articulations" => {
                    let direction = placement_direction(child.attr("placement"));
                    for articulation in &child.children {
                        let name = match articulation.name.as_str() {
                            "breath-mark" => "breath".to_string(),
                            "other-articulation" => articulation.text.trim().to_string(),
                            "staccato" => "staccato".to_string(),
                            "staccatissimo" => "staccatissimo".to_string(),
                            "accent" => "accent".to_string(),
                            "tenuto" => "tenuto".to_string(),
                            "strong-accent" => "marcato".to_string(),
                            "detached-legato" => "portato".to_string(),
                            "spiccato" => "staccato".to_string(),
                            _ => {
                                return Err(Self::error(&format!(
                                    "unsupported articulation {}",
                                    articulation.name
                                )));
                            }
                        };
                        attachments.push(Attachment::Articulation { name, direction });
                    }
                }
                "ornaments" => {
                    let direction = placement_direction(child.attr("placement"));
                    for ornament in &child.children {
                        // Wavy line bounds an extended trill span.
                        if ornament.name == "wavy-line" {
                            match ornament.attr("type") {
                                Some("start") => {
                                    // A trill-mark just read is the
                                    // span start, not a plain trill.
                                    if matches!(
                                        attachments.last(),
                                        Some(Attachment::Articulation { name, .. })
                                            if name == "trill"
                                    ) {
                                        attachments.pop();
                                    }
                                    attachments.push(Attachment::TrillStart);
                                }
                                Some("stop") => attachments.push(Attachment::TrillEnd),
                                // Span interior marker, no event.
                                Some("continue") => {}
                                _ => {
                                    return Err(Self::error("unsupported wavy-line type"));
                                }
                            }
                            continue;
                        }
                        let name = match ornament.name.as_str() {
                            "other-ornament" => ornament.text.trim().to_string(),
                            "trill-mark" => "trill".to_string(),
                            "mordent" => "mordent".to_string(),
                            "inverted-mordent" => "prall".to_string(),
                            "turn" => "turn".to_string(),
                            "inverted-turn" => "reverseturn".to_string(),
                            _ => {
                                return Err(Self::error(&format!(
                                    "unsupported ornament {}",
                                    ornament.name
                                )));
                            }
                        };
                        attachments.push(Attachment::Articulation { name, direction });
                    }
                }
                "technical" => {
                    let direction = placement_direction(child.attr("placement"));
                    for technical in &child.children {
                        match technical.name.as_str() {
                            "fingering" => {
                                let digit: u8 = technical
                                    .text
                                    .trim()
                                    .parse()
                                    .map_err(|_| Self::error("invalid fingering"))?;
                                attachments.push(Attachment::Fingering(digit));
                            }
                            "other-technical" => {
                                attachments.push(Attachment::Articulation {
                                    name: technical.text.trim().to_string(),
                                    direction,
                                });
                            }
                            "up-bow" | "down-bow" | "open-string" | "thumb-position" | "heel"
                            | "toe" | "harmonic" | "stopped" | "snap-pizzicato" => {
                                let name = match technical.name.as_str() {
                                    "up-bow" => "upbow",
                                    "down-bow" => "downbow",
                                    "open-string" => "open",
                                    "thumb-position" => "thumb",
                                    "snap-pizzicato" => "snap",
                                    other => other,
                                };
                                attachments.push(Attachment::Articulation {
                                    name: name.to_string(),
                                    direction,
                                });
                            }
                            _ => {
                                return Err(Self::error(&format!(
                                    "unsupported technical notation {}",
                                    technical.name
                                )));
                            }
                        }
                    }
                }
                "glissando" | "slide" | "non-arpeggiate" => {
                    return Err(Self::error("glissando/arpeggio notation is undefined"));
                }
                _ => {}
            }
        }
        Ok(())
    }

    // One note element.
    fn note(&mut self, node: &Node) -> Result<(), ParseError> {
        if node.child("lyric").is_some() {
            return Err(Self::error("MusicXML lyrics are undefined"));
        }
        if node.child("cue").is_some() {
            // Cue notes sound in another part; the neutral form
            // has no cue flag, so they are not silently read as
            // ordinary notes.
            return Err(Self::error("MusicXML cue notes are undefined"));
        }
        if let Some(staff) = node.child_int("staff")
            && staff != 1
        {
            return Err(Self::error("multiple MusicXML staves are undefined"));
        }
        let grace = node.child("grace").map(|grace| {
            if grace.attr("slash") == Some("yes") {
                GraceKind::Acciaccatura
            } else {
                GraceKind::Grace
            }
        });
        let chord = node.child("chord").is_some();
        let voice = node.child_text("voice").unwrap_or_else(|| "1".to_string());
        // Time modification ratio.
        let ratio = match node.child("time-modification") {
            Some(modification) => {
                let actual = modification.child_int("actual-notes");
                let normal = modification.child_int("normal-notes");
                match (actual, normal) {
                    (Some(actual), Some(normal)) if actual > 0 && normal > 0 => {
                        Some((actual as u32, normal as u32))
                    }
                    _ => return Err(Self::error("invalid time-modification")),
                }
            }
            None => None,
        };
        // Nominal duration: grace from type, otherwise sounding
        // duration scaled back by the tuplet ratio.
        let duration = if grace.is_some() {
            let note_type = node
                .child_text("type")
                .unwrap_or_else(|| "eighth".to_string());
            let dots = node.children_named("dot").count();
            type_duration(&note_type, dots)
                .ok_or_else(|| Self::error("unsupported grace note type"))?
        } else {
            let value = node
                .child_int("duration")
                .ok_or_else(|| Self::error("note without duration"))?;
            let sounding = self.sounding(value)?;
            match ratio {
                Some((actual, normal)) if actual != normal => {
                    Duration::new(sounding.num * actual, sounding.den * normal)
                }
                _ => sounding,
            }
        };
        let tie = node
            .children_named("tie")
            .any(|tie| tie.attr("type") == Some("start"))
            || node.children_named("notations").any(|notations| {
                notations
                    .children_named("tied")
                    .any(|tied| tied.attr("type") == Some("start"))
                    && node.child("tie").is_none()
            });
        let mut attachments = Vec::new();
        let mut tuplet_starts = Vec::new();
        let mut tuplet_stops = Vec::new();
        for notations in node.children_named("notations") {
            Self::notations(
                notations,
                &mut attachments,
                &mut tuplet_starts,
                &mut tuplet_stops,
            )?;
        }
        for beam in node.children_named("beam") {
            if beam.attr("number").is_none_or(|number| number == "1") {
                match beam.text.trim() {
                    "begin" => attachments.push(Attachment::BeamStart),
                    "end" => attachments.push(Attachment::BeamEnd),
                    _ => {}
                }
            }
        }
        let event = if let Some(pitch_node) = node.child("pitch") {
            let step = match pitch_node.child_text("step").as_deref() {
                Some("C") => Step::C,
                Some("D") => Step::D,
                Some("E") => Step::E,
                Some("F") => Step::F,
                Some("G") => Step::G,
                Some("A") => Step::A,
                Some("B") => Step::B,
                _ => return Err(Self::error("pitch without valid step")),
            };
            let alter = pitch_node.child_int("alter").unwrap_or(0) as i32;
            let octave = pitch_node
                .child_int("octave")
                .ok_or_else(|| Self::error("pitch without octave"))?
                as i32;
            Event::Note {
                pitch: Pitch {
                    step,
                    alter,
                    octave,
                },
                duration,
                tie,
                attachments,
            }
        } else if let Some(rest) = node.child("rest") {
            if rest.attr("measure") == Some("yes") {
                let count = self.multiple_rest.take().unwrap_or(1);
                Event::MultiMeasureRest {
                    duration: Duration::new(duration.num * count, duration.den),
                    attachments,
                }
            } else if node.attr("print-object") == Some("no") {
                Event::Spacer {
                    duration,
                    attachments,
                }
            } else {
                Event::Rest {
                    duration,
                    attachments,
                }
            }
        } else if node.child("unpitched").is_some() {
            return Err(Self::error("unpitched MusicXML notes are undefined"));
        } else {
            return Err(Self::error("note without pitch or rest"));
        };
        self.emit_note(ParsedNote {
            event,
            chord,
            grace,
            voice,
            tuplet_starts,
            tuplet_stops,
            ratio,
        })
    }

    // One measure element into global marks. Returns whether the
    // measure ended with an explicit barline/repeat marker, so no
    // bar check separator is needed after it.
    fn measure(&mut self, node: &Node) -> Result<bool, ParseError> {
        self.measure.clear();
        self.current_voice = "1".to_string();
        for child in &node.children {
            match child.name.as_str() {
                "note" => self.note(child)?,
                "attributes" => self.attributes(child)?,
                "direction" => self.direction(child)?,
                "barline" => self.barline(child)?,
                "backup" => {
                    self.flush_grace();
                    self.flush_tuplet();
                    // Next note's voice selects its branch.
                    self.current_voice = String::new();
                }
                "forward" => {
                    let value = child
                        .child_int("duration")
                        .ok_or_else(|| Self::error("forward without duration"))?;
                    let duration = self.sounding(value)?;
                    if let Some(voice) = child.child_text("voice") {
                        self.current_voice = voice;
                    }
                    self.flush_grace();
                    self.flush_tuplet();
                    let mut event = Event::Spacer {
                        duration,
                        attachments: Vec::new(),
                    };
                    self.take_pending(&mut event);
                    self.emit(event);
                }
                "print" => {
                    if child.attr("new-page") == Some("yes") {
                        self.emit_context(Event::PageBreak);
                    } else if child.attr("new-system") == Some("yes") {
                        self.emit_context(Event::LineBreak);
                    }
                }
                "harmony" => return Err(Self::error("MusicXML harmony is undefined")),
                "figured-bass" => {
                    return Err(Self::error("MusicXML figured bass is undefined"));
                }
                "sound" | "listening" | "grouping" | "link" | "bookmark" => {}
                _ => {}
            }
        }
        self.flush_grace();
        self.flush_tuplet();
        if !self.pending.is_empty() {
            // Directions with no following note in the measure
            // carry to the next measure.
        }
        let implicit = node.attr("implicit") == Some("yes");
        let items = std::mem::take(&mut self.measure);
        // Voices that carry note-like events, in first-use order.
        let mut voices: Vec<String> = Vec::new();
        for (voice, mark) in &items {
            if let Mark::Event(event) = mark
                && is_note_like(event)
                && !voices.contains(voice)
            {
                voices.push(voice.clone());
            }
        }
        let ended_with_marker = matches!(
            items.last().map(|(_, mark)| mark),
            Some(
                Mark::RepeatEnd { .. }
                    | Mark::EndingEnd { .. }
                    | Mark::Event(Event::BarLine(_) | Event::BarCheck)
            )
        );
        if voices.len() <= 1 {
            let mut events: Vec<Mark> = items.into_iter().map(|(_, mark)| mark).collect();
            if implicit {
                insert_partial(&mut events);
            }
            self.marks.extend(events);
            return Ok(ended_with_marker);
        }
        // Multiple voices: leading context and markers stay outside,
        // note events group into simultaneous branches by voice.
        let mut branches: Vec<Vec<Event>> = voices.iter().map(|_| Vec::new()).collect();
        let mut prefix: Vec<Mark> = Vec::new();
        let mut suffix: Vec<Mark> = Vec::new();
        let mut started = false;
        for (voice, mark) in items {
            match mark {
                Mark::Event(event) => {
                    if !started && !is_note_like(&event) {
                        prefix.push(Mark::Event(event));
                    } else {
                        started = true;
                        let index = voices.iter().position(|v| v == &voice).unwrap_or(0);
                        branches[index].push(event);
                    }
                }
                marker => {
                    if started {
                        suffix.push(marker);
                    } else {
                        prefix.push(marker);
                    }
                }
            }
        }
        if implicit {
            // Pickup length from the first branch.
            let total = branches[0]
                .iter()
                .fold(Duration::new(0, 1), |total, event| {
                    let duration = sounding_duration(event);
                    Duration::new(
                        total.num * duration.den + duration.num * total.den,
                        total.den * duration.den,
                    )
                });
            if total.num > 0 {
                prefix.push(Mark::Event(Event::Partial(total)));
            }
        }
        self.marks.extend(prefix);
        self.marks.push(Mark::Event(Event::Simultaneous(branches)));
        self.marks.extend(suffix);
        Ok(ended_with_marker)
    }
}

// Whether an event is note-like for voice grouping.
fn is_note_like(event: &Event) -> bool {
    matches!(
        event,
        Event::Note { .. }
            | Event::Chord { .. }
            | Event::Rest { .. }
            | Event::Spacer { .. }
            | Event::MultiMeasureRest { .. }
            | Event::Tuplet { .. }
            | Event::Grace { .. }
            | Event::Simultaneous(_)
    )
}

// Insert a Partial event for an implicit measure, with the
// measure's sounding length, before its first note-like event.
fn insert_partial(marks: &mut Vec<Mark>) {
    let total = marks.iter().fold(Duration::new(0, 1), |total, mark| {
        if let Mark::Event(event) = mark {
            let duration = sounding_duration(event);
            Duration::new(
                total.num * duration.den + duration.num * total.den,
                total.den * duration.den,
            )
        } else {
            total
        }
    });
    if total.num == 0 {
        return;
    }
    let position = marks
        .iter()
        .position(|mark| matches!(mark, Mark::Event(event) if is_note_like(event)))
        .unwrap_or(marks.len());
    marks.insert(position, Mark::Event(Event::Partial(total)));
}

// Placement attribute to direction.
fn placement_direction(placement: Option<&str>) -> Direction {
    match placement {
        Some("above") => Direction::Up,
        Some("below") => Direction::Down,
        _ => Direction::Neutral,
    }
}

// Symbolic note type and dots to duration.
fn type_duration(note_type: &str, dots: usize) -> Option<Duration> {
    let base = match note_type {
        "maxima" => Duration::new(8, 1),
        "long" => Duration::new(4, 1),
        "breve" => Duration::new(2, 1),
        "whole" => Duration::new(1, 1),
        "half" => Duration::new(1, 2),
        "quarter" => Duration::new(1, 4),
        "eighth" => Duration::new(1, 8),
        "16th" => Duration::new(1, 16),
        "32nd" => Duration::new(1, 32),
        "64th" => Duration::new(1, 64),
        "128th" => Duration::new(1, 128),
        "256th" => Duration::new(1, 256),
        "512th" => Duration::new(1, 512),
        "1024th" => Duration::new(1, 1024),
        _ => return None,
    };
    let mut value = base;
    let mut dot = base;
    for _ in 0..dots {
        dot = Duration::new(dot.num, dot.den * 2);
        value = Duration::new(
            value.num * dot.den + dot.num * value.den,
            value.den * dot.den,
        );
    }
    Some(value)
}

/// Parse a MusicXML score-partwise document into the neutral form.
///
/// Divisions and tuplet time-modification are resolved into
/// nominal durations, tie starts become tie flags, and voices
/// separated by backup become simultaneous branches.
pub fn parse_musicxml(source: &str) -> Result<Music, ParseError> {
    let root = XmlParser {
        chars: source.chars().collect(),
        pos: 0,
    }
    .document()?;
    if root.name != "score-partwise" {
        return Err(Interpreter::error(
            "only score-partwise MusicXML is supported",
        ));
    }
    let parts: Vec<&Node> = root.children_named("part").collect();
    if parts.len() != 1 {
        return Err(Interpreter::error("multiple MusicXML parts are undefined"));
    }
    let mut interpreter = Interpreter {
        divisions: None,
        marks: Vec::new(),
        measure: Vec::new(),
        current_voice: "1".to_string(),
        pending: Vec::new(),
        grace: None,
        tuplets: Vec::new(),
        multiple_rest: None,
    };
    let measures: Vec<&Node> = parts[0].children_named("measure").collect();
    for (index, measure) in measures.iter().enumerate() {
        let ended_with_marker = interpreter.measure(measure)?;
        if index + 1 < measures.len() && !ended_with_marker {
            interpreter.marks.push(Mark::Event(Event::BarCheck));
        }
    }
    let events =
        assemble(interpreter.marks, true).map_err(|message| ParseError { offset: 0, message })?;
    Ok(Music { events })
}
