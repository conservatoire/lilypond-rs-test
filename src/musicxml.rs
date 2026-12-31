// MusicXML 4.0 output from the neutral representation.
//
// Mapping: one part, measures split at bar checks/bar lines,
// divisions chosen so every sounding duration is integral, tuplets
// as time-modification plus tuplet notation, ties as tie+tied,
// slurs/phrasing slurs as slur notations, articulations/ornaments/
// technical notations, dynamics/hairpins/tempo as directions, grace
// notes without duration, simultaneous branches as voices with
// backup. Unsupported events are an error rather than dropped.

use std::collections::{HashMap, HashSet};

use crate::abc::key_fifths;
use crate::types::{
    Attachment, ConversionError, Direction, Duration, Event, GraceKind, Mode, Music, Pitch,
    RepeatKind, Step,
};

// Rational scale for tuplet nesting.
#[derive(Debug, Clone, Copy)]
struct Scale {
    num: u64,
    den: u64,
}

impl Scale {
    // Identity scale.
    fn one() -> Scale {
        Scale { num: 1, den: 1 }
    }

    // Multiply by a tuplet sounding factor den/num.
    fn tuplet(self, num: u32, den: u32) -> Scale {
        let g = gcd64(self.num * u64::from(den), self.den * u64::from(num));
        Scale {
            num: self.num * u64::from(den) / g,
            den: self.den * u64::from(num) / g,
        }
    }

    // Whether this is a tuplet scale.
    fn is_tuplet(self) -> bool {
        self.num != self.den
    }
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

// Tuplet bracket mark: (number, actual, normal). The number
// distinguishes nested tuplets; actual/normal is this level's
// ratio, while time-modification carries the combined ratio.
type TupletMark = (u32, u32, u32);

// One measure under construction.
#[derive(Default)]
struct Measure {
    items: Vec<String>,
    implicit: bool,
}

// MusicXML output state.
struct Xml {
    divisions: u64,
    measures: Vec<Measure>,
    voice: u32,
    // Pitches with a tie starting on the previous note/chord.
    tied: HashSet<(Step, i32, i32)>,
    // Open slur numbers.
    slurs: Vec<u32>,
    next_slur: u32,
    beam_active: bool,
    key_alters: HashMap<Step, i32>,
    bar_alters: HashMap<(Step, i32), i32>,
}

impl Xml {
    // Error helper.
    fn error(message: &str) -> ConversionError {
        ConversionError {
            message: message.to_string(),
        }
    }

    // Current measure, created on demand.
    fn measure(&mut self) -> &mut Measure {
        if self.measures.is_empty() {
            self.measures.push(Measure::default());
        }
        self.measures.last_mut().unwrap()
    }

    // Append an item to the current measure.
    fn push(&mut self, item: String) {
        self.measure().items.push(item);
    }

    // Start a new measure; accidental state resets.
    fn new_measure(&mut self) {
        self.measures.push(Measure::default());
        self.bar_alters.clear();
    }

    // Sounding duration in divisions.
    fn divisions_of(&self, duration: Duration, scale: Scale) -> u64 {
        // duration (whole notes) * 4 quarters * divisions * scale.
        let num = u64::from(duration.num) * 4 * self.divisions * scale.num;
        let den = u64::from(duration.den) * scale.den;
        num / den
    }

    // Append events with tuplet scale and grace flag.
    fn events(
        &mut self,
        events: &[Event],
        scale: Scale,
        grace: Option<GraceKind>,
        depth: u32,
    ) -> Result<(), ConversionError> {
        for event in events {
            self.event(event, scale, grace, depth, &[], &[])?;
        }
        Ok(())
    }

