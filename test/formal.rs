// Formal tests. Expectations come from the LilyPond Notation
// Reference (pitch names, relative octave entry, chords, writing
// rhythms, tuplets, expressive marks), the ABC standard, and the
// MusicXML specification, not from implementation output.

use lilypond::{
    Attachment, ChordNote, Direction, Duration, Event, GraceKind, Mode, Pitch, RepeatKind, Step,
    parse_music, print_abc, print_music, print_musicxml,
};

// Pitch helper.
fn pitch(step: Step, alter: i32, octave: i32) -> Pitch {
    Pitch {
        step,
        alter,
        octave,
    }
}

// Note pitches of a parsed expression, top level only.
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

// Plain note event helper.
fn note(step: Step, alter: i32, octave: i32, num: u32, den: u32) -> Event {
    Event::Note {
        pitch: pitch(step, alter, octave),
        duration: Duration::new(num, den),
        tie: false,
        attachments: Vec::new(),
    }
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
// Accidentals: is sharp, es flat, isis/eses double; es/as are the
// contracted Dutch forms for E-flat and A-flat, ees/aes also work.
fn accidentals() {
    assert_eq!(
        note_pitches("{ cis' des' cisis' deses' es' as' ees' aes' eses' ases' }"),
        vec![
            pitch(Step::C, 1, 4),
            pitch(Step::D, -1, 4),
            pitch(Step::C, 2, 4),
            pitch(Step::D, -2, 4),
            pitch(Step::E, -1, 4),
            pitch(Step::A, -1, 4),
            pitch(Step::E, -1, 4),
            pitch(Step::A, -1, 4),
            pitch(Step::E, -2, 4),
            pitch(Step::A, -2, 4),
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
// No start pitch: the first note is written in absolute pitch.
fn relative_without_start_pitch() {
    assert_eq!(
        note_pitches("\\relative { c'' g c }"),
        vec![
            pitch(Step::C, 0, 5),
            pitch(Step::G, 0, 4),
            pitch(Step::C, 0, 5),
        ]
    );
}

#[test]
// Fixed mode: unmarked notes sit in the reference octave.
fn fixed_octaves() {
    assert_eq!(
        note_pitches("\\fixed c' { c e g c' g, }"),
        vec![
            pitch(Step::C, 0, 4),
            pitch(Step::E, 0, 4),
            pitch(Step::G, 0, 4),
            pitch(Step::C, 0, 5),
            pitch(Step::G, 0, 3),
        ]
    );
}

#[test]
// Durations: reciprocal numbers, dots, inheritance, scaling.
// Scaling factors are part of the duration and are inherited.
fn durations() {
    let music = parse_music("{ c'4 d'8 e' f'2. g'4*2/3 a' b'4*2*3/2 }").unwrap();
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
            Duration::new(1, 6),
            Duration::new(3, 4),
        ]
    );
}

#[test]
// Breve, longa, and maxima durations.
fn long_durations() {
    let music = parse_music("{ c'\\breve d'\\longa e'\\maxima f'\\breve. }").unwrap();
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
            Duration::new(2, 1),
            Duration::new(4, 1),
            Duration::new(8, 1),
            Duration::new(3, 1),
        ]
    );
}

#[test]
// Default duration of the first note is a quarter note.
fn default_duration() {
    let music = parse_music("{ c' }").unwrap();
    assert_eq!(music.events, vec![note(Step::C, 0, 4, 1, 4)]);
}

#[test]
// Chord with duration after >, rest, spacer, multi-measure rest,
// bar check, tie, per-note chord tie.
fn chord_rest_bar_tie() {
    let music = parse_music("{ <c'~ e' g'>2 r4 s8 R1 | c'4~ c' }").unwrap();
    assert_eq!(
        music.events,
        vec![
            Event::Chord {
                notes: vec![
                    ChordNote {
                        pitch: pitch(Step::C, 0, 4),
                        tie: true,
                    },
                    ChordNote {
                        pitch: pitch(Step::E, 0, 4),
                        tie: false,
                    },
                    ChordNote {
                        pitch: pitch(Step::G, 0, 4),
                        tie: false,
                    },
                ],
                duration: Duration::new(1, 2),
                tie: false,
                attachments: Vec::new(),
            },
            Event::Rest {
                duration: Duration::new(1, 4),
                attachments: Vec::new(),
            },
            Event::Spacer {
                duration: Duration::new(1, 8),
                attachments: Vec::new(),
            },
            Event::MultiMeasureRest {
                duration: Duration::new(1, 1),
                attachments: Vec::new(),
            },
            Event::BarCheck,
            Event::Note {
                pitch: pitch(Step::C, 0, 4),
                duration: Duration::new(1, 4),
                tie: true,
                attachments: Vec::new(),
            },
            note(Step::C, 0, 4, 1, 4),
        ]
    );
}

