// Canonical LilyPond printing in absolute octave mode.

use crate::types::{Attachment, Direction, Duration, Event, Music, Pitch, Step};

// Pitch name with accidentals and octave marks.
pub(crate) fn print_pitch(pitch: Pitch) -> String {
    let mut out = String::new();
    out.push(pitch.step.name());
    match (pitch.step, pitch.alter) {
        // Contracted Dutch flat names for E and A.
        (Step::E | Step::A, -1) => out.push('s'),
        (Step::E | Step::A, -2) => out.push_str("ses"),
        (_, 2) => out.push_str("isis"),
        (_, 1) => out.push_str("is"),
        (_, -1) => out.push_str("es"),
        (_, -2) => out.push_str("eses"),
        _ => {}
    }
    // Unmarked octave is 3; middle C (octave 4) takes one apostrophe.
    if pitch.octave > 3 {
        out.extend(std::iter::repeat_n('\'', (pitch.octave - 3) as usize));
    } else if pitch.octave < 3 {
        out.extend(std::iter::repeat_n(',', (3 - pitch.octave) as usize));
    }
    out
}

// Duration as reciprocal number with dots, breve/longa/maxima, or
// scaling when needed.
pub(crate) fn print_duration(duration: Duration) -> String {
    if duration.num == 0 {
        return "1*0".to_string();
    }
    // Long values with optional dots: 2/1 breve, 4/1 longa,
    // 8/1 maxima. Dotted values stay below twice the base, so the
    // three families never overlap.
    for (base_num, name) in [(2, "\\breve"), (4, "\\longa"), (8, "\\maxima")] {
        let mut value = Duration::new(base_num, 1);
        let mut dot = value;
        for dots in 0..8 {
            if value == duration {
                return format!("{}{}", name, ".".repeat(dots));
            }
            dot = Duration::new(dot.num, dot.den * 2);
            value = Duration::new(
                value.num * dot.den + dot.num * value.den,
                value.den * dot.den,
            );
        }
    }
    // Dotted forms: num/den with num = 2^k - 1 over a power of two.
    if duration.den.is_power_of_two() && (duration.num + 1).is_power_of_two() {
        let base = duration.den * 2 / (duration.num + 1);
        if base.is_power_of_two() && base > 0 {
            let dots = (duration.num + 1).trailing_zeros() - 1;
            return format!("{}{}", base, ".".repeat(dots as usize));
        }
    }
    if duration.num == 1 && duration.den.is_power_of_two() {
        return format!("{}", duration.den);
    }
    // General fraction via scaling of a whole note.
    format!("1*{}/{}", duration.num, duration.den)
}

// Direction prefix character.
fn direction_prefix(direction: Direction) -> char {
    match direction {
        Direction::Neutral => '-',
        Direction::Up => '^',
        Direction::Down => '_',
    }
}

// One attachment in canonical form.
fn print_attachment(attachment: &Attachment) -> String {
    match attachment {
        Attachment::SlurStart => "(".to_string(),
        Attachment::SlurEnd => ")".to_string(),
        Attachment::PhrasingSlurStart => "\\(".to_string(),
        Attachment::PhrasingSlurEnd => "\\)".to_string(),
        Attachment::BeamStart => "[".to_string(),
        Attachment::BeamEnd => "]".to_string(),
        Attachment::TrillStart => "\\startTrillSpan".to_string(),
        Attachment::TrillEnd => "\\stopTrillSpan".to_string(),
        Attachment::PedalStart => "\\sustainOn".to_string(),
        Attachment::PedalEnd => "\\sustainOff".to_string(),
        // Span attachments with no LilyPond form print literally.
        Attachment::DashesStart { number } => print_span("dashesStart", *number, None),
        Attachment::DashesEnd { number } => print_span("dashesEnd", *number, None),
        Attachment::BracketStart { number, line_end } => {
            print_span("bracketStart", *number, line_end.as_deref())
        }
        Attachment::BracketEnd { number, line_end } => {
            print_span("bracketEnd", *number, line_end.as_deref())
        }
        Attachment::CrescendoStart => "\\<".to_string(),
        Attachment::DecrescendoStart => "\\>".to_string(),
        Attachment::HairpinEnd => "\\!".to_string(),
        Attachment::Dynamic(name) => format!("\\{name}"),
        Attachment::Fingering(digit) => format!("-{digit}"),
        Attachment::Text { direction, text } => {
            format!(
                "{}\"{}\"",
                direction_prefix(*direction),
                escape_string(text)
            )
        }
        Attachment::Articulation { name, direction } => {
            // Symbol forms for the common articulations.
            let symbol = match name.as_str() {
                "staccato" => Some('.'),
                "accent" => Some('>'),
                "tenuto" => Some('-'),
                "marcato" => Some('^'),
                "portato" => Some('_'),
                "stopped" => Some('+'),
                "staccatissimo" => Some('|'),
                _ => None,
            };
            match symbol {
                Some(symbol) => format!("{}{}", direction_prefix(*direction), symbol),
                None if *direction == Direction::Neutral => format!("\\{name}"),
                None => format!("{}\\{}", direction_prefix(*direction), name),
            }
        }
    }
}