    // Append one event. `starts`/`stops` are tuplet bracket marks
    // for the first/last note-like event of enclosing tuplet
    // groups, forwarded through nesting to that event.
    fn event(
        &mut self,
        event: &Event,
        scale: Scale,
        grace: Option<GraceKind>,
        depth: u32,
        starts: &[TupletMark],
        stops: &[TupletMark],
    ) -> Result<(), ConversionError> {
        match event {
            Event::Note {
                pitch,
                duration,
                tie,
                attachments,
            } => {
                self.directions(attachments);
                let item = self.note(
                    Some(*pitch),
                    *duration,
                    scale,
                    grace,
                    *tie,
                    attachments,
                    false,
                    starts,
                    stops,
                )?;
                self.push(item);
            }
            Event::Chord {
                notes,
                duration,
                tie,
                attachments,
            } => {
                self.directions(attachments);
                for (index, note) in notes.iter().enumerate() {
                    let item = self.note(
                        Some(note.pitch),
                        *duration,
                        scale,
                        grace,
                        *tie || note.tie,
                        if index == 0 { attachments } else { &[] },
                        index > 0,
                        if index == 0 { starts } else { &[] },
                        if index == 0 { stops } else { &[] },
                    )?;
                    self.push(item);
                }
            }
            Event::Rest {
                duration,
                attachments,
            } => {
                self.directions(attachments);
                let item = self.rest(*duration, scale, grace, attachments, "", starts, stops)?;
                self.push(item);
            }
            Event::Spacer {
                duration,
                attachments,
            } => {
                self.directions(attachments);
                let item = self.rest(
                    *duration,
                    scale,
                    grace,
                    attachments,
                    " print-object=\"no\"",
                    starts,
                    stops,
                )?;
                self.push(item);
            }
            Event::MultiMeasureRest {
                duration,
                attachments,
            } => {
                self.directions(attachments);
                let divisions = self.divisions_of(*duration, scale);
                self.push(format!(
                    "<note><rest measure=\"yes\"/><duration>{divisions}</duration><voice>{}</voice></note>",
                    self.voice
                ));
            }
            Event::BarCheck => {
                self.new_measure();
            }
            Event::BarLine(kind) => {
                let style = match kind.as_str() {
                    "|" => "light-light",
                    "||" => "light-heavy",
                    "|." => "light-heavy",
                    ".|" => "heavy-light",
                    ":|." | ":|" => "light-heavy",
                    ".|:" | "|:" => "heavy-light",
                    _ => {
                        return Err(Self::error(&format!(
                            "bar line {kind} has no MusicXML mapping"
                        )));
                    }
                };
                let repeat = match kind.as_str() {
                    ":|." | ":|" => "<repeat direction=\"backward\"/>",
                    ".|:" | "|:" => "<repeat direction=\"forward\"/>",
                    _ => "",
                };
                self.push(format!(
                    "<barline location=\"right\"><bar-style>{style}</bar-style>{repeat}</barline>"
                ));
                self.new_measure();
            }
            Event::Clef(clef) => {
                let (sign, line) = match clef.as_str() {
                    "treble" | "G" | "violin" => ("G", 2),
                    "bass" | "F" => ("F", 4),
                    "alto" => ("C", 3),
                    "tenor" => ("C", 4),
                    "soprano" => ("C", 1),
                    "mezzosoprano" => ("C", 2),
                    "baritone" => ("F", 3),
                    "percussion" => ("percussion", 2),
                    "tab" => ("TAB", 5),
                    _ => return Err(Self::error(&format!("clef {clef} has no MusicXML mapping"))),
                };
                self.push(format!(
                    "<attributes><clef><sign>{sign}</sign><line>{line}</line></clef></attributes>"
                ));
            }
            Event::Key { pitch, mode } => {
                self.key_alters = key_alters(*pitch, *mode);
                self.bar_alters.clear();
                let mode_name = match mode {
                    Mode::Major => "major",
                    Mode::Minor => "minor",
                    Mode::Ionian => "ionian",
                    Mode::Dorian => "dorian",
                    Mode::Phrygian => "phrygian",
                    Mode::Lydian => "lydian",
                    Mode::Mixolydian => "mixolydian",
                    Mode::Aeolian => "aeolian",
                    Mode::Locrian => "locrian",
                };
                self.push(format!(
                    "<attributes><key><fifths>{}</fifths><mode>{mode_name}</mode></key></attributes>",
                    key_fifths(*pitch, *mode)
                ));
            }
            Event::Time { num, den } => {
                self.push(format!(
                    "<attributes><time><beats>{num}</beats><beat-type>{den}</beat-type></time></attributes>"
                ));
            }
            Event::Partial(_) => {
                self.measure().implicit = true;
            }
            Event::Tempo {
                text,
                duration,
                bpm,
            } => {
                let mut direction = String::from("<direction placement=\"above\"><direction-type>");
                if let Some(text) = text {
                    direction.push_str(&format!("<words>{}</words>", escape_xml(text)));
                }
                if let (Some(duration), Some(bpm)) = (duration, bpm)
                    && let Some((note_type, dots)) = note_type(*duration)
                {
                    direction.push_str(&format!(
                            "<metronome><beat-unit>{note_type}</beat-unit>{}<per-minute>{bpm}</per-minute></metronome>",
                            "<beat-unit-dot/>".repeat(dots)
                        ));
                }
                direction.push_str("</direction-type>");
                if duration.is_none()
                    && let Some(bpm) = bpm
                {
                    // Beat unit unknown: sound tempo is quarter
                    // notes per minute by definition.
                    direction.push_str(&format!("<sound tempo=\"{bpm}\"/>"));
                }
                direction.push_str("</direction>");
                self.push(direction);
            }
            Event::Tuplet { num, den, events } => {
                let inner = scale.tuplet(*num, *den);
                let note_like: Vec<usize> = events
                    .iter()
                    .enumerate()
                    .filter(|(_, e)| is_note_like(e))
                    .map(|(i, _)| i)
                    .collect();
                // Bracket number is the nesting level, so nested
                // tuplets are distinguishable from their parents.
                let own = (depth + 1, *num, *den);
                for (index, inner_event) in events.iter().enumerate() {
                    // Starts run outermost first, stops innermost
                    // first, as brackets open and close.
                    let child_starts: Vec<TupletMark> = if note_like.first() == Some(&index) {
                        starts.iter().copied().chain([own]).collect()
                    } else {
                        Vec::new()
                    };
                    let child_stops: Vec<TupletMark> = if note_like.last() == Some(&index) {
                        [own].into_iter().chain(stops.iter().copied()).collect()
                    } else {
                        Vec::new()
                    };
                    self.event(
                        inner_event,
                        inner,
                        grace,
                        depth + 1,
                        &child_starts,
                        &child_stops,
                    )?;
                }
            }
            Event::Repeat {
                kind,
                count,
                events,
                alternatives,
            } => match kind {
                RepeatKind::Volta => {
                    self.push(
                        "<barline location=\"left\"><bar-style>heavy-light</bar-style><repeat direction=\"forward\"/></barline>"
                            .to_string(),
                    );
                    self.events(events, scale, grace, depth)?;
                    if alternatives.is_empty() {
                        let times = if *count != 2 {
                            format!(" times=\"{count}\"")
                        } else {
                            String::new()
                        };
                        self.push(format!(
                            "<barline location=\"right\"><bar-style>light-heavy</bar-style><repeat direction=\"backward\"{times}/></barline>"
                        ));
                        self.new_measure();
                    } else {
                        for (index, alternative) in alternatives.iter().enumerate() {
                            self.push(format!(
                                "<barline location=\"left\"><ending number=\"{}\" type=\"start\"/></barline>",
                                index + 1
                            ));
                            self.events(alternative, scale, grace, depth)?;
                            let repeat = if index + 1 < alternatives.len() {
                                "<repeat direction=\"backward\"/>"
                            } else {
                                ""
                            };
                            self.push(format!(
                                "<barline location=\"right\"><ending number=\"{}\" type=\"stop\"/>{repeat}</barline>",
                                index + 1
                            ));
                            self.new_measure();
                        }
                    }
                }
                RepeatKind::Unfold => {
                    if *count > 1000 {
                        return Err(Self::error("unfold repeat count too large"));
                    }
                    for _ in 0..*count {
                        self.events(events, scale, grace, depth)?;
                    }
                }
                RepeatKind::Percent | RepeatKind::Tremolo => {
                    return Err(Self::error(
                        "percent/tremolo repeat has no MusicXML mapping",
                    ));
                }
            },
            Event::Grace { kind, events } => {
                self.events(events, scale, Some(*kind), depth)?;
            }
            Event::Simultaneous(branches) => {
                self.simultaneous(branches, scale, depth)?;
            }
            Event::Ottava(octaves) => {
                // 8va is printed above sounding pitch, so the
                // shift direction is down; 8vb is up; 0 stops.
                let (kind, size) = match octaves {
                    1 => ("down", 8),
                    2 => ("down", 15),
                    -1 => ("up", 8),
                    -2 => ("up", 15),
                    0 => ("stop", 8),
                    _ => {
                        return Err(Self::error(&format!(
                            "ottava {octaves} has no MusicXML mapping"
                        )));
                    }
                };
                self.push(format!(
                    "<direction placement=\"above\"><direction-type><octave-shift type=\"{kind}\" size=\"{size}\"/></direction-type></direction>"
                ));
            }
            Event::LineBreak => {
                self.push("<print new-system=\"yes\"/>".to_string());
            }
            Event::PageBreak => {
                self.push("<print new-page=\"yes\"/>".to_string());
            }
        }
        Ok(())
    }

