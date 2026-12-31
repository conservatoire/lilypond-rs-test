// Deterministic property round-trip tests. A fixed-seed generator
// (no external dependency) builds neutral music inside the subset
// that LilyPond, ABC, and MusicXML all represent exactly, per the
// LilyPond Notation Reference, the ABC standard, and the MusicXML
// specification. Every generated case must round-trip through all
// three formats and both mutual paths unchanged. Expectations are
// the generated neutral values themselves, never printer output.

use lilypond::{
    Attachment, ChordNote, Direction, Duration, Event, GraceKind, Mode, Music, Pitch, RepeatKind,
    Step, parse_abc, parse_music, parse_musicxml, print_abc, print_music, print_musicxml,
};

// Xorshift64 generator, fixed seed per case.
struct Rng(u64);

impl Rng {
    // Next pseudo-random value.
    fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }

    // Value in 0..bound.
    fn below(&mut self, bound: u64) -> u64 {
        self.next() % bound
    }

    // Pick one element.
    fn pick<'a, T>(&mut self, items: &'a [T]) -> &'a T {
        &items[self.below(items.len() as u64) as usize]
    }

    // True with probability num/den.
    fn chance(&mut self, num: u64, den: u64) -> bool {
        self.below(den) < num
    }
}

const STEPS: [Step; 7] = [
    Step::C,
    Step::D,
    Step::E,
    Step::F,
    Step::G,
    Step::A,
    Step::B,
];

// Random pitch, mostly natural or single accidental.
fn pitch(rng: &mut Rng) -> Pitch {
    let alter = match rng.below(10) {
        0 => -2,
        1 => 2,
        2 | 3 => -1,
        4 | 5 => 1,
        _ => 0,
    };
    Pitch {
        step: *rng.pick(&STEPS),
        alter,
        octave: 3 + rng.below(3) as i32,
    }
}

// Random plain duration from dotted and undotted values.
fn duration(rng: &mut Rng) -> Duration {
    *rng.pick(&[
        Duration::new(1, 1),
        Duration::new(3, 4),
        Duration::new(1, 2),
        Duration::new(3, 8),
        Duration::new(1, 4),
        Duration::new(3, 16),
        Duration::new(1, 8),
        Duration::new(1, 16),
    ])
}

// At most one attachment, so attachment order is unambiguous in
// every format.
fn attachments(rng: &mut Rng) -> Vec<Attachment> {
    if !rng.chance(1, 3) {
        return Vec::new();
    }
    let articulation = |name: &str| Attachment::Articulation {
        name: name.to_string(),
        direction: Direction::Neutral,
    };
    vec![match rng.below(14) {
        0 => articulation("staccato"),
        1 => articulation("fermata"),
        2 => articulation("accent"),
        3 => articulation("tenuto"),
        4 => articulation("trill"),
        5 => articulation("mordent"),
        6 => articulation("prall"),
        7 => articulation("turn"),
        8 => articulation("upbow"),
        9 => articulation("downbow"),
        10 => articulation("segno"),
        11 => articulation("coda"),
        12 => Attachment::Dynamic(
            rng.pick(&["pp", "p", "mp", "mf", "f", "ff", "sfz"])
                .to_string(),
        ),
        _ => Attachment::Fingering(rng.below(6) as u8),
    }]
}

// Plain note event.
fn note(rng: &mut Rng) -> Event {
    Event::Note {
        pitch: pitch(rng),
        duration: duration(rng),
        tie: false,
        attachments: attachments(rng),
    }
}

// Chord of two or three distinct pitches.
fn chord(rng: &mut Rng) -> Event {
    let mut notes: Vec<ChordNote> = Vec::new();
    while notes.len() < 2 + rng.below(2) as usize {
        let candidate = pitch(rng);
        if notes.iter().all(|note| note.pitch != candidate) {
            notes.push(ChordNote {
                pitch: candidate,
                tie: false,
            });
        }
    }
    Event::Chord {
        notes,
        duration: duration(rng),
        tie: false,
        attachments: attachments(rng),
    }
}