// Literal span attachment: name, optional #number, optional
// quoted line-end kind.
fn print_span(name: &str, number: Option<u32>, line_end: Option<&str>) -> String {
    let mut out = format!("\\{name}");
    if let Some(number) = number {
        out.push_str(&format!("#{number}"));
    }
    if let Some(line_end) = line_end {
        out.push_str(&format!("\"{}\"", escape_string(line_end)));
    }
    out
}

// Escape a quoted string.
pub(crate) fn escape_string(text: &str) -> String {
    text.replace('\\', "\\\\").replace('"', "\\\"")
}

// Tie and attachments suffix.
fn print_suffix(tie: bool, attachments: &[Attachment]) -> String {
    let mut out = String::new();
    if tie {
        out.push('~');
    }
    for attachment in attachments {
        out.push_str(&print_attachment(attachment));
    }
    out
}

// One event in canonical form.
fn print_event(event: &Event) -> String {
    match event {
        Event::Note {
            pitch,
            duration,
            tie,
            attachments,
        } => format!(
            "{}{}{}",
            print_pitch(*pitch),
            print_duration(*duration),
            print_suffix(*tie, attachments)
        ),
        Event::Chord {
            notes,
            duration,
            tie,
            attachments,
        } => {
            let names: Vec<String> = notes
                .iter()
                .map(|note| {
                    let mut name = print_pitch(note.pitch);
                    if note.tie {
                        name.push('~');
                    }
                    name
                })
                .collect();
            format!(
                "<{}>{}{}",
                names.join(" "),
                print_duration(*duration),
                print_suffix(*tie, attachments)
            )
        }
        Event::Rest {
            duration,
            attachments,
        } => format!(
            "r{}{}",
            print_duration(*duration),
            print_suffix(false, attachments)
        ),
        Event::Spacer {
            duration,
            attachments,
        } => format!(
            "s{}{}",
            print_duration(*duration),
            print_suffix(false, attachments)
        ),
        Event::MultiMeasureRest {
            duration,
            attachments,
        } => format!(
            "R{}{}",
            print_duration(*duration),
            print_suffix(false, attachments)
        ),
        Event::BarCheck => "|".to_string(),
        Event::BarLine(kind) => format!("\\bar \"{}\"", escape_string(kind)),
        Event::Clef(clef) => format!("\\clef \"{}\"", escape_string(clef)),
        Event::Key { pitch, mode } => {
            // Key pitch octave is not significant; print without marks
            // by normalising to octave 3.
            let pitch = Pitch {
                octave: 3,
                ..*pitch
            };
            format!("\\key {} \\{}", print_pitch(pitch), mode.name())
        }
        Event::Time { num, den } => format!("\\time {num}/{den}"),
        Event::Partial(duration) => format!("\\partial {}", print_duration(*duration)),
        Event::Tempo {
            text,
            duration,
            bpm,
        } => {
            let mut out = "\\tempo".to_string();
            if let Some(text) = text {
                out.push_str(&format!(" \"{}\"", escape_string(text)));
            }
            if let (Some(duration), Some(bpm)) = (duration, bpm) {
                out.push_str(&format!(" {} = {}", print_duration(*duration), bpm));
            }
            out
        }
        Event::Tuplet { num, den, events } => {
            format!("\\tuplet {num}/{den} {{ {} }}", print_events(events))
        }
        Event::Repeat {
            kind,
            count,
            events,
            alternatives,
        } => {
            let mut out = format!(
                "\\repeat {} {} {{ {} }}",
                kind.name(),
                count,
                print_events(events)
            );
            if !alternatives.is_empty() {
                let parts: Vec<String> = alternatives
                    .iter()
                    .map(|alt| format!("{{ {} }}", print_events(alt)))
                    .collect();
                out.push_str(&format!(" \\alternative {{ {} }}", parts.join(" ")));
            }
            out
        }
        Event::Grace { kind, events } => {
            format!("\\{} {{ {} }}", kind.name(), print_events(events))
        }
        Event::Simultaneous(branches) => {
            let parts: Vec<String> = branches
                .iter()
                .map(|branch| format!("{{ {} }}", print_events(branch)))
                .collect();
            format!("<< {} >>", parts.join(" \\\\ "))
        }
        Event::LineBreak => "\\break".to_string(),
        Event::PageBreak => "\\pageBreak".to_string(),
        Event::Ottava(octaves) => format!("\\ottava #{octaves}"),
    }
}

// Space-joined events.
fn print_events(events: &[Event]) -> String {
    events.iter().map(print_event).collect::<Vec<_>>().join(" ")
}

/// Print music as a canonical absolute-mode LilyPond expression.
pub fn print_music(music: &Music) -> String {
    format!("{{ {} }}", print_events(&music.events))
}