    // Simultaneous branches as voices with backup, when no branch
    // contains measure structure.
    fn simultaneous(
        &mut self,
        branches: &[Vec<Event>],
        scale: Scale,
        depth: u32,
    ) -> Result<(), ConversionError> {
        for branch in branches {
            if branch.iter().any(contains_measure_structure) {
                return Err(Self::error(
                    "simultaneous branches with bar lines have no MusicXML mapping yet",
                ));
            }
        }
        let saved_voice = self.voice;
        let saved_tied = self.tied.clone();
        let saved_slurs = self.slurs.clone();
        for (index, branch) in branches.iter().enumerate() {
            if index > 0 {
                let total = branch_divisions(self, &branches[index - 1], scale);
                self.push(format!("<backup><duration>{total}</duration></backup>"));
                self.voice = saved_voice + index as u32;
                self.tied = saved_tied.clone();
                self.slurs = saved_slurs.clone();
                self.beam_active = false;
            }
            self.events(branch, scale, None, depth)?;
        }
        self.voice = saved_voice;
        Ok(())
    }

    // Direction elements for dynamics, hairpins, and text.
    fn directions(&mut self, attachments: &[Attachment]) {
        for attachment in attachments {
            let item = match attachment {
                Attachment::Dynamic(name) => Some(format!(
                    "<direction placement=\"below\"><direction-type><dynamics>{}</dynamics></direction-type></direction>",
                    match name.as_str() {
                        "pppppp" | "ppppp" | "pppp" | "ppp" | "pp" | "p" | "mp" | "mf"
                        | "f" | "ff" | "fff" | "ffff" | "fffff" | "ffffff" | "sf" | "sfp"
                        | "sfpp" | "fp" | "rf" | "rfz" | "sfz" | "sffz" | "fz" | "n" | "pf"
                        | "sfzp" => format!("<{name}/>"),
                        _ => format!("<other-dynamics>{}</other-dynamics>", escape_xml(name)),
                    }
                )),
                // Segno and coda are direction types, not notations.
                Attachment::Articulation { name, .. } if name == "segno" || name == "coda" => {
                    Some(format!(
                        "<direction placement=\"above\"><direction-type><{name}/></direction-type></direction>"
                    ))
                }
                Attachment::CrescendoStart => Some(
                    "<direction placement=\"below\"><direction-type><wedge type=\"crescendo\"/></direction-type></direction>"
                        .to_string(),
                ),
                Attachment::DecrescendoStart => Some(
                    "<direction placement=\"below\"><direction-type><wedge type=\"diminuendo\"/></direction-type></direction>"
                        .to_string(),
                ),
                Attachment::HairpinEnd => Some(
                    "<direction placement=\"below\"><direction-type><wedge type=\"stop\"/></direction-type></direction>"
                        .to_string(),
                ),
                Attachment::PedalStart => Some(
                    "<direction placement=\"below\"><direction-type><pedal type=\"start\"/></direction-type></direction>"
                        .to_string(),
                ),
                Attachment::PedalEnd => Some(
                    "<direction placement=\"below\"><direction-type><pedal type=\"stop\"/></direction-type></direction>"
                        .to_string(),
                ),
                // Dashes and bracket spans as direction types.
                Attachment::DashesStart { number } => Some(span_direction(
                    "dashes",
                    "start",
                    *number,
                    None,
                )),
                Attachment::DashesEnd { number } => {
                    Some(span_direction("dashes", "stop", *number, None))
                }
                Attachment::BracketStart { number, line_end } => Some(span_direction(
                    "bracket",
                    "start",
                    *number,
                    line_end.as_deref(),
                )),
                Attachment::BracketEnd { number, line_end } => Some(span_direction(
                    "bracket",
                    "stop",
                    *number,
                    line_end.as_deref(),
                )),
                Attachment::Text { direction, text } => {
                    let placement = match direction {
                        Direction::Down => "below",
                        _ => "above",
                    };
                    Some(format!(
                        "<direction placement=\"{placement}\"><direction-type><words>{}</words></direction-type></direction>",
                        escape_xml(text)
                    ))
                }
                _ => None,
            };
            if let Some(item) = item {
                self.push(item);
            }
        }
    }