// Tuplet group, sometimes nested one level.
fn tuplet(rng: &mut Rng, depth: u32) -> Event {
    let (num, den) = *rng.pick(&[(3, 2), (5, 4), (2, 3), (6, 4), (7, 4)]);
    let count = if depth == 0 && rng.chance(1, 4) {
        // Nested tuplet occupies one slot of the outer group.
        let mut events: Vec<Event> = (0..num - 1).map(|_| note(rng)).collect();
        events.insert(rng.below(num as u64) as usize, tuplet(rng, depth + 1));
        return Event::Tuplet { num, den, events };
    } else {
        num
    };
    Event::Tuplet {
        num,
        den,
        events: (0..count)
            .map(|_| Event::Note {
                pitch: pitch(rng),
                duration: *rng.pick(&[Duration::new(1, 8), Duration::new(1, 4)]),
                tie: false,
                attachments: Vec::new(),
            })
            .collect(),
    }
}

// One bar of slots.
fn bar(rng: &mut Rng) -> Vec<Event> {
    let mut events = Vec::new();
    for _ in 0..2 + rng.below(5) {
        match rng.below(12) {
            0 => events.push(chord(rng)),
            1 => events.push(Event::Rest {
                duration: duration(rng),
                attachments: Vec::new(),
            }),
            2 => events.push(Event::Spacer {
                duration: duration(rng),
                attachments: Vec::new(),
            }),
            3 => events.push(tuplet(rng, 0)),
            4 => {
                // Grace note before a plain note.
                events.push(Event::Grace {
                    kind: *rng.pick(&[GraceKind::Grace, GraceKind::Acciaccatura]),
                    events: vec![Event::Note {
                        pitch: pitch(rng),
                        duration: *rng.pick(&[Duration::new(1, 16), Duration::new(1, 8)]),
                        tie: false,
                        attachments: Vec::new(),
                    }],
                });
                events.push(note(rng));
            }
            5 => {
                // Tied pair of equal pitches.
                let tied = pitch(rng);
                let tied_duration = duration(rng);
                events.push(Event::Note {
                    pitch: tied,
                    duration: tied_duration,
                    tie: true,
                    attachments: Vec::new(),
                });
                events.push(Event::Note {
                    pitch: tied,
                    duration: tied_duration,
                    tie: false,
                    attachments: Vec::new(),
                });
            }
            6 => {
                // Slurred pair.
                let mut first = note(rng);
                let mut second = note(rng);
                if let Event::Note { attachments, .. } = &mut first {
                    *attachments = vec![Attachment::SlurStart];
                }
                if let Event::Note { attachments, .. } = &mut second {
                    *attachments = vec![Attachment::SlurEnd];
                }
                events.push(first);
                events.push(second);
            }
            7 => events.push(Event::MultiMeasureRest {
                duration: Duration::new(1 + rng.below(3) as u32, 1),
                attachments: Vec::new(),
            }),
            8 => {
                // Hairpin pair around a note.
                let mut first = note(rng);
                let mut second = note(rng);
                if let Event::Note { attachments, .. } = &mut first {
                    *attachments = vec![
                        rng.pick(&[Attachment::CrescendoStart, Attachment::DecrescendoStart])
                            .clone(),
                    ];
                }
                if let Event::Note { attachments, .. } = &mut second {
                    *attachments = vec![Attachment::HairpinEnd];
                }
                events.push(first);
                events.push(second);
            }
            9 => {
                // Directed text on a note.
                let mut texted = note(rng);
                if let Event::Note { attachments, .. } = &mut texted {
                    *attachments = vec![Attachment::Text {
                        direction: *rng.pick(&[Direction::Up, Direction::Down]),
                        text: rng.pick(&["dolce", "espr", "a2", "simile"]).to_string(),
                    }];
                }
                events.push(texted);
            }
            _ => events.push(note(rng)),
        }
    }
    events
}

