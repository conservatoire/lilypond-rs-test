// Core music types shared by parser, printer, and converters.

/// Diatonic step of a pitch.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Step {
    C,
    D,
    E,
    F,
    G,
    A,
    B,
}

impl Step {
    // Diatonic index with C = 0.
    pub fn index(self) -> i32 {
        match self {
            Step::C => 0,
            Step::D => 1,
            Step::E => 2,
            Step::F => 3,
            Step::G => 4,
            Step::A => 5,
            Step::B => 6,
        }
    }

    // Step from diatonic index modulo 7.
    pub fn from_index(index: i32) -> Step {
        match index.rem_euclid(7) {
            0 => Step::C,
            1 => Step::D,
            2 => Step::E,
            3 => Step::F,
            4 => Step::G,
            5 => Step::A,
            _ => Step::B,
        }
    }

    // Lowercase LilyPond note name.
    pub fn name(self) -> char {
        match self {
            Step::C => 'c',
            Step::D => 'd',
            Step::E => 'e',
            Step::F => 'f',
            Step::G => 'g',
            Step::A => 'a',
            Step::B => 'b',
        }
    }

    // Uppercase step name for ABC and MusicXML.
    pub fn upper_name(self) -> char {
        self.name().to_ascii_uppercase()
    }
}

/// A pitch with absolute octave. Middle C is octave 4 (LilyPond `c'`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Pitch {
    pub step: Step,
    /// Chromatic alteration in semitones: -2 double flat .. 2 double sharp.
    pub alter: i32,
    pub octave: i32,
}

impl Pitch {
    // Absolute diatonic position, C4 = 28.
    pub fn diatonic(self) -> i32 {
        self.octave * 7 + self.step.index()
    }

    // MIDI note number, middle C = 60.
    pub fn midi(self) -> i32 {
        let semitone = match self.step {
            Step::C => 0,
            Step::D => 2,
            Step::E => 4,
            Step::F => 5,
            Step::G => 7,
            Step::A => 9,
            Step::B => 11,
        };
        (self.octave + 1) * 12 + semitone + self.alter
    }
}

/// Duration as a fraction of a whole note, kept reduced.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Duration {
    pub num: u32,
    pub den: u32,
}

impl Duration {
    // Reduced duration from numerator and denominator.
    pub fn new(num: u32, den: u32) -> Duration {
        let g = gcd(num, den);
        Duration {
            num: num / g,
            den: den / g,
        }
    }

    // Scaled duration, checked against overflow.
    pub fn scaled(self, num: u32, den: u32) -> Option<Duration> {
        Some(Duration::new(
            self.num.checked_mul(num)?,
            self.den.checked_mul(den)?,
        ))
    }
}

// Greatest common divisor.
pub(crate) fn gcd(mut a: u32, mut b: u32) -> u32 {
    while b != 0 {
        let r = a % b;
        a = b;
        b = r;
    }
    if a == 0 { 1 } else { a }
}

/// Placement direction of a script or articulation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    Neutral,
    Up,
    Down,
}

/// Postfix attachment on a note, chord, or rest.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Attachment {
    SlurStart,
    SlurEnd,
    PhrasingSlurStart,
    PhrasingSlurEnd,
    BeamStart,
    BeamEnd,
    /// Extended trill span start: LilyPond `\startTrillSpan`,
    /// ABC `!trill(!`, MusicXML trill-mark with wavy-line start.
    TrillStart,
    /// Extended trill span end: LilyPond `\stopTrillSpan`,
    /// ABC `!trill)!`, MusicXML wavy-line stop.
    TrillEnd,
    /// Sustain pedal down: LilyPond `\sustainOn`, MusicXML
    /// pedal type=start. ABC has no pedal decoration.
    PedalStart,
    /// Sustain pedal up: LilyPond `\sustainOff`, MusicXML
    /// pedal type=stop.
    PedalEnd,
    /// Dashed line span start: MusicXML dashes type=start.
    /// LilyPond and ABC have no dashes notation; canonical
    /// printing writes it literally as `\dashesStart`.
    DashesStart {
        number: Option<u32>,
    },
    /// Dashed line span end: MusicXML dashes type=stop.
    DashesEnd {
        number: Option<u32>,
    },
    /// Bracket span start: MusicXML bracket type=start, with
    /// its line-end kind when given.
    BracketStart {
        number: Option<u32>,
        line_end: Option<String>,
    },
    /// Bracket span end: MusicXML bracket type=stop.
    BracketEnd {
        number: Option<u32>,
        line_end: Option<String>,
    },
    /// Named articulation or ornament, e.g. `staccato`, `fermata`.
    Articulation {
        name: String,
        direction: Direction,
    },
    /// Dynamic mark without backslash, e.g. `mf`, `sfz`.
    Dynamic(String),
    CrescendoStart,
    DecrescendoStart,
    HairpinEnd,
    Fingering(u8),
    Text {
        direction: Direction,
        text: String,
    },
}