    // One pitched note element.
    #[allow(clippy::too_many_arguments)]
    fn note(
        &mut self,
        pitch: Option<Pitch>,
        duration: Duration,
        scale: Scale,
        grace: Option<GraceKind>,
        tie: bool,
        attachments: &[Attachment],
        chord: bool,
        starts: &[TupletMark],
        stops: &[TupletMark],
    ) -> Result<String, ConversionError> {
        let pitch = pitch.unwrap();
        if pitch.alter.abs() > 2 {
            return Err(Self::error("alteration beyond double sharp/flat"));
        }
        let mut out = String::from("<note>");
        if grace.is_some() {
            let slash = match grace {
                Some(GraceKind::Acciaccatura | GraceKind::SlashedGrace) => " slash=\"yes\"",
                _ => "",
            };
            out.push_str(&format!("<grace{slash}/>"));
        }
        if chord {
            out.push_str("<chord/>");
        }
        out.push_str(&format!(
            "<pitch><step>{}</step>{}<octave>{}</octave></pitch>",
            pitch.step.upper_name(),
            if pitch.alter != 0 {
                format!("<alter>{}</alter>", pitch.alter)
            } else {
                String::new()
            },
            pitch.octave
        ));
        if grace.is_none() {
            out.push_str(&format!(
                "<duration>{}</duration>",
                self.divisions_of(duration, scale)
            ));
        }
        // Tie stop for a pitch tied from the previous note, then
        // tie start when this note ties onward.
        let key = (pitch.step, pitch.alter, pitch.octave);
        let tie_stop = self.tied.remove(&key);
        if tie_stop {
            out.push_str("<tie type=\"stop\"/>");
        }
        if tie {
            out.push_str("<tie type=\"start\"/>");
            self.tied.insert(key);
        }
        out.push_str(&format!("<voice>{}</voice>", self.voice));
        if let Some((note_type, dots)) = note_type(duration) {
            out.push_str(&format!("<type>{note_type}</type>"));
            out.push_str(&"<dot/>".repeat(dots));
        }
        // Accidental when the alter differs from key/bar state.
        let in_force = self
            .bar_alters
            .get(&(pitch.step, pitch.octave))
            .copied()
            .unwrap_or_else(|| self.key_alters.get(&pitch.step).copied().unwrap_or(0));
        if pitch.alter != in_force {
            let accidental = match pitch.alter {
                2 => "double-sharp",
                1 => "sharp",
                0 => "natural",
                -1 => "flat",
                _ => "flat-flat",
            };
            out.push_str(&format!("<accidental>{accidental}</accidental>"));
            self.bar_alters
                .insert((pitch.step, pitch.octave), pitch.alter);
        }
        if scale.is_tuplet() {
            // Sounding scale den/num inverts to actual/normal.
            out.push_str(&format!(
                "<time-modification><actual-notes>{}</actual-notes><normal-notes>{}</normal-notes></time-modification>",
                scale.den, scale.num
            ));
        }
        // Beam state.
        let beam_start = attachments.contains(&Attachment::BeamStart);
        let beam_end = attachments.contains(&Attachment::BeamEnd);
        if beam_start {
            out.push_str("<beam number=\"1\">begin</beam>");
            self.beam_active = true;
        } else if beam_end {
            out.push_str("<beam number=\"1\">end</beam>");
            self.beam_active = false;
        } else if self.beam_active && !chord {
            out.push_str("<beam number=\"1\">continue</beam>");
        }
        out.push_str(&self.notations(attachments, tie_stop, tie, starts, stops));
        out.push_str("</note>");
        Ok(out)
    }