// Whole generated case: optional context, bars, optional repeat.
fn generate(seed: u64) -> Music {
    let mut rng = Rng(seed | 1);
    let mut events = Vec::new();
    if rng.chance(1, 2) {
        events.push(Event::Clef(
            rng.pick(&["treble", "bass", "alto", "tenor"]).to_string(),
        ));
    }
    if rng.chance(2, 3) {
        let (step, alter, mode) = *rng.pick(&[
            (Step::C, 0, Mode::Major),
            (Step::G, 0, Mode::Major),
            (Step::D, 0, Mode::Major),
            (Step::F, 0, Mode::Major),
            (Step::B, -1, Mode::Major),
            (Step::A, 0, Mode::Minor),
            (Step::E, 0, Mode::Minor),
            (Step::D, 0, Mode::Dorian),
            (Step::G, 0, Mode::Mixolydian),
        ]);
        events.push(Event::Key {
            pitch: Pitch {
                step,
                alter,
                octave: 3,
            },
            mode,
        });
    }
    if rng.chance(2, 3) {
        let (num, den) = *rng.pick(&[(3, 4), (4, 4), (6, 8), (2, 4), (3, 8)]);
        events.push(Event::Time { num, den });
    }
    if rng.chance(1, 3) {
        events.push(Event::Tempo {
            text: Some(rng.pick(&["Allegro", "Andante", "Moderato"]).to_string()),
            duration: Some(*rng.pick(&[Duration::new(1, 4), Duration::new(1, 2)])),
            bpm: Some(60 + rng.below(90) as u32),
        });
    }
    if rng.chance(1, 5) {
        // Volta repeat with two equal-length endings, then a bar.
        let ending = |rng: &mut Rng| {
            vec![Event::Note {
                pitch: pitch(rng),
                duration: Duration::new(1, 4),
                tie: false,
                attachments: Vec::new(),
            }]
        };
        events.push(Event::Repeat {
            kind: RepeatKind::Volta,
            count: 2,
            events: bar(&mut rng),
            alternatives: vec![ending(&mut rng), ending(&mut rng)],
        });
        events.push(Event::BarCheck);
        events.extend(bar(&mut rng));
    } else {
        let bars = 1 + rng.below(4);
        for index in 0..bars {
            if index > 0 {
                events.push(Event::BarCheck);
            }
            events.extend(bar(&mut rng));
        }
        if rng.chance(1, 3) {
            events.push(Event::BarCheck);
        }
    }
    Music { events }
}

#[test]
// Every generated case round-trips through LilyPond, ABC, and
// MusicXML, and through both mutual conversion paths.
fn generated_round_trips() {
    for seed in 1..=240u64 {
        let music = generate(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15));
        let lily = print_music(&music);
        assert_eq!(
            parse_music(&lily).unwrap(),
            music,
            "seed {seed}, lilypond: {lily}"
        );
        let abc = print_abc(&music).unwrap();
        let via_abc = parse_abc(&abc).unwrap();
        assert_eq!(via_abc, music, "seed {seed}, abc: {abc}");
        let xml = print_musicxml(&music).unwrap();
        let via_xml = parse_musicxml(&xml).unwrap();
        assert_eq!(via_xml, music, "seed {seed}, musicxml: {xml}");
        assert_eq!(
            parse_musicxml(&print_musicxml(&via_abc).unwrap()).unwrap(),
            music,
            "seed {seed}, abc then musicxml"
        );
        assert_eq!(
            parse_abc(&print_abc(&via_xml).unwrap()).unwrap(),
            music,
            "seed {seed}, musicxml then abc"
        );
    }
}

// Plain note with given attachments, for extended features.
fn featured_note(rng: &mut Rng, attachments: Vec<Attachment>) -> Event {
    Event::Note {
        pitch: pitch(rng),
        duration: Duration::new(1, 4),
        tie: false,
        attachments,
    }
}