/// One pitch inside a chord, with its own tie flag.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChordNote {
    pub pitch: Pitch,
    pub tie: bool,
}

/// Key signature mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Major,
    Minor,
    Ionian,
    Dorian,
    Phrygian,
    Lydian,
    Mixolydian,
    Aeolian,
    Locrian,
}

impl Mode {
    // LilyPond command name without backslash.
    pub fn name(self) -> &'static str {
        match self {
            Mode::Major => "major",
            Mode::Minor => "minor",
            Mode::Ionian => "ionian",
            Mode::Dorian => "dorian",
            Mode::Phrygian => "phrygian",
            Mode::Lydian => "lydian",
            Mode::Mixolydian => "mixolydian",
            Mode::Aeolian => "aeolian",
            Mode::Locrian => "locrian",
        }
    }
}

/// Repeat kind of `\repeat`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RepeatKind {
    Volta,
    Unfold,
    Percent,
    Tremolo,
}

impl RepeatKind {
    // LilyPond repeat kind name.
    pub fn name(self) -> &'static str {
        match self {
            RepeatKind::Volta => "volta",
            RepeatKind::Unfold => "unfold",
            RepeatKind::Percent => "percent",
            RepeatKind::Tremolo => "tremolo",
        }
    }
}

/// Grace note kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GraceKind {
    Grace,
    Acciaccatura,
    Appoggiatura,
    SlashedGrace,
}

impl GraceKind {
    // LilyPond grace command name without backslash.
    pub fn name(self) -> &'static str {
        match self {
            GraceKind::Grace => "grace",
            GraceKind::Acciaccatura => "acciaccatura",
            GraceKind::Appoggiatura => "appoggiatura",
            GraceKind::SlashedGrace => "slashedGrace",
        }
    }
}

/// One musical event.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    Note {
        pitch: Pitch,
        duration: Duration,
        tie: bool,
        attachments: Vec<Attachment>,
    },
    Chord {
        notes: Vec<ChordNote>,
        duration: Duration,
        /// Tie written after the whole chord.
        tie: bool,
        attachments: Vec<Attachment>,
    },
    Rest {
        duration: Duration,
        attachments: Vec<Attachment>,
    },
    /// Spacer rest `s`.
    Spacer {
        duration: Duration,
        attachments: Vec<Attachment>,
    },
    /// Multi-measure rest `R`.
    MultiMeasureRest {
        duration: Duration,
        attachments: Vec<Attachment>,
    },
    /// Bar check `|`.
    BarCheck,
    /// Explicit bar line `\bar "..."`.
    BarLine(String),
    Clef(String),
    Key {
        pitch: Pitch,
        mode: Mode,
    },
    Time {
        num: u32,
        den: u32,
    },
    /// Pickup measure length `\partial`.
    Partial(Duration),
    Tempo {
        text: Option<String>,
        duration: Option<Duration>,
        bpm: Option<u32>,
    },
    /// Tuplet group; inner durations are nominal, sounding durations
    /// are scaled by `den / num` (`\tuplet 3/2` sounds at 2/3).
    Tuplet {
        num: u32,
        den: u32,
        events: Vec<Event>,
    },
    Repeat {
        kind: RepeatKind,
        count: u32,
        events: Vec<Event>,
        alternatives: Vec<Vec<Event>>,
    },
    Grace {
        kind: GraceKind,
        events: Vec<Event>,
    },
    /// Simultaneous branches `<< { ... } \\ { ... } >>`.
    Simultaneous(Vec<Vec<Event>>),
    LineBreak,
    PageBreak,
    /// Octave shift in octaves: LilyPond `\ottava #n` (0 ends
    /// the shift), MusicXML octave-shift direction. ABC has no
    /// octave-shift notation.
    Ottava(i32),
}

/// A parsed music expression.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Music {
    pub events: Vec<Event>,
}

/// Conversion failure for ABC and MusicXML output.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConversionError {
    pub message: String,
}

impl std::fmt::Display for ConversionError {
    // Human-readable conversion error.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "conversion error: {}", self.message)
    }
}

impl std::error::Error for ConversionError {}