#[test]
// Relative chord: first note relative to previous reference,
// remaining notes relative within the chord; q repeats the chord.
fn relative_chord_and_repetition() {
    let music = parse_music("\\relative c' { <c e g>4 q }").unwrap();
    let notes: Vec<ChordNote> = [Step::C, Step::E, Step::G]
        .iter()
        .map(|step| ChordNote {
            pitch: pitch(*step, 0, 4),
            tie: false,
        })
        .collect();
    assert_eq!(
        music.events,
        vec![
            Event::Chord {
                notes: notes.clone(),
                duration: Duration::new(1, 4),
                tie: false,
                attachments: Vec::new(),
            },
            Event::Chord {
                notes,
                duration: Duration::new(1, 4),
                tie: false,
                attachments: Vec::new(),
            },
        ]
    );
}

#[test]
// Tuplets: \tuplet 3/2 plays three in the time of two; inner
// durations stay nominal. \times 2/3 is the same group.
fn tuplets() {
    let expected = vec![Event::Tuplet {
        num: 3,
        den: 2,
        events: vec![
            note(Step::C, 0, 4, 1, 8),
            note(Step::D, 0, 4, 1, 8),
            note(Step::E, 0, 4, 1, 8),
        ],
    }];
    assert_eq!(
        parse_music("{ \\tuplet 3/2 { c'8 d' e' } }")
            .unwrap()
            .events,
        expected
    );
    assert_eq!(
        parse_music("{ \\times 2/3 { c'8 d' e' } }").unwrap().events,
        expected
    );
    // Optional tuplet span duration.
    assert_eq!(
        parse_music("{ \\tuplet 3/2 4 { c'8 d' e' } }")
            .unwrap()
            .events,
        expected
    );
}

#[test]
// Slurs, phrasing slurs, beams, articulations, dynamics, fingering.
fn attachments() {
    let music =
        parse_music("{ c'4( d') e'8[ f'] g'4-. a'-> b'-- c''-1 d''\\mf e''\\< f''\\! }").unwrap();
    let attachments: Vec<Vec<Attachment>> = music
        .events
        .iter()
        .filter_map(|event| match event {
            Event::Note { attachments, .. } => Some(attachments.clone()),
            _ => None,
        })
        .collect();
    let articulation = |name: &str| Attachment::Articulation {
        name: name.to_string(),
        direction: Direction::Neutral,
    };
    assert_eq!(
        attachments,
        vec![
            vec![Attachment::SlurStart],
            vec![Attachment::SlurEnd],
            vec![Attachment::BeamStart],
            vec![Attachment::BeamEnd],
            vec![articulation("staccato")],
            vec![articulation("accent")],
            vec![articulation("tenuto")],
            vec![Attachment::Fingering(1)],
            vec![Attachment::Dynamic("mf".to_string())],
            vec![Attachment::CrescendoStart],
            vec![Attachment::HairpinEnd],
        ]
    );
}

#[test]
// Clef, key, time, partial, tempo, bar line, breaks.
fn context_commands() {
    let music = parse_music(
        "{ \\clef \"treble\" \\key g \\major \\time 3/4 \\partial 4 \\tempo \"Allegro\" 4 = 120 c'4 \\bar \"|.\" \\break }",
    )
    .unwrap();
    assert_eq!(
        music.events,
        vec![
            Event::Clef("treble".to_string()),
            Event::Key {
                pitch: pitch(Step::G, 0, 3),
                mode: Mode::Major,
            },
            Event::Time { num: 3, den: 4 },
            Event::Partial(Duration::new(1, 4)),
            Event::Tempo {
                text: Some("Allegro".to_string()),
                duration: Some(Duration::new(1, 4)),
                bpm: Some(120),
            },
            note(Step::C, 0, 4, 1, 4),
            Event::BarLine("|.".to_string()),
            Event::LineBreak,
        ]
    );
}

#[test]
// Repeat with alternatives, grace notes, simultaneous branches.
fn repeat_grace_simultaneous() {
    let music = parse_music(
        "{ \\repeat volta 2 { c'4 } \\alternative { { d'4 } { e'4 } } \\acciaccatura f'16 g'4 << { a'4 } \\\\ { c'4 } >> }",
    )
    .unwrap();
    assert_eq!(
        music.events,
        vec![
            Event::Repeat {
                kind: RepeatKind::Volta,
                count: 2,
                events: vec![note(Step::C, 0, 4, 1, 4)],
                alternatives: vec![
                    vec![note(Step::D, 0, 4, 1, 4)],
                    vec![note(Step::E, 0, 4, 1, 4)],
                ],
            },
            Event::Grace {
                kind: GraceKind::Acciaccatura,
                events: vec![note(Step::F, 0, 4, 1, 16)],
            },
            note(Step::G, 0, 4, 1, 4),
            Event::Simultaneous(vec![
                vec![note(Step::A, 0, 4, 1, 4)],
                vec![note(Step::C, 0, 4, 1, 4)],
            ]),
        ]
    );
}

