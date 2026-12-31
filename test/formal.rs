// Formal tests. Expectations come from the LilyPond Notation
// Reference (pitch names, relative octave entry, chords, writing
// rhythms), not from implementation output.

use lilypond::{Duration, Event, Pitch, Step, parse_music, print_music};

// Pitch helper.
fn pitch(step: Step, alter: i32, octave: i32) -> Pitch {
    Pitch {
        step,
        alter,
        octave,
    }
}

// Note pitches of a parsed expression.
fn note_pitches(source: &str) -> Vec<Pitch> {
    parse_music(source)
        .unwrap()
        .events
        .iter()
        .filter_map(|event| match event {
            Event::Note { pitch, .. } => Some(*pitch),
            _ => None,
        })
        .collect()
}

#[test]
// Absolute octave: c is below middle C, c' is middle C.
fn absolute_octaves() {
    assert_eq!(
        note_pitches("{ c c' c'' c, }"),
        vec![
            pitch(Step::C, 0, 3),
            pitch(Step::C, 0, 4),
            pitch(Step::C, 0, 5),
            pitch(Step::C, 0, 2),
        ]
    );
}

#[test]
// Accidentals: is sharp, es flat, isis/eses double.
fn accidentals() {
    assert_eq!(
        note_pitches("{ cis' des' cisis' deses' }"),
        vec![
            pitch(Step::C, 1, 4),
            pitch(Step::D, -1, 4),
            pitch(Step::C, 2, 4),
            pitch(Step::D, -2, 4),
        ]
    );
}

#[test]
// Relative mode: each note within a fourth of the previous one;
// the manual's scale example ascends through the octave.
fn relative_scale() {
    assert_eq!(
        note_pitches("\\relative c' { c d e f g a b c }"),
        vec![
            pitch(Step::C, 0, 4),
            pitch(Step::D, 0, 4),
            pitch(Step::E, 0, 4),
            pitch(Step::F, 0, 4),
            pitch(Step::G, 0, 4),
            pitch(Step::A, 0, 4),
            pitch(Step::B, 0, 4),
            pitch(Step::C, 0, 5),
        ]
    );
}

#[test]
// Relative octave marks shift by whole octaves.
fn relative_octave_marks() {
    assert_eq!(
        note_pitches("\\relative c' { c c' c, }"),
        vec![
            pitch(Step::C, 0, 4),
            pitch(Step::C, 0, 5),
            pitch(Step::C, 0, 4),
        ]
    );
}

#[test]
// Durations: reciprocal numbers, dots, inheritance, scaling.
fn durations() {
    let music = parse_music("{ c'4 d'8 e' f'2. g'4*2/3 }").unwrap();
    let durations: Vec<Duration> = music
        .events
        .iter()
        .filter_map(|event| match event {
            Event::Note { duration, .. } => Some(*duration),
            _ => None,
        })
        .collect();
    assert_eq!(
        durations,
        vec![
            Duration::new(1, 4),
            Duration::new(1, 8),
            Duration::new(1, 8),
            Duration::new(3, 4),
            Duration::new(1, 6),
        ]
    );
}

#[test]
// Default duration of the first note is a quarter note.
fn default_duration() {
    let music = parse_music("{ c' }").unwrap();
    assert_eq!(
        music.events,
        vec![Event::Note {
            pitch: pitch(Step::C, 0, 4),
            duration: Duration::new(1, 4),
            tie: false,
        }]
    );
}

#[test]
// Chord with duration after >, rest, bar check, tie.
fn chord_rest_bar_tie() {
    let music = parse_music("{ <c' e' g'>2 r4 | c'4~ c' }").unwrap();
    assert_eq!(
        music.events,
        vec![
            Event::Chord {
                pitches: vec![
                    pitch(Step::C, 0, 4),
                    pitch(Step::E, 0, 4),
                    pitch(Step::G, 0, 4),
                ],
                duration: Duration::new(1, 2),
                tie: false,
            },
            Event::Rest {
                duration: Duration::new(1, 4)
            },
            Event::BarCheck,
            Event::Note {
                pitch: pitch(Step::C, 0, 4),
                duration: Duration::new(1, 4),
                tie: true,
            },
            Event::Note {
                pitch: pitch(Step::C, 0, 4),
                duration: Duration::new(1, 4),
                tie: false,
            },
        ]
    );
}

#[test]
// Relative chord: first note relative to previous reference,
// remaining notes relative within the chord; q repeats the chord.
fn relative_chord_and_repetition() {
    let music = parse_music("\\relative c' { <c e g>4 q }").unwrap();
    let expected = vec![
        pitch(Step::C, 0, 4),
        pitch(Step::E, 0, 4),
        pitch(Step::G, 0, 4),
    ];
    assert_eq!(
        music.events,
        vec![
            Event::Chord {
                pitches: expected.clone(),
                duration: Duration::new(1, 4),
                tie: false,
            },
            Event::Chord {
                pitches: expected,
                duration: Duration::new(1, 4),
                tie: false,
            },
        ]
    );
}

#[test]
// Version line and comments are accepted.
fn version_and_comments() {
    let music = parse_music("\\version \"2.24.0\"\n{ c'4 % comment\n d' }").unwrap();
    assert_eq!(music.events.len(), 2);
}

#[test]
// Round trip through canonical printing is stable.
fn print_round_trip() {
    for source in [
        "{ c'4 d'8 e'8 f'2. }",
        "{ <c' e' g'>2 r4 | cis''4~ cis''4 }",
        "\\relative c' { c d e f g a b c }",
    ] {
        let music = parse_music(source).unwrap();
        let printed = print_music(&music);
        assert_eq!(parse_music(&printed).unwrap(), music, "source: {source}");
    }
}

#[test]
// Invalid input is rejected.
fn rejects_invalid() {
    assert!(parse_music("{ c'3 }").is_err());
    assert!(parse_music("{ q4 }").is_err());
    assert!(parse_music("{ < >4 }").is_err());
    assert!(parse_music("{ c' } trailing").is_err());
}