// One extended feature per case, rotating by seed: simultaneous
// branches, beams, phrasing slurs, directed articulations, bar
// line kinds, partial, extended trill, breaks, sustain pedal,
// octave shift, dashes/bracket spans. Some features are exact
// in only two formats;
// the known losses are pinned below.
fn generate_extended(seed: u64) -> Music {
    let mut rng = Rng(seed | 1);
    let plain = |rng: &mut Rng| featured_note(rng, Vec::new());
    let events = match seed % 11 {
        0 => vec![
            Event::Simultaneous(vec![
                vec![plain(&mut rng), plain(&mut rng)],
                vec![plain(&mut rng), plain(&mut rng)],
            ]),
            Event::BarCheck,
            plain(&mut rng),
        ],
        1 => vec![
            featured_note(&mut rng, vec![Attachment::BeamStart]),
            featured_note(&mut rng, vec![Attachment::BeamEnd]),
            Event::BarCheck,
            plain(&mut rng),
        ],
        2 => vec![
            featured_note(&mut rng, vec![Attachment::PhrasingSlurStart]),
            featured_note(&mut rng, vec![Attachment::PhrasingSlurEnd]),
            Event::BarCheck,
            plain(&mut rng),
        ],
        3 => vec![
            featured_note(
                &mut rng,
                vec![Attachment::Articulation {
                    name: "staccato".to_string(),
                    direction: Direction::Up,
                }],
            ),
            featured_note(
                &mut rng,
                vec![Attachment::Articulation {
                    name: "fermata".to_string(),
                    direction: Direction::Down,
                }],
            ),
            Event::BarCheck,
            plain(&mut rng),
        ],
        4 => vec![
            plain(&mut rng),
            Event::BarLine(["||", "|.", ".|", "|"][(seed / 11 % 4) as usize].to_string()),
            plain(&mut rng),
        ],
        5 => vec![
            Event::Time { num: 4, den: 4 },
            Event::Partial(Duration::new(1, 4)),
            plain(&mut rng),
            Event::BarCheck,
            plain(&mut rng),
            plain(&mut rng),
        ],
        6 => vec![
            featured_note(&mut rng, vec![Attachment::TrillStart]),
            plain(&mut rng),
            featured_note(&mut rng, vec![Attachment::TrillEnd]),
            Event::BarCheck,
            plain(&mut rng),
        ],
        7 => vec![
            plain(&mut rng),
            if seed % 22 < 11 {
                Event::LineBreak
            } else {
                Event::PageBreak
            },
            plain(&mut rng),
        ],
        8 => vec![
            featured_note(&mut rng, vec![Attachment::PedalStart]),
            plain(&mut rng),
            featured_note(&mut rng, vec![Attachment::PedalEnd]),
            Event::BarCheck,
            plain(&mut rng),
        ],
        9 => vec![
            Event::Ottava(*rng.pick(&[1, -1, 2, -2])),
            plain(&mut rng),
            plain(&mut rng),
            Event::Ottava(0),
            Event::BarCheck,
            plain(&mut rng),
        ],
        _ => vec![
            featured_note(
                &mut rng,
                vec![
                    Attachment::DashesStart {
                        number: Some(1 + (seed % 3) as u32),
                    },
                    Attachment::BracketStart {
                        number: None,
                        line_end: Some(
                            ["up", "down", "both", "arrow"][(seed % 4) as usize].to_string(),
                        ),
                    },
                ],
            ),
            plain(&mut rng),
            featured_note(
                &mut rng,
                vec![
                    Attachment::DashesEnd {
                        number: Some(1 + (seed % 3) as u32),
                    },
                    Attachment::BracketEnd {
                        number: None,
                        line_end: None,
                    },
                ],
            ),
            Event::BarCheck,
            plain(&mut rng),
        ],
    };
    Music { events }
}

// Expected form after a format with known losses. ABC has no
// beams, phrasing slurs (plain slurs), articulation direction,
// partial, or breaks; MusicXML has no phrasing-slur distinction
// and writes both `||` and `|.` as light-heavy, read back `|.`.
fn expected_after(music: &Music, abc: bool) -> Music {
    fn map_attachments(attachments: &[Attachment], abc: bool) -> Vec<Attachment> {
        attachments
            .iter()
            .filter_map(|attachment| match attachment {
                Attachment::BeamStart | Attachment::BeamEnd if abc => None,
                Attachment::PhrasingSlurStart => Some(Attachment::SlurStart),
                Attachment::PhrasingSlurEnd => Some(Attachment::SlurEnd),
                Attachment::Articulation { name, .. } if abc => Some(Attachment::Articulation {
                    name: name.clone(),
                    direction: Direction::Neutral,
                }),
                other => Some(other.clone()),
            })
            .collect()
    }
    fn map_events(events: &[Event], abc: bool) -> Vec<Event> {
        events
            .iter()
            .filter_map(|event| match event {
                Event::Partial(_) | Event::LineBreak | Event::PageBreak if abc => None,
                Event::BarLine(kind) if abc && kind == "|" => Some(Event::BarCheck),
                Event::BarLine(kind) if !abc && kind == "||" => {
                    Some(Event::BarLine("|.".to_string()))
                }
                Event::Note {
                    pitch,
                    duration,
                    tie,
                    attachments,
                } => Some(Event::Note {
                    pitch: *pitch,
                    duration: *duration,
                    tie: *tie,
                    attachments: map_attachments(attachments, abc),
                }),
                Event::Simultaneous(branches) => Some(Event::Simultaneous(
                    branches
                        .iter()
                        .map(|branch| map_events(branch, abc))
                        .collect(),
                )),
                other => Some(other.clone()),
            })
            .collect()
    }
    Music {
        events: map_events(&music.events, abc),
    }
}

