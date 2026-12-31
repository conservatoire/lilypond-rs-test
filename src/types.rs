// Core music types shared by parser and printer.

/// Diatonic step of a pitch.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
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
}

/// A pitch with absolute octave. Middle C is octave 4 (LilyPond `c'`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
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
}

/// Duration as a fraction of a whole note, kept reduced.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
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
}

// Greatest common divisor.
fn gcd(mut a: u32, mut b: u32) -> u32 {
    while b != 0 {
        let r = a % b;
        a = b;
        b = r;
    }
    if a == 0 { 1 } else { a }
}

/// One musical event.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    Note {
        pitch: Pitch,
        duration: Duration,
        tie: bool,
    },
    Chord {
        pitches: Vec<Pitch>,
        duration: Duration,
        tie: bool,
    },
    Rest {
        duration: Duration,
    },
    /// Bar check `|`.
    BarCheck,
}

/// A parsed music expression.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Music {
    pub events: Vec<Event>,
}
