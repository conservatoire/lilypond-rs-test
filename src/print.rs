// Canonical LilyPond printing in absolute octave mode.

use crate::types::{Duration, Event, Music, Pitch};

// Pitch name with accidentals and octave marks.
fn print_pitch(pitch: Pitch) -> String {
    let mut out = String::new();
    out.push(pitch.step.name());
    match pitch.alter {
        2 => out.push_str("isis"),
        1 => out.push_str("is"),
        -1 => out.push_str("es"),
        -2 => out.push_str("eses"),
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

// Duration as reciprocal number with dots, or scaling when needed.
fn print_duration(duration: Duration) -> String {
    // Dotted forms: num/den with num = 2^k - 1 over a power of two.
    if duration.den.is_power_of_two() && (duration.num + 1).is_power_of_two() {
        // Dotted value (2 - 2^-dots) / base reduces to num/den.
        let base = duration.den * 2 / (duration.num + 1);
        if base.is_power_of_two() {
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

/// Print music as a canonical absolute-mode LilyPond expression.
pub fn print_music(music: &Music) -> String {
    let mut parts: Vec<String> = Vec::new();
    for event in &music.events {
        match event {
            Event::Note {
                pitch,
                duration,
                tie,
            } => {
                let mut part = format!("{}{}", print_pitch(*pitch), print_duration(*duration));
                if *tie {
                    part.push('~');
                }
                parts.push(part);
            }
            Event::Chord {
                pitches,
                duration,
                tie,
            } => {
                let names: Vec<String> = pitches.iter().map(|p| print_pitch(*p)).collect();
                let mut part = format!("<{}>{}", names.join(" "), print_duration(*duration));
                if *tie {
                    part.push('~');
                }
                parts.push(part);
            }
            Event::Rest { duration } => {
                parts.push(format!("r{}", print_duration(*duration)));
            }
            Event::BarCheck => parts.push("|".to_string()),
        }
    }
    format!("{{ {} }}", parts.join(" "))
}