#[test]
// Version line and line/block comments are accepted.
fn version_and_comments() {
    let music = parse_music(
        "\\version \"2.24.0\"\n{ c'4 % comment\n d' %{ block %{ nested %} comment %} e' }",
    )
    .unwrap();
    assert_eq!(music.events.len(), 3);
}

#[test]
// Round trip through canonical printing is stable.
fn print_round_trip() {
    for source in [
        "{ c'4 d'8 e'8 f'2. }",
        "{ <c' e' g'>2 r4 | cis''4~ cis''4 }",
        "\\relative c' { c d e f g a b c }",
        "{ \\clef \"bass\" \\key bes \\major \\time 6/8 \\tuplet 3/2 { c'8( d' e') } f'4-. | }",
        "{ \\repeat volta 2 { c'4 } \\alternative { { d'4 } { e'4 } } \\grace { f'16 } g'4 }",
        "{ es'4 as' ases' c'\\breve s2 R1 }",
        "{ << { a'4 } \\\\ { c'4 } >> }",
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
    assert!(parse_music("{ c'99999999999999999999 }").is_err());
    assert!(parse_music("{ cisisis' }").is_err());
    assert!(parse_music("{ \\tuplet 3/0 { c' } }").is_err());
    assert!(parse_music("{ r4~ }").is_err());
}

#[test]
// ABC: middle C is C, unit length 1/4, chord, rest, tie, slur,
// triplet (3:2:3, accidental holds within the bar.
fn abc_output() {
    let music = parse_music("{ c'4 d'8 e'8 <c' e' g'>2 r4 | cis'4( d'4) cis'2~ cis'2 }").unwrap();
    assert_eq!(
        print_abc(&music).unwrap(),
        "L:1/4\nC D/2 E/2 [CEG]2 z | (^C D) C2- C2\n"
    );
    let triplet = parse_music("{ \\tuplet 3/2 { c'8 d' e' } f'4 }").unwrap();
    assert_eq!(
        print_abc(&triplet).unwrap(),
        "L:1/4\n(3:2:3 C/2 D/2 E/2 F\n"
    );
    // Key signature suppresses the F sharp accidental.
    let keyed = parse_music("{ \\key g \\major fis'4 }").unwrap();
    assert_eq!(print_abc(&keyed).unwrap(), "L:1/4\n[K:G] F\n");
}

#[test]
// ABC conversion rejects what it cannot represent.
fn abc_rejects_unsupported() {
    let music = parse_music("{ << { a'4 } \\\\ { c'4 } >> }").unwrap();
    assert!(print_abc(&music).is_err());
}

#[test]
// MusicXML: pitch step/alter/octave, divisions, tie start/stop,
// tuplet time-modification 3 in the time of 2, key fifths.
fn musicxml_output() {
    let music = parse_music("{ \\key g \\major c'4~ c'4 \\tuplet 3/2 { d'8 e' fis' } | }").unwrap();
    let xml = print_musicxml(&music).unwrap();
    assert!(xml.contains("<score-partwise version=\"4.0\">"), "{xml}");
    assert!(xml.contains("<fifths>1</fifths>"), "{xml}");
    assert!(
        xml.contains("<pitch><step>C</step><octave>4</octave></pitch>"),
        "{xml}"
    );
    assert!(xml.contains("<tie type=\"start\"/>"), "{xml}");
    assert!(xml.contains("<tie type=\"stop\"/>"), "{xml}");
    assert!(
        xml.contains(
            "<time-modification><actual-notes>3</actual-notes><normal-notes>2</normal-notes></time-modification>"
        ),
        "{xml}"
    );
    assert!(xml.contains("<tuplet type=\"start\"/>"), "{xml}");
    assert!(xml.contains("<tuplet type=\"stop\"/>"), "{xml}");
    // F sharp is in the key signature: no accidental element.
    assert!(!xml.contains("<accidental>"), "{xml}");
    // Divisions make triplet eighths integral: sounding 1/12 whole
    // note is 1/3 quarter, so divisions is a multiple of 3.
    assert!(xml.contains("<divisions>3</divisions>"), "{xml}");
}

#[test]
// MusicXML simultaneous branches become voices with backup.
fn musicxml_simultaneous() {
    let music = parse_music("{ << { a'4 } \\\\ { c'2 } >> }").unwrap();
    let xml = print_musicxml(&music).unwrap();
    assert!(xml.contains("<voice>2</voice>"), "{xml}");
    assert!(xml.contains("<backup>"), "{xml}");
}