#[test]
// Extended features round-trip exactly in LilyPond, and in ABC
// and MusicXML up to the documented known losses. Simultaneous
// branches, pedal, ottava, and dashes/bracket spans are ABC
// conversion errors, not silent drops.
fn extended_round_trips() {
    for seed in 1..=220u64 {
        let music = generate_extended(seed.wrapping_mul(0x2545_F491_4F6C_DD1D));
        let lily = print_music(&music);
        assert_eq!(
            parse_music(&lily).unwrap(),
            music,
            "seed {seed}, lilypond: {lily}"
        );
        let xml = print_musicxml(&music).unwrap();
        assert_eq!(
            parse_musicxml(&xml).unwrap(),
            expected_after(&music, false),
            "seed {seed}, musicxml: {xml}"
        );
        // Feature rotation uses the hashed seed given to the
        // generator, not the loop seed.
        let feature = seed.wrapping_mul(0x2545_F491_4F6C_DD1D) % 11;
        if matches!(feature, 0 | 8 | 9 | 10) {
            assert!(
                print_abc(&music).is_err(),
                "seed {seed}, abc unrepresentable"
            );
        } else {
            let abc = print_abc(&music).unwrap();
            assert_eq!(
                parse_abc(&abc).unwrap(),
                expected_after(&music, true),
                "seed {seed}, abc: {abc}"
            );
        }
    }
}

#[test]
// ABC symbol lines generated against independently built
// neutral music: decorations and annotations in an s: line
// align on the preceding notes in order, * skips a note, and
// a second adjacent s: line stacks on the same notes.
fn symbol_line_alignment() {
    const LETTERS: [(char, Step); 7] = [
        ('C', Step::C),
        ('D', Step::D),
        ('E', Step::E),
        ('F', Step::F),
        ('G', Step::G),
        ('A', Step::A),
        ('B', Step::B),
    ];
    // Decoration name to neutral attachment, per the ABC
    // standard's decoration list.
    let decoration = |name: &str| match name {
        "pp" | "f" => Attachment::Dynamic(name.to_string()),
        "accent" | "trill" | "fermata" => Attachment::Articulation {
            name: name.to_string(),
            direction: Direction::Neutral,
        },
        _ => unreachable!(),
    };
    for seed in 1..=120u64 {
        let mut rng = Rng(seed.wrapping_mul(0xA24B_AED4_963E_E407) | 1);
        let count = 3 + rng.below(4) as usize;
        let mut body = String::new();
        let mut first_line = String::new();
        let mut second_line = String::new();
        let mut expected: Vec<Event> = vec![Event::Key {
            pitch: Pitch {
                step: Step::C,
                alter: 0,
                octave: 3,
            },
            mode: Mode::Major,
        }];
        for _ in 0..count {
            let (letter, step) = *rng.pick(&LETTERS);
            body.push(letter);
            body.push(' ');
            let mut attachments = Vec::new();
            // First s: line: decoration, annotation, or skip.
            match rng.below(3) {
                0 => {
                    let name = *rng.pick(&["pp", "f", "accent", "trill", "fermata"]);
                    first_line.push_str(&format!("!{name}! "));
                    attachments.push(decoration(name));
                }
                1 => {
                    let text = *rng.pick(&["C", "Am", "G7", "dolce"]);
                    first_line.push_str(&format!("\"{text}\" "));
                    attachments.push(Attachment::Text {
                        direction: Direction::Neutral,
                        text: text.to_string(),
                    });
                }
                _ => first_line.push_str("* "),
            }
            // Second s: line stacks on the same notes.
            if rng.chance(1, 2) {
                let name = *rng.pick(&["accent", "fermata"]);
                second_line.push_str(&format!("!{name}! "));
                attachments.push(decoration(name));
            } else {
                second_line.push_str("* ");
            }
            expected.push(Event::Note {
                pitch: Pitch {
                    step,
                    alter: 0,
                    octave: 4,
                },
                duration: Duration::new(1, 4),
                tie: false,
                attachments,
            });
        }
        expected.push(Event::BarCheck);
        let source = format!("X:1\nL:1/4\nK:C\n{body}|\ns: {first_line}\ns: {second_line}\n");
        assert_eq!(
            parse_abc(&source).unwrap(),
            Music { events: expected },
            "seed {seed}, abc: {source}"
        );
    }
}