    // One rest element.
    #[allow(clippy::too_many_arguments)]
    fn rest(
        &mut self,
        duration: Duration,
        scale: Scale,
        grace: Option<GraceKind>,
        attachments: &[Attachment],
        note_attrs: &str,
        starts: &[TupletMark],
        stops: &[TupletMark],
    ) -> Result<String, ConversionError> {
        let mut out = format!("<note{note_attrs}>");
        if grace.is_some() {
            out.push_str("<grace/>");
        }
        out.push_str("<rest/>");
        if grace.is_none() {
            out.push_str(&format!(
                "<duration>{}</duration>",
                self.divisions_of(duration, scale)
            ));
        }
        out.push_str(&format!("<voice>{}</voice>", self.voice));
        if let Some((note_type, dots)) = note_type(duration) {
            out.push_str(&format!("<type>{note_type}</type>"));
            out.push_str(&"<dot/>".repeat(dots));
        }
        if scale.is_tuplet() {
            out.push_str(&format!(
                "<time-modification><actual-notes>{}</actual-notes><normal-notes>{}</normal-notes></time-modification>",
                scale.den, scale.num
            ));
        }
        out.push_str(&self.notations(attachments, false, false, starts, stops));
        out.push_str("</note>");
        Ok(out)
    }

    // Notations element: tied, slur, tuplet, articulations,
    // ornaments, technical, fermata.
    fn notations(
        &mut self,
        attachments: &[Attachment],
        tie_stop: bool,
        tie_start: bool,
        starts: &[TupletMark],
        stops: &[TupletMark],
    ) -> String {
        let mut parts: Vec<String> = Vec::new();
        if tie_stop {
            parts.push("<tied type=\"stop\"/>".to_string());
        }
        if tie_start {
            parts.push("<tied type=\"start\"/>".to_string());
        }
        for attachment in attachments {
            match attachment {
                Attachment::SlurStart | Attachment::PhrasingSlurStart => {
                    self.next_slur += 1;
                    let number = self.next_slur;
                    self.slurs.push(number);
                    parts.push(format!("<slur type=\"start\" number=\"{number}\"/>"));
                }
                Attachment::SlurEnd | Attachment::PhrasingSlurEnd => {
                    let number = self.slurs.pop().unwrap_or(1);
                    parts.push(format!("<slur type=\"stop\" number=\"{number}\"/>"));
                }
                _ => {}
            }
        }
        for (number, actual, normal) in starts {
            parts.push(format!(
                "<tuplet type=\"start\" number=\"{number}\"><tuplet-actual><tuplet-number>{actual}</tuplet-number></tuplet-actual><tuplet-normal><tuplet-number>{normal}</tuplet-number></tuplet-normal></tuplet>"
            ));
        }
        for (number, _, _) in stops {
            parts.push(format!("<tuplet type=\"stop\" number=\"{number}\"/>"));
        }
        let mut articulations = String::new();
        let mut ornaments = String::new();
        let mut technical = String::new();
        // Placement of the first directed articulation, per group.
        let mut articulation_placement = "";
        let mut ornament_placement = "";
        let mut technical_placement = "";
        for attachment in attachments {
            match attachment {
                Attachment::Articulation { name, direction } => {
                    let placement = match direction {
                        Direction::Up => " placement=\"above\"",
                        Direction::Down => " placement=\"below\"",
                        Direction::Neutral => "",
                    };
                    // Record group placement from direction.
                    match name.as_str() {
                        "staccato" | "staccatissimo" | "accent" | "tenuto" | "marcato"
                        | "portato"
                            if articulation_placement.is_empty() =>
                        {
                            articulation_placement = placement;
                        }
                        "trill" | "mordent" | "upmordent" | "prall" | "upprall" | "turn"
                        | "reverseturn"
                            if ornament_placement.is_empty() =>
                        {
                            ornament_placement = placement;
                        }
                        "upbow" | "downbow" | "open" | "stopped" | "harmonic" | "flageolet"
                        | "thumb" | "heel" | "lheel" | "rheel" | "toe" | "ltoe" | "rtoe"
                            if technical_placement.is_empty() =>
                        {
                            technical_placement = placement;
                        }
                        _ => {}
                    }
                    match name.as_str() {
                        "breath" => articulations.push_str("<breath-mark/>"),
                        "staccato" => articulations.push_str("<staccato/>"),
                        "staccatissimo" => articulations.push_str("<staccatissimo/>"),
                        "accent" => articulations.push_str("<accent/>"),
                        "tenuto" => articulations.push_str("<tenuto/>"),
                        "marcato" => articulations.push_str("<strong-accent/>"),
                        "portato" => articulations.push_str("<detached-legato/>"),
                        "fermata" | "shortfermata" | "longfermata" | "verylongfermata" => {
                            parts.push(format!("<fermata{placement}/>"));
                        }
                        "invertedfermata" => {
                            parts.push(format!("<fermata{placement}>inverted</fermata>"));
                        }
                        "arpeggio" => parts.push("<arpeggiate/>".to_string()),
                        "trill" => ornaments.push_str("<trill-mark/>"),
                        "mordent" | "upmordent" => ornaments.push_str("<mordent/>"),
                        "prall" | "upprall" => ornaments.push_str("<inverted-mordent/>"),
                        "turn" => ornaments.push_str("<turn/>"),
                        "reverseturn" => ornaments.push_str("<inverted-turn/>"),
                        "upbow" => technical.push_str("<up-bow/>"),
                        "downbow" => technical.push_str("<down-bow/>"),
                        "open" => technical.push_str("<open-string/>"),
                        "stopped" => technical.push_str("<stopped/>"),
                        "harmonic" | "flageolet" => technical.push_str("<harmonic/>"),
                        "snap" => technical.push_str("<snap-pizzicato/>"),
                        "thumb" => technical.push_str("<thumb-position/>"),
                        "heel" | "lheel" | "rheel" => technical.push_str("<heel/>"),
                        "toe" | "ltoe" | "rtoe" => technical.push_str("<toe/>"),
                        // Segno/coda went out as directions above.
                        "segno" | "coda" => {}
                        // No dedicated element: other-articulation
                        // carries the name rather than dropping it.
                        other => articulations.push_str(&format!(
                            "<other-articulation>{}</other-articulation>",
                            escape_xml(other)
                        )),
                    }
                }
                Attachment::Fingering(digit) => {
                    technical.push_str(&format!("<fingering>{digit}</fingering>"));
                }
                // Extended trill: mark plus wavy line span.
                Attachment::TrillStart => {
                    ornaments.push_str("<trill-mark/><wavy-line type=\"start\" number=\"1\"/>");
                }
                Attachment::TrillEnd => {
                    ornaments.push_str("<wavy-line type=\"stop\" number=\"1\"/>");
                }
                _ => {}
            }
        }
        if !articulations.is_empty() {
            parts.push(format!(
                "<articulations{articulation_placement}>{articulations}</articulations>"
            ));
        }
        if !ornaments.is_empty() {
            parts.push(format!(
                "<ornaments{ornament_placement}>{ornaments}</ornaments>"
            ));
        }
        if !technical.is_empty() {
            parts.push(format!(
                "<technical{technical_placement}>{technical}</technical>"
            ));
        }
        if parts.is_empty() {
            String::new()
        } else {
            format!("<notations>{}</notations>", parts.concat())
        }
    }
}

// Whether an event sounds as a note-like item.
fn is_note_like(event: &Event) -> bool {
    matches!(
        event,
        Event::Note { .. }
            | Event::Chord { .. }
            | Event::Rest { .. }
            | Event::Spacer { .. }
            | Event::MultiMeasureRest { .. }
            | Event::Tuplet { .. }
    )
}

// Whether an event tree contains measure structure.
fn contains_measure_structure(event: &Event) -> bool {
    match event {
        Event::BarCheck
        | Event::BarLine(_)
        | Event::Clef(_)
        | Event::Key { .. }
        | Event::Time { .. }
        | Event::Repeat { .. }
        | Event::Simultaneous(_) => true,
        Event::Tuplet { events, .. } | Event::Grace { events, .. } => {
            events.iter().any(contains_measure_structure)
        }
        _ => false,
    }
}

// Total sounding divisions of a branch, for backup.
fn branch_divisions(xml: &Xml, events: &[Event], scale: Scale) -> u64 {
    let mut total = 0u64;
    for event in events {
        match event {
            Event::Note { duration, .. }
            | Event::Chord { duration, .. }
            | Event::Rest { duration, .. }
            | Event::Spacer { duration, .. }
            | Event::MultiMeasureRest { duration, .. } => {
                total += xml.divisions_of(*duration, scale);
            }
            Event::Tuplet { num, den, events } => {
                total += branch_divisions(xml, events, scale.tuplet(*num, *den));
            }
            Event::Repeat {
                kind: RepeatKind::Unfold,
                count,
                events,
                ..
            } => {
                total += u64::from(*count) * branch_divisions(xml, events, scale);
            }
            _ => {}
        }
    }
    total
}

// Symbolic note type and dot count for a nominal duration.
fn note_type(duration: Duration) -> Option<(&'static str, usize)> {
    // Base types as whole-note fractions.
    let bases: [(u32, u32, &str); 12] = [
        (8, 1, "long"),
        (2, 1, "breve"),
        (1, 1, "whole"),
        (1, 2, "half"),
        (1, 4, "quarter"),
        (1, 8, "eighth"),
        (1, 16, "16th"),
        (1, 32, "32nd"),
        (1, 64, "64th"),
        (1, 128, "128th"),
        (1, 256, "256th"),
        (4, 1, "long"),
    ];
    for (num, den, name) in bases {
        let mut value = Duration::new(num, den);
        let mut dot = value;
        for dots in 0..4 {
            if value == duration {
                return Some((name, dots));
            }
            dot = Duration::new(dot.num, dot.den * 2);
            value = Duration::new(
                value.num * dot.den + dot.num * value.den,
                value.den * dot.den,
            );
        }
    }
    None
}

// Alter per step imposed by a key signature.
fn key_alters(pitch: Pitch, mode: Mode) -> HashMap<Step, i32> {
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

// Dashes/bracket direction element.
fn span_direction(
    kind: &str,
    span_type: &str,
    number: Option<u32>,
    line_end: Option<&str>,
) -> String {
    let number = number.map_or(String::new(), |n| format!(" number=\"{n}\""));
    // Bracket line-end is required in MusicXML; an unspecified
    // neutral line-end prints as "none".
    let line_end = match (kind, line_end) {
        ("bracket", None) => " line-end=\"none\"".to_string(),
        (_, Some(kind)) => format!(" line-end=\"{}\"", escape_xml(kind)),
        _ => String::new(),
    };
    format!(
        "<direction placement=\"above\"><direction-type><{kind} type=\"{span_type}\"{number}{line_end}/></direction-type></direction>"
    )
}

// Escape XML text.
fn escape_xml(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

// Divisions per quarter needed for integral sounding durations.
fn required_divisions(events: &[Event], scale: Scale, divisions: &mut u64) {
    for event in events {
        match event {
            Event::Note { duration, .. }
            | Event::Chord { duration, .. }
            | Event::Rest { duration, .. }
            | Event::Spacer { duration, .. }
            | Event::MultiMeasureRest { duration, .. } => {
                // Sounding quarters = duration * 4 * scale.
                let num = u64::from(duration.num) * 4 * scale.num;
                let den = u64::from(duration.den) * scale.den;
                let g = gcd64(num, den);
                let needed = den / g;
                let l = *divisions / gcd64(*divisions, needed) * needed;
                *divisions = l;
            }
            Event::Tuplet { num, den, events } => {
                required_divisions(events, scale.tuplet(*num, *den), divisions);
            }
            Event::Repeat {
                events,
                alternatives,
                ..
            } => {
                required_divisions(events, scale, divisions);
                for alternative in alternatives {
                    required_divisions(alternative, scale, divisions);
                }
            }
            Event::Grace { events, .. } => {
                required_divisions(events, scale, divisions);
            }
            Event::Simultaneous(branches) => {
                for branch in branches {
                    required_divisions(branch, scale, divisions);
                }
            }
            _ => {}
        }
    }
}

/// Print music as a MusicXML 4.0 score-partwise document.
pub fn print_musicxml(music: &Music) -> Result<String, ConversionError> {
    let mut divisions = 1u64;
    required_divisions(&music.events, Scale::one(), &mut divisions);
    if divisions > 1_000_000 {
        return Err(Xml::error("durations require excessive divisions"));
    }
    let mut xml = Xml {
        divisions,
        measures: Vec::new(),
        voice: 1,
        tied: HashSet::new(),
        slurs: Vec::new(),
        next_slur: 0,
        beam_active: false,
        key_alters: HashMap::new(),
        bar_alters: HashMap::new(),
    };
    xml.push(format!(
        "<attributes><divisions>{divisions}</divisions></attributes>"
    ));
    xml.events(&music.events, Scale::one(), None, 0)?;
    // A final bar check leaves a trailing empty measure; mark it
    // as a regular barline on the last real measure instead.
    if xml.measures.len() > 1
        && xml
            .measures
            .last()
            .is_some_and(|measure| measure.items.is_empty())
    {
        xml.measures.pop();
        if let Some(measure) = xml.measures.last_mut() {
            measure.items.push(
                "<barline location=\"right\"><bar-style>regular</bar-style></barline>".to_string(),
            );
        }
    }
    let mut out = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<score-partwise version=\"4.0\">\n<part-list><score-part id=\"P1\"><part-name>Music</part-name></score-part></part-list>\n<part id=\"P1\">\n",
    );
    for (index, measure) in xml.measures.iter().enumerate() {
        let implicit = if measure.implicit {
            " implicit=\"yes\""
        } else {
            ""
        };
        out.push_str(&format!(
            "<measure number=\"{}\"{}>{}</measure>\n",
            index + 1,
            implicit,
            measure.items.concat()
        ));
    }
    out.push_str("</part>\n</score-partwise>\n");
    Ok(out)
}
