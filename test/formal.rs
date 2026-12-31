// Formal tests. Expectations come from the LilyPond Notation
// Reference (pitch names, relative octave entry, chords, writing
// rhythms, tuplets, expressive marks), the ABC standard, and the
// MusicXML specification, not from implementation output.

use lilypond::{
    Attachment, ChordNote, Direction, Duration, Event, GraceKind, Mode, Music, Pitch, RepeatKind,
    Step, parse_abc, parse_music, parse_musicxml, print_abc, print_music, print_musicxml,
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
    assert!(
        xml.contains("<tuplet type=\"start\" number=\"1\">"),
        "{xml}"
    );
    assert!(
        xml.contains("<tuplet type=\"stop\" number=\"1\"/>"),
        "{xml}"
    );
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

#[test]
// ABC header and body: key signature sharpens F, an explicit
// accidental holds for the same pitch within the bar and resets at
// the bar line, unit length scales durations, broken rhythm dots
// the first note and halves the second.
fn abc_parse_header_key_accidentals() {
    let music = parse_abc(
        "X:1\nT:Example\nM:3/4\nL:1/8\nQ:1/4=120\nK:G\nF ^C C =C | C A>B c' z2 [CEG]2- |\n",
    )
    .unwrap();
    assert_eq!(
        music.events,
        vec![
            Event::Time { num: 3, den: 4 },
            Event::Tempo {
                text: None,
                duration: Some(Duration::new(1, 4)),
                bpm: Some(120),
            },
            Event::Key {
                pitch: pitch(Step::G, 0, 3),
                mode: Mode::Major,
            },
            note(Step::F, 1, 4, 1, 8),
            note(Step::C, 1, 4, 1, 8),
            note(Step::C, 1, 4, 1, 8),
            note(Step::C, 0, 4, 1, 8),
            Event::BarCheck,
            note(Step::C, 0, 4, 1, 8),
            note(Step::A, 0, 4, 3, 16),
            note(Step::B, 0, 4, 1, 16),
            note(Step::C, 0, 6, 1, 8),
            Event::Rest {
                duration: Duration::new(1, 4),
                attachments: Vec::new(),
            },
            Event::Chord {
                notes: vec![
                    ChordNote {
                        pitch: pitch(Step::C, 0, 4),
                        tie: false,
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
                duration: Duration::new(1, 4),
                tie: true,
                attachments: Vec::new(),
            },
            Event::BarCheck,
        ]
    );
}

#[test]
// ABC tuplets, grace notes, slurs, decorations, dynamics, inline
// fields, and volta repeat with first/second endings. D dorian has
// no sharps or flats, so F stays natural.
fn abc_parse_constructs() {
    let music = parse_abc(
        "L:1/4\n[K:Ddor] [M:6/8] (3:2:3 C D E {/F}G .A !mf!B (c d) |: e |1 f :| |2 g | a\n",
    )
    .unwrap();
    assert_eq!(
        music.events[0],
        Event::Key {
            pitch: pitch(Step::D, 0, 3),
            mode: Mode::Dorian,
        }
    );
    assert_eq!(music.events[1], Event::Time { num: 6, den: 8 });
    assert_eq!(
        music.events[2],
        Event::Tuplet {
            num: 3,
            den: 2,
            events: vec![
                note(Step::C, 0, 4, 1, 4),
                note(Step::D, 0, 4, 1, 4),
                note(Step::E, 0, 4, 1, 4),
            ],
        }
    );
    assert_eq!(
        music.events[3],
        Event::Grace {
            kind: GraceKind::Acciaccatura,
            events: vec![note(Step::F, 0, 4, 1, 4)],
        }
    );
    assert_eq!(music.events[4], note(Step::G, 0, 4, 1, 4));
    assert_eq!(
        music.events[5],
        Event::Note {
            pitch: pitch(Step::A, 0, 4),
            duration: Duration::new(1, 4),
            tie: false,
            attachments: vec![Attachment::Articulation {
                name: "staccato".to_string(),
                direction: Direction::Neutral,
            }],
        }
    );
    assert_eq!(
        music.events[6],
        Event::Note {
            pitch: pitch(Step::B, 0, 4),
            duration: Duration::new(1, 4),
            tie: false,
            attachments: vec![Attachment::Dynamic("mf".to_string())],
        }
    );
    match (&music.events[7], &music.events[8]) {
        (
            Event::Note {
                attachments: start, ..
            },
            Event::Note {
                attachments: end, ..
            },
        ) => {
            assert_eq!(*start, vec![Attachment::SlurStart]);
            assert_eq!(*end, vec![Attachment::SlurEnd]);
        }
        other => panic!("expected slurred notes, got {other:?}"),
    }
    assert_eq!(
        music.events[9],
        Event::Repeat {
            kind: RepeatKind::Volta,
            count: 2,
            events: vec![note(Step::E, 0, 5, 1, 4)],
            alternatives: vec![
                vec![note(Step::F, 0, 5, 1, 4)],
                vec![note(Step::G, 0, 5, 1, 4)],
            ],
        }
    );
    assert_eq!(music.events[10], Event::BarCheck);
    assert_eq!(music.events[11], note(Step::A, 0, 5, 1, 4));
    assert_eq!(music.events.len(), 12);
}

#[test]
// LilyPond -> ABC -> neutral round trip is exact for the mapped
// subset.
fn abc_round_trip() {
    for source in [
        "{ c'4 d'8 e'8 <c' e' g'>2 r4 | cis'4( d'4) cis'2~ cis'2 }",
        "{ \\clef \"bass\" \\key bes \\major \\time 6/8 \\tempo \"Allegro\" 4 = 120 \\tuplet 3/2 { c'8 d' e' } f'4-. | }",
        "{ \\repeat volta 2 { c'4 } \\alternative { { d'4 } { e'4 } } | f'4 }",
        "{ \\acciaccatura f'16 g'4 s2 R1 }",
        "{ c'4\\mf d'\\< e' f'\\! g'-1 }",
    ] {
        let music = parse_music(source).unwrap();
        let abc = print_abc(&music).unwrap();
        assert_eq!(
            parse_abc(&abc).unwrap(),
            music,
            "source: {source}, abc: {abc}"
        );
    }
}

#[test]
// ABC input outside the defined subset is rejected, not dropped.
fn abc_rejects_unsupported_input() {
    assert!(parse_abc("K:G\nV:1\nC\nV:2\nE\n").is_err());
    assert!(parse_abc("K:G\nC\nw: la\n").is_err());
    assert!(parse_abc("L:1/4\n^H\n").is_err());
    assert!(parse_abc("K:G exp ^c\nC\n").is_err());
}

#[test]
// MusicXML score-partwise input: divisions scale durations,
// time-modification recovers nominal tuplet durations, tie start is
// the neutral tie flag, backup with a second voice is simultaneous
// branches, grace notes carry no duration.
fn musicxml_parse_constructs() {
    let xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<score-partwise version="4.0">
<part-list><score-part id="P1"><part-name>Music</part-name></score-part></part-list>
<part id="P1">
<measure number="1">
<attributes><divisions>6</divisions><key><fifths>1</fifths><mode>major</mode></key><time><beats>3</beats><beat-type>4</beat-type></time><clef><sign>G</sign><line>2</line></clef></attributes>
<note><pitch><step>C</step><octave>4</octave></pitch><duration>6</duration><tie type="start"/><voice>1</voice><type>quarter</type><notations><tied type="start"/></notations></note>
<note><pitch><step>C</step><octave>4</octave></pitch><duration>6</duration><tie type="stop"/><voice>1</voice><type>quarter</type><notations><tied type="stop"/></notations></note>
<note><grace slash="yes"/><pitch><step>D</step><octave>4</octave></pitch><voice>1</voice><type>16th</type></note>
<note><pitch><step>E</step><octave>4</octave></pitch><duration>6</duration><voice>1</voice><type>quarter</type></note>
</measure>
<measure number="2">
<note><pitch><step>F</step><alter>1</alter><octave>4</octave></pitch><duration>2</duration><voice>1</voice><type>eighth</type><time-modification><actual-notes>3</actual-notes><normal-notes>2</normal-notes></time-modification><notations><tuplet type="start"/></notations></note>
<note><pitch><step>G</step><octave>4</octave></pitch><duration>2</duration><voice>1</voice><type>eighth</type><time-modification><actual-notes>3</actual-notes><normal-notes>2</normal-notes></time-modification></note>
<note><pitch><step>A</step><octave>4</octave></pitch><duration>2</duration><voice>1</voice><type>eighth</type><time-modification><actual-notes>3</actual-notes><normal-notes>2</normal-notes></time-modification><notations><tuplet type="stop"/></notations></note>
<backup><duration>6</duration></backup>
<note><pitch><step>C</step><octave>3</octave></pitch><duration>18</duration><voice>2</voice><type>half</type><dot/></note>
</measure>
</part>
</score-partwise>
"#;
    let music = parse_musicxml(xml).unwrap();
    assert_eq!(
        music.events,
        vec![
            Event::Key {
                pitch: pitch(Step::G, 0, 3),
                mode: Mode::Major,
            },
            Event::Time { num: 3, den: 4 },
            Event::Clef("treble".to_string()),
            Event::Note {
                pitch: pitch(Step::C, 0, 4),
                duration: Duration::new(1, 4),
                tie: true,
                attachments: Vec::new(),
            },
            note(Step::C, 0, 4, 1, 4),
            Event::Grace {
                kind: GraceKind::Acciaccatura,
                events: vec![note(Step::D, 0, 4, 1, 16)],
            },
            note(Step::E, 0, 4, 1, 4),
            Event::BarCheck,
            Event::Simultaneous(vec![
                vec![Event::Tuplet {
                    num: 3,
                    den: 2,
                    events: vec![
                        note(Step::F, 1, 4, 1, 8),
                        note(Step::G, 0, 4, 1, 8),
                        note(Step::A, 0, 4, 1, 8),
                    ],
                }],
                vec![note(Step::C, 0, 3, 3, 4)],
            ]),
        ]
    );
}

#[test]
// LilyPond -> MusicXML -> neutral round trip is exact for the
// mapped subset.
fn musicxml_round_trip() {
    for source in [
        "{ \\key g \\major \\time 3/4 c'4~ c'4 \\tuplet 3/2 { d'8 e' fis' } | }",
        "{ \\clef \"bass\" \\partial 4 c'4 | d'2. }",
        "{ \\tempo \"Allegro\" 4 = 120 c'4\\mf( d') e'-. | }",
        "{ \\repeat volta 2 { c'4 } \\alternative { { d'4 } { e'4 } } f'4 }",
        "{ \\acciaccatura f'16 g'4 s2 R1 }",
        "{ << { a'4 } \\\\ { c'2 } >> | d'4 }",
        "{ <c'~ e'~ g'>2 <c' e' g'>2 \\break d'4 }",
    ] {
        let music = parse_music(source).unwrap();
        let xml = print_musicxml(&music).unwrap();
        assert_eq!(
            parse_musicxml(&xml).unwrap(),
            music,
            "source: {source}, xml: {xml}"
        );
    }
}

#[test]
// MusicXML input outside the defined subset is rejected.
fn musicxml_rejects_unsupported_input() {
    assert!(parse_musicxml("<score-partwise><part>").is_err());
    assert!(parse_musicxml("<score-timewise></score-timewise>").is_err());
    let two_parts = "<score-partwise><part id=\"P1\"><measure number=\"1\"/></part><part id=\"P2\"><measure number=\"1\"/></part></score-partwise>";
    assert!(parse_musicxml(two_parts).is_err());
    let transpose = "<score-partwise><part id=\"P1\"><measure number=\"1\"><attributes><transpose><diatonic>1</diatonic></transpose></attributes></measure></part></score-partwise>";
    assert!(parse_musicxml(transpose).is_err());
    // Zero transposition is no transposition and is accepted;
    // figured bass stays an explicit error (no neutral form).
    let zero = "<score-partwise><part id=\"P1\"><measure number=\"1\"><attributes><transpose><diatonic>0</diatonic><chromatic>0</chromatic></transpose></attributes></measure></part></score-partwise>";
    assert!(parse_musicxml(zero).is_ok());
    let figured = "<score-partwise><part id=\"P1\"><measure number=\"1\"><figured-bass><figure><figure-number>6</figure-number></figure><duration>1</duration></figured-bass></measure></part></score-partwise>";
    assert!(parse_musicxml(figured).is_err());
}

#[test]
// ABC implicit repeat, shorthand triplet, default unit length from
// metre, minor key, annotation, and bar line variants.
fn abc_parse_more_constructs() {
    // No explicit repeat start: repeats from the beginning.
    let music = parse_abc("L:1/4\nC D :| E\n").unwrap();
    assert_eq!(
        music.events[0],
        Event::Repeat {
            kind: RepeatKind::Volta,
            count: 2,
            events: vec![note(Step::C, 0, 4, 1, 4), note(Step::D, 0, 4, 1, 4)],
            alternatives: Vec::new(),
        }
    );
    // (3 shorthand, default unit 1/8 in 4/4, minor key.
    let music = parse_abc("M:4/4\nK:Am\n(3C D E A2 |\n").unwrap();
    assert_eq!(music.events[0], Event::Time { num: 4, den: 4 });
    assert_eq!(
        music.events[1],
        Event::Key {
            pitch: pitch(Step::A, 0, 3),
            mode: Mode::Minor,
        }
    );
    assert_eq!(
        music.events[2],
        Event::Tuplet {
            num: 3,
            den: 2,
            events: vec![
                note(Step::C, 0, 4, 1, 8),
                note(Step::D, 0, 4, 1, 8),
                note(Step::E, 0, 4, 1, 8),
            ],
        }
    );
    assert_eq!(music.events[3], note(Step::A, 0, 4, 1, 4));
    // Annotation placement and final bar line.
    let music = parse_abc("L:1/4\n\"^text\"C \"_low\"D |]\n").unwrap();
    match &music.events[0] {
        Event::Note { attachments, .. } => assert_eq!(
            *attachments,
            vec![Attachment::Text {
                direction: Direction::Up,
                text: "text".to_string(),
            }]
        ),
        other => panic!("expected note, got {other:?}"),
    }
    assert_eq!(music.events[2], Event::BarLine("|.".to_string()));
}

#[test]
// MusicXML repeat count from times, directed articulation, and
// dorian key round trip through the printer.
fn musicxml_more_round_trip() {
    for source in [
        "{ \\repeat volta 3 { c'4 } d'4 }",
        "{ c'4^. d'4_- }",
        "{ \\key d \\dorian \\clef \"alto\" c'4 }",
        "{ c'4\\< d' e'\\! }",
    ] {
        let music = parse_music(source).unwrap();
        let xml = print_musicxml(&music).unwrap();
        assert_eq!(
            parse_musicxml(&xml).unwrap(),
            music,
            "source: {source}, xml: {xml}"
        );
    }
}

#[test]
// Mutual conversion: LilyPond -> ABC -> neutral -> MusicXML ->
// neutral and the reverse path both preserve the music.
fn mutual_conversion_round_trip() {
    let source = "{ \\key g \\major \\time 3/4 c'4( d'8 e'8) fis'4 | \\tuplet 3/2 { g'8 a' b' } c''4~ c''4 }";
    let music = parse_music(source).unwrap();
    let via_abc = parse_abc(&print_abc(&music).unwrap()).unwrap();
    assert_eq!(via_abc, music);
    let via_abc_xml = parse_musicxml(&print_musicxml(&via_abc).unwrap()).unwrap();
    assert_eq!(via_abc_xml, music);
    let via_xml = parse_musicxml(&print_musicxml(&music).unwrap()).unwrap();
    assert_eq!(via_xml, music);
    let via_xml_abc = parse_abc(&print_abc(&via_xml).unwrap()).unwrap();
    assert_eq!(via_xml_abc, music);
}

#[test]
// Nested tuplets: a tuplet inside a tuplet counts as one slot of
// the outer group in ABC, and carries a distinct bracket number
// with its own actual/normal ratio in MusicXML, while
// time-modification carries the combined ratio (3/2 * 3/2 = 9/4).
fn nested_tuplets() {
    let source = "{ \\tuplet 3/2 { c'8 \\tuplet 3/2 { d'16 e' f' } g'8 } a'4 }";
    let music = parse_music(source).unwrap();
    assert_eq!(
        music.events[0],
        Event::Tuplet {
            num: 3,
            den: 2,
            events: vec![
                note(Step::C, 0, 4, 1, 8),
                Event::Tuplet {
                    num: 3,
                    den: 2,
                    events: vec![
                        note(Step::D, 0, 4, 1, 16),
                        note(Step::E, 0, 4, 1, 16),
                        note(Step::F, 0, 4, 1, 16),
                    ],
                },
                note(Step::G, 0, 4, 1, 8),
            ],
        }
    );
    let abc = print_abc(&music).unwrap();
    assert_eq!(parse_abc(&abc).unwrap(), music, "abc: {abc}");
    // The same nesting written directly in ABC.
    assert_eq!(
        parse_abc("L:1/4\n(3:2:3 C/2 (3:2:3 D/4 E/4 F/4 G/2 A\n").unwrap(),
        music
    );
    let xml = print_musicxml(&music).unwrap();
    assert!(
        xml.contains("<actual-notes>9</actual-notes><normal-notes>4</normal-notes>"),
        "{xml}"
    );
    assert!(
        xml.contains("<tuplet type=\"start\" number=\"2\">"),
        "{xml}"
    );
    assert_eq!(parse_musicxml(&xml).unwrap(), music, "xml: {xml}");
    // Bracketless nested tuplets are inferred from the combined
    // time-modification ratio changing 3/2 -> 9/4 -> 3/2.
    let bracketless = r#"<score-partwise version="4.0"><part id="P1"><measure number="1">
<attributes><divisions>36</divisions></attributes>
<note><pitch><step>C</step><octave>4</octave></pitch><duration>12</duration><voice>1</voice><type>eighth</type><time-modification><actual-notes>3</actual-notes><normal-notes>2</normal-notes></time-modification></note>
<note><pitch><step>D</step><octave>4</octave></pitch><duration>4</duration><voice>1</voice><type>16th</type><time-modification><actual-notes>9</actual-notes><normal-notes>4</normal-notes></time-modification></note>
<note><pitch><step>E</step><octave>4</octave></pitch><duration>4</duration><voice>1</voice><type>16th</type><time-modification><actual-notes>9</actual-notes><normal-notes>4</normal-notes></time-modification></note>
<note><pitch><step>F</step><octave>4</octave></pitch><duration>4</duration><voice>1</voice><type>16th</type><time-modification><actual-notes>9</actual-notes><normal-notes>4</normal-notes></time-modification></note>
<note><pitch><step>G</step><octave>4</octave></pitch><duration>12</duration><voice>1</voice><type>eighth</type><time-modification><actual-notes>3</actual-notes><normal-notes>2</normal-notes></time-modification></note>
<note><pitch><step>A</step><octave>4</octave></pitch><duration>36</duration><voice>1</voice><type>quarter</type></note>
</measure></part></score-partwise>"#;
    assert_eq!(parse_musicxml(bracketless).unwrap(), music);
}

#[test]
// ABC decoration shorthand ~ (roll) and J (slide), long names
// !roll! !lowermordent! !uppermordent! !wedge!, the spacing
// spacer y, and a multi-measure rest count in whole notes.
fn abc_decorations_and_spacer() {
    let music = parse_abc("L:1/4\n~C JD !roll!E !lowermordent!F !uppermordent!G !wedge!A y B Z3\n")
        .unwrap();
    let names: Vec<String> = music
        .events
        .iter()
        .filter_map(|event| match event {
            Event::Note { attachments, .. } => {
                attachments.iter().find_map(|attachment| match attachment {
                    Attachment::Articulation { name, .. } => Some(name.clone()),
                    _ => None,
                })
            }
            _ => None,
        })
        .collect();
    assert_eq!(
        names,
        vec!["roll", "slide", "roll", "mordent", "prall", "staccatissimo"]
    );
    assert_eq!(
        music.events[6],
        Event::Spacer {
            duration: Duration::new(0, 1),
            attachments: Vec::new(),
        }
    );
    assert_eq!(
        music.events[8],
        Event::MultiMeasureRest {
            duration: Duration::new(3, 1),
            attachments: Vec::new(),
        }
    );
    // Roll and slide round-trip through ABC and MusicXML.
    let ornamented = parse_abc("L:1/4\n~C JD\n").unwrap();
    assert_eq!(
        parse_abc(&print_abc(&ornamented).unwrap()).unwrap(),
        ornamented
    );
    assert_eq!(
        parse_musicxml(&print_musicxml(&ornamented).unwrap()).unwrap(),
        ornamented
    );
}

#[test]
// MusicXML direction words beside a metronome in a separate
// direction-type element are tempo text; words alone are a text
// attachment; a sound tempo also makes words tempo text; cue
// notes and unsupported direction types are rejected, not
// silently read as ordinary notes or dropped.
fn musicxml_direction_words_and_cue() {
    let split = r#"<score-partwise version="4.0"><part id="P1"><measure number="1">
<attributes><divisions>1</divisions></attributes>
<direction placement="above"><direction-type><words>Allegro</words></direction-type><direction-type><metronome><beat-unit>quarter</beat-unit><per-minute>132</per-minute></metronome></direction-type></direction>
<note><pitch><step>C</step><octave>4</octave></pitch><duration>1</duration><voice>1</voice><type>quarter</type></note>
<direction placement="above"><direction-type><words>dolce</words></direction-type></direction>
<note><pitch><step>D</step><octave>4</octave></pitch><duration>1</duration><voice>1</voice><type>quarter</type></note>
</measure></part></score-partwise>"#;
    let music = parse_musicxml(split).unwrap();
    assert_eq!(
        music.events,
        vec![
            Event::Tempo {
                text: Some("Allegro".to_string()),
                duration: Some(Duration::new(1, 4)),
                bpm: Some(132),
            },
            note(Step::C, 0, 4, 1, 4),
            Event::Note {
                pitch: pitch(Step::D, 0, 4),
                duration: Duration::new(1, 4),
                tie: false,
                attachments: vec![Attachment::Text {
                    direction: Direction::Up,
                    text: "dolce".to_string(),
                }],
            },
        ]
    );
    let sound = r#"<score-partwise version="4.0"><part id="P1"><measure number="1">
<attributes><divisions>1</divisions></attributes>
<direction placement="above"><direction-type><words>Andante</words></direction-type><sound tempo="72"/></direction>
<note><pitch><step>C</step><octave>4</octave></pitch><duration>1</duration><voice>1</voice><type>quarter</type></note>
</measure></part></score-partwise>"#;
    assert_eq!(
        parse_musicxml(sound).unwrap().events[0],
        Event::Tempo {
            text: Some("Andante".to_string()),
            duration: None,
            bpm: Some(72),
        }
    );
    // Tempo with bpm but no beat unit round-trips via sound tempo.
    let tempo = Music {
        events: vec![
            Event::Tempo {
                text: Some("Andante".to_string()),
                duration: None,
                bpm: Some(72),
            },
            note(Step::C, 0, 4, 1, 4),
        ],
    };
    assert_eq!(
        parse_musicxml(&print_musicxml(&tempo).unwrap()).unwrap(),
        tempo
    );
    let cue = r#"<score-partwise version="4.0"><part id="P1"><measure number="1">
<attributes><divisions>1</divisions></attributes>
<note><cue/><pitch><step>C</step><octave>4</octave></pitch><duration>1</duration><voice>1</voice><type>quarter</type></note>
</measure></part></score-partwise>"#;
    assert!(parse_musicxml(cue).is_err());
    let dashes = r#"<score-partwise version="4.0"><part id="P1"><measure number="1">
<attributes><divisions>1</divisions></attributes>
<direction><direction-type><dashes type="start"/></direction-type></direction>
<note><pitch><step>C</step><octave>4</octave></pitch><duration>1</duration><voice>1</voice><type>quarter</type></note>
</measure></part></score-partwise>"#;
    // Dashes is a span attachment now, not an error.
    assert!(parse_musicxml(dashes).is_ok());
}

#[test]
// Segno and coda are MusicXML direction types and round-trip;
// articulations without a dedicated MusicXML element are carried
// by other-articulation rather than dropped.
fn musicxml_segno_coda_other() {
    for source in ["{ c'4\\segno d'4\\coda }", "{ c'4\\espressivo }"] {
        let music = parse_music(source).unwrap();
        let xml = print_musicxml(&music).unwrap();
        assert_eq!(parse_musicxml(&xml).unwrap(), music, "xml: {xml}");
    }
    let xml = print_musicxml(&parse_music("{ c'4\\segno }").unwrap()).unwrap();
    assert!(
        xml.contains("<direction-type><segno/></direction-type>"),
        "{xml}"
    );
}

#[test]
// Extended trill span in all three formats: LilyPond
// \startTrillSpan / \stopTrillSpan, ABC !trill(! .. !trill)!,
// MusicXML trill-mark with wavy-line start/stop. A wavy-line
// continue in between is a span interior marker, no event.
fn extended_trill_span() {
    let music = parse_music("{ c'4\\startTrillSpan d'4 e'4\\stopTrillSpan }").unwrap();
    let attachments: Vec<Vec<Attachment>> = music
        .events
        .iter()
        .filter_map(|event| match event {
            Event::Note { attachments, .. } => Some(attachments.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(
        attachments,
        vec![
            vec![Attachment::TrillStart],
            vec![],
            vec![Attachment::TrillEnd]
        ]
    );
    assert_eq!(parse_music(&print_music(&music)).unwrap(), music);
    let abc = print_abc(&music).unwrap();
    assert!(abc.contains("!trill(!"), "abc: {abc}");
    assert!(abc.contains("!trill)!"), "abc: {abc}");
    assert_eq!(parse_abc(&abc).unwrap(), music);
    let xml = print_musicxml(&music).unwrap();
    assert!(xml.contains("<trill-mark/>"), "xml: {xml}");
    assert!(xml.contains("<wavy-line type=\"start\""), "xml: {xml}");
    assert!(xml.contains("<wavy-line type=\"stop\""), "xml: {xml}");
    assert_eq!(parse_musicxml(&xml).unwrap(), music);
    // Wavy-line continue between start and stop adds nothing.
    let with_continue = r#"<score-partwise version="4.0"><part id="P1"><measure number="1"><attributes><divisions>1</divisions></attributes>
<note><pitch><step>C</step><octave>4</octave></pitch><duration>1</duration><voice>1</voice><type>quarter</type><notations><ornaments><trill-mark/><wavy-line type="start" number="1"/></ornaments></notations></note>
<note><pitch><step>D</step><octave>4</octave></pitch><duration>1</duration><voice>1</voice><type>quarter</type><notations><ornaments><wavy-line type="continue" number="1"/></ornaments></notations></note>
<note><pitch><step>E</step><octave>4</octave></pitch><duration>1</duration><voice>1</voice><type>quarter</type><notations><ornaments><wavy-line type="stop" number="1"/></ornaments></notations></note>
</measure></part></score-partwise>"#;
    assert_eq!(parse_musicxml(with_continue).unwrap(), music);
}

#[test]
// ABC U: redefines a decoration symbol for the tune: T normally
// means trill, here it means accent; a new symbol N means trill;
// ~ redefined to a plain trill. Unknown decorations and symbols
// conflicting with note letters are errors at the definition.
fn abc_user_defined_symbols() {
    let source = "X:1\nL:1/4\nU: T = !accent!\nU: N = !trill!\nU: ~ = !fermata!\nK:C\nTC ND ~E |\n";
    let music = parse_abc(source).unwrap();
    let names: Vec<Vec<Attachment>> = music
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
        names,
        vec![
            vec![articulation("accent")],
            vec![articulation("trill")],
            vec![articulation("fermata")],
        ]
    );
    assert!(parse_abc("X:1\nU: T = !nosuch!\nK:C\nTC |\n").is_err());
    assert!(parse_abc("X:1\nU: C = !trill!\nK:C\nCC |\n").is_err());
    assert!(parse_abc("X:1\nU: TT = !trill!\nK:C\nTC |\n").is_err());
}

#[test]
// ABC symbol lines align like lyrics on previous notes/chords:
// * skips a note, | advances to the next bar, rests take no
// symbol, adjacent s: lines stack on the same notes, and a
// later s: line continues after the aligned notes. The stacked
// example is the ABC standard's own equivalence.
fn abc_symbol_lines() {
    let attachments_of = |source: &str| -> Vec<Vec<Attachment>> {
        parse_abc(source)
            .unwrap()
            .events
            .iter()
            .filter_map(|event| match event {
                Event::Note { attachments, .. } | Event::Chord { attachments, .. } => {
                    Some(attachments.clone())
                }
                _ => None,
            })
            .collect()
    };
    let articulation = |name: &str| Attachment::Articulation {
        name: name.to_string(),
        direction: Direction::Neutral,
    };
    // Stacked s: lines from the standard: "C" on first C, "Am"
    // and !>! (accent) on E; the rest z takes no symbol.
    let stacked = "X:1\nL:1/4\nK:C\nC2 C2 Ez A2|\ns: \"C\" * \"Am\" * |\ns: * * !>! * |\n";
    assert_eq!(
        attachments_of(stacked),
        vec![
            vec![Attachment::Text {
                direction: Direction::Neutral,
                text: "C".to_string()
            }],
            vec![],
            vec![
                Attachment::Text {
                    direction: Direction::Neutral,
                    text: "Am".to_string()
                },
                articulation("accent")
            ],
            vec![],
        ]
    );
    // Bar advance and continuation after aligned notes.
    let continued = "X:1\nL:1/4\nK:C\nC D | E F |\ns: !pp! | !f! *\nG A |\ns: !trill! *\n";
    assert_eq!(
        attachments_of(continued),
        vec![
            vec![Attachment::Dynamic("pp".to_string())],
            vec![],
            vec![Attachment::Dynamic("f".to_string())],
            vec![],
            vec![articulation("trill")],
            vec![],
        ]
    );
    // More symbols than notes is an error, not a silent drop.
    assert!(parse_abc("X:1\nL:1/4\nK:C\nC |\ns: * !f!\n").is_err());
}

#[test]
// U: definitions may be annotations, and !nil! de-assigns a
// symbol so it produces nothing. Symbols outside H-W, h-w, ~
// are not redefinable.
fn abc_user_symbol_annotation_and_nil() {
    let source = "X:1\nL:1/4\nU: p = \"^+\"\nU: T = !nil!\nK:C\npC TD |\n";
    let music = parse_abc(source).unwrap();
    let attachments: Vec<Vec<Attachment>> = music
        .events
        .iter()
        .filter_map(|event| match event {
            Event::Note { attachments, .. } => Some(attachments.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(
        attachments,
        vec![
            vec![Attachment::Text {
                direction: Direction::Up,
                text: "+".to_string()
            }],
            vec![],
        ]
    );
    assert!(parse_abc("X:1\nU: . = !accent!\nK:C\n.C |\n").is_err());
}

#[test]
// Sustain pedal and octave shift have neutral forms (LilyPond
// \sustainOn/\sustainOff and \ottava, MusicXML pedal and
// octave-shift directions) and are ABC conversion errors, since
// ABC has neither. Pedal change/sostenuto, harmony, lyric, and
// cue notes stay explicit MusicXML errors: harmony needs a
// chord-symbol form distinct from annotation text, lyrics a
// syllable alignment form, and cue a flag with a sounding
// part; none is defined yet.
fn pedal_and_ottava() {
    let music =
        parse_music("{ \\ottava #1 c'4\\sustainOn d'4\\sustainOff \\ottava #0 e'4 }").unwrap();
    assert_eq!(music.events[0], Event::Ottava(1));
    assert_eq!(music.events[3], Event::Ottava(0));
    assert_eq!(parse_music(&print_music(&music)).unwrap(), music);
    let xml = print_musicxml(&music).unwrap();
    assert!(xml.contains("<pedal type=\"start\"/>"), "xml: {xml}");
    assert!(xml.contains("<pedal type=\"stop\"/>"), "xml: {xml}");
    assert!(
        xml.contains("<octave-shift type=\"down\" size=\"8\"/>"),
        "xml: {xml}"
    );
    assert!(
        xml.contains("<octave-shift type=\"stop\" size=\"8\"/>"),
        "xml: {xml}"
    );
    assert_eq!(parse_musicxml(&xml).unwrap(), music);
    assert!(print_abc(&music).is_err());
    // 8vb and 15ma sizes.
    for (lily, kind, size) in [(-1, "up", 8), (2, "down", 15), (-2, "up", 15)] {
        let music = parse_music(&format!("{{ \\ottava #{lily} c'4 }}")).unwrap();
        let xml = print_musicxml(&music).unwrap();
        assert!(
            xml.contains(&format!("<octave-shift type=\"{kind}\" size=\"{size}\"/>")),
            "xml: {xml}"
        );
        assert_eq!(parse_musicxml(&xml).unwrap(), music);
    }
    let wrap = |inner: &str| {
        format!(
            "<score-partwise version=\"4.0\"><part id=\"P1\"><measure number=\"1\">\
             <attributes><divisions>1</divisions></attributes>{inner}</measure></part></score-partwise>"
        )
    };
    let note = "<note><pitch><step>C</step><octave>4</octave></pitch><duration>1</duration><voice>1</voice><type>quarter</type></note>";
    assert!(
        parse_musicxml(&wrap(&format!(
            "<direction><direction-type><pedal type=\"change\"/></direction-type></direction>{note}"
        )))
        .is_err()
    );
    assert!(
        parse_musicxml(&wrap(&format!(
            "<harmony><root><root-step>C</root-step></root><kind>major</kind></harmony>{note}"
        )))
        .is_err()
    );
    assert!(parse_musicxml(&wrap(
        "<note><pitch><step>C</step><octave>4</octave></pitch><duration>1</duration><voice>1</voice><type>quarter</type><lyric><text>la</text></lyric></note>"
    ))
    .is_err());
}

#[test]
// MusicXML dashes and bracket directions are span attachments
// with number and line-end preserved; continue is an interior
// marker. They round-trip in MusicXML and in the literal
// LilyPond span form, and are ABC conversion errors.
fn dashes_and_bracket_spans() {
    let xml = r#"<score-partwise version="4.0"><part id="P1"><measure number="1">
<attributes><divisions>1</divisions></attributes>
<direction><direction-type><dashes type="start" number="2"/></direction-type></direction>
<direction><direction-type><bracket type="start" line-end="down"/></direction-type></direction>
<note><pitch><step>C</step><octave>4</octave></pitch><duration>1</duration><voice>1</voice><type>quarter</type></note>
<direction><direction-type><dashes type="continue" number="2"/></direction-type></direction>
<note><pitch><step>D</step><octave>4</octave></pitch><duration>1</duration><voice>1</voice><type>quarter</type></note>
<direction><direction-type><dashes type="stop" number="2"/></direction-type></direction>
<direction><direction-type><bracket type="stop" line-end="up"/></direction-type></direction>
<note><pitch><step>E</step><octave>4</octave></pitch><duration>1</duration><voice>1</voice><type>quarter</type></note>
</measure></part></score-partwise>"#;
    let music = parse_musicxml(xml).unwrap();
    let attachments: Vec<Vec<Attachment>> = music
        .events
        .iter()
        .filter_map(|event| match event {
            Event::Note { attachments, .. } => Some(attachments.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(
        attachments,
        vec![
            vec![
                Attachment::DashesStart { number: Some(2) },
                Attachment::BracketStart {
                    number: None,
                    line_end: Some("down".to_string()),
                },
            ],
            vec![],
            vec![
                Attachment::DashesEnd { number: Some(2) },
                Attachment::BracketEnd {
                    number: None,
                    line_end: Some("up".to_string()),
                },
            ],
        ]
    );
    assert_eq!(
        parse_musicxml(&print_musicxml(&music).unwrap()).unwrap(),
        music
    );
    assert_eq!(parse_music(&print_music(&music)).unwrap(), music);
    assert!(print_abc(&music).is_err());
}

#[test]
// ABC m: macros replace a pattern in the body, & overlays the
// following music on the music since the last bar line as
// simultaneous branches, and I:linebreak declares a line-break
// symbol. Empty overlay branches and recursive macros error.
fn abc_macro_overlay_linebreak() {
    // Macro from the ABC standard's shape: ~g2 is a grace note
    // plus a half note, expanded at each use.
    let macroed = parse_abc("X:1\nL:1/4\nm: ~g2 = {g}g2\nK:C\n~g2 ~g2 |\n").unwrap();
    let plain = parse_abc("X:1\nL:1/4\nK:C\n{g}g2 {g}g2 |\n").unwrap();
    assert_eq!(macroed, plain);
    // A later definition replaces an earlier one.
    let redefined = parse_abc("X:1\nL:1/4\nm: ~g2 = {g}g2\nm: ~g2 = g2\nK:C\n~g2 |\n").unwrap();
    assert_eq!(redefined, parse_abc("X:1\nL:1/4\nK:C\ng2 |\n").unwrap());
    assert!(parse_abc("X:1\nm: ~g2 =\nK:C\nC |\n").is_err());
    // A pattern may contain n as a note placeholder: On/ plays
    // the note with the note below it, for any note.
    let placeholder = parse_abc("X:1\nL:1/4\nm: On/ = [n/n,/]\nK:C\nOC/ O^F/ |\n").unwrap();
    assert_eq!(
        placeholder,
        parse_abc("X:1\nL:1/4\nK:C\n[C/C,/] [^F/^F,/] |\n").unwrap()
    );
    assert!(parse_abc("X:1\nL:1/4\nm: ~g2 = ~g2\nK:C\n~g2 |\n").is_err());
    // Overlay: E G sounds with C D; context stays outside.
    let overlay = parse_abc("X:1\nL:1/4\nK:C\nC D & E G | A |\n").unwrap();
    let simultaneous = overlay
        .events
        .iter()
        .find(|event| matches!(event, Event::Simultaneous(_)))
        .expect("overlay branches");
    let Event::Simultaneous(branches) = simultaneous else {
        unreachable!()
    };
    assert_eq!(branches.len(), 2);
    assert_eq!(branches[0].len(), 2);
    assert_eq!(branches[1].len(), 2);
    // Overlay round-trips through LilyPond and MusicXML.
    assert_eq!(parse_music(&print_music(&overlay)).unwrap(), overlay);
    assert_eq!(
        parse_musicxml(&print_musicxml(&overlay).unwrap()).unwrap(),
        overlay
    );
    // Three branches with a second &.
    let three = parse_abc("X:1\nL:1/4\nK:C\nC & E & G |\n").unwrap();
    assert!(matches!(
        three.events.iter().find(|e| matches!(e, Event::Simultaneous(_))),
        Some(Event::Simultaneous(branches)) if branches.len() == 3
    ));
    assert!(parse_abc("X:1\nL:1/4\nK:C\n& E |\n").is_err());
    // %%score defines multi-voice layout, undefined here;
    // typesetting directives are read, not represented.
    assert!(parse_abc("X:1\n%%score {1 2}\nL:1/4\nK:C\nC |\n").is_err());
    assert!(parse_abc("X:1\n%%titlefont Times 16\nL:1/4\nK:C\nC |\n").is_ok());
    assert!(parse_abc("X:1\nL:1/4\nK:C\nC & |\n").is_err());
    // I:linebreak $ makes $ a line break; <none> removes it.
    let broken = parse_abc("X:1\nL:1/4\nI:linebreak $\nK:C\nC D $ E |\n").unwrap();
    assert!(broken.events.contains(&Event::LineBreak));
    assert!(parse_abc("X:1\nL:1/4\nI:linebreak <none>\nK:C\nC $ E |\n").is_err());
    // Options combine: <EOL> $ still makes $ a line break.
    let combined = parse_abc("X:1\nL:1/4\nI:linebreak <EOL> $\nK:C\nC $ E |\n").unwrap();
    assert!(combined.events.contains(&Event::LineBreak));
}
