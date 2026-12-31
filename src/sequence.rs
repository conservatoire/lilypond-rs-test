// Repeat and ending assembly shared by the ABC and MusicXML parsers.
//
// Both formats mark repeat starts, repeat ends, and volta endings
// inline in a flat event stream; the neutral representation nests
// them as Event::Repeat. Assembly turns the flat marked stream into
// nested events, including implicit repeat starts (a repeat end or
// first ending with no explicit start repeats from the beginning of
// the current sequence, after any leading context events).

use crate::types::{Duration, Event, RepeatKind};

/// One item of a flat marked event stream.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Mark {
    Event(Event),
    RepeatStart { count: u32 },
    RepeatEnd { count: Option<u32> },
    EndingStart(u32),
    EndingEnd { repeat: bool, count: Option<u32> },
}

// Why a sequence parse stopped.
#[derive(Debug, Clone, PartialEq)]
enum Terminator {
    End,
    RepeatEnd { count: Option<u32> },
    EndingStart(u32),
    EndingEnd { repeat: bool, count: Option<u32> },
    // Alternative reached the first ending's duration (ABC only,
    // where the last ending has no explicit end marker).
    DurationLimit,
}

/// Sounding duration of an event as a fraction of a whole note.
pub(crate) fn sounding_duration(event: &Event) -> Duration {
    match event {
        Event::Note { duration, .. }
        | Event::Chord { duration, .. }
        | Event::Rest { duration, .. }
        | Event::Spacer { duration, .. }
        | Event::MultiMeasureRest { duration, .. } => *duration,
        Event::Tuplet { num, den, events } => {
            let total = sum_durations(events);
            Duration::new(total.num * den, total.den * num)
        }
        Event::Repeat {
            count,
            events,
            alternatives,
            ..
        } => {
            let body = sum_durations(events);
            let mut total = Duration::new(body.num * count, body.den);
            for alternative in alternatives {
                total = add_durations(total, sum_durations(alternative));
            }
            total
        }
        Event::Simultaneous(branches) => branches
            .iter()
            .map(|branch| sum_durations(branch))
            .max_by(|a, b| {
                (u64::from(a.num) * u64::from(b.den)).cmp(&(u64::from(b.num) * u64::from(a.den)))
            })
            .unwrap_or(Duration::new(0, 1)),
        _ => Duration::new(0, 1),
    }
}

// Sum of sounding durations.
fn sum_durations(events: &[Event]) -> Duration {
    events.iter().fold(Duration::new(0, 1), |total, event| {
        add_durations(total, sounding_duration(event))
    })
}

// Add two durations.
fn add_durations(a: Duration, b: Duration) -> Duration {
    Duration::new(a.num * b.den + b.num * a.den, a.den * b.den)
}

// Whether a duration has reached a limit.
fn reached(duration: Duration, limit: Duration) -> bool {
    u64::from(duration.num) * u64::from(limit.den) >= u64::from(limit.num) * u64::from(duration.den)
}

// Leading context events stay outside an implicit repeat.
fn split_context(events: Vec<Event>) -> (Vec<Event>, Vec<Event>) {
    let split = events
        .iter()
        .position(|event| {
            !matches!(
                event,
                Event::Clef(_)
                    | Event::Key { .. }
                    | Event::Time { .. }
                    | Event::Tempo { .. }
                    | Event::Partial(_)
            )
        })
        .unwrap_or(events.len());
    let mut events = events;
    let body = events.split_off(split);
    (events, body)
}

// Marked-stream assembler.
struct Assembler {
    marks: Vec<Mark>,
    pos: usize,
    // Whether endings carry explicit end markers (MusicXML). In ABC
    // the last ending is bounded by the first ending's duration.
    explicit_endings: bool,
}

impl Assembler {
    // Parse events until a repeat/ending terminator or the end.
    // `limit` bounds an ABC alternative by duration.
    fn sequence(&mut self, limit: Option<Duration>) -> Result<(Vec<Event>, Terminator), String> {
        let mut events = Vec::new();
        let mut total = Duration::new(0, 1);
        loop {
            match self.marks.get(self.pos) {
                None => return Ok((events, Terminator::End)),
                Some(Mark::Event(event)) => {
                    if let Some(limit) = limit
                        && limit.num > 0
                        && reached(total, limit)
                    {
                        return Ok((events, Terminator::DurationLimit));
                    }
                    total = add_durations(total, sounding_duration(event));
                    events.push(event.clone());
                    self.pos += 1;
                }
                Some(Mark::RepeatStart { count }) => {
                    let count = *count;
                    self.pos += 1;
                    let repeat = self.repeat(count)?;
                    total = add_durations(total, sounding_duration(&repeat));
                    events.push(repeat);
                }
                Some(Mark::RepeatEnd { count }) => {
                    let count = *count;
                    self.pos += 1;
                    return Ok((events, Terminator::RepeatEnd { count }));
                }
                Some(Mark::EndingStart(number)) => {
                    let number = *number;
                    self.pos += 1;
                    return Ok((events, Terminator::EndingStart(number)));
                }
                Some(Mark::EndingEnd { repeat, count }) => {
                    let (repeat, count) = (*repeat, *count);
                    self.pos += 1;
                    return Ok((events, Terminator::EndingEnd { repeat, count }));
                }
            }
        }
    }

    // Parse alternatives after a first ending start. `first` is the
    // first ending number; endings follow in order.
    fn alternatives(
        &mut self,
        body: Vec<Event>,
        mut count: u32,
        first: u32,
    ) -> Result<Event, String> {
        let mut alternatives = Vec::new();
        let mut number = first;
        let mut first_duration = None;
        loop {
            // ABC alternatives after the first are duration-bounded;
            // explicit endings (MusicXML) are not.
            let limit = if self.explicit_endings {
                None
            } else {
                first_duration
            };
            let (alternative, terminator) = self.sequence(limit)?;
            if first_duration.is_none() {
                first_duration = Some(sum_durations(&alternative));
            }
            alternatives.push(alternative);
            match terminator {
                Terminator::EndingEnd {
                    repeat: true,
                    count: end_count,
                } => {
                    if let Some(end_count) = end_count {
                        count = end_count;
                    }
                    // Next ending must follow.
                    let (between, next) = self.sequence(None)?;
                    if !between.is_empty() {
                        return Err("music between repeat end and next ending".to_string());
                    }
                    match next {
                        Terminator::EndingStart(next_number) => {
                            if next_number <= number {
                                return Err("ending numbers out of order".to_string());
                            }
                            number = next_number;
                        }
                        _ => break,
                    }
                }
                Terminator::EndingEnd { repeat: false, .. } => break,
                Terminator::RepeatEnd { .. } => {
                    // ABC `|1 ... :| |2 ...`: the repeat end closes
                    // this ending and the next ending follows.
                    let (between, next) = self.sequence(None)?;
                    if !between.is_empty() {
                        return Err("music between repeat end and next ending".to_string());
                    }
                    match next {
                        Terminator::EndingStart(next_number) => {
                            if next_number <= number {
                                return Err("ending numbers out of order".to_string());
                            }
                            number = next_number;
                        }
                        Terminator::End => break,
                        _ => return Err("expected ending after repeat end".to_string()),
                    }
                }
                Terminator::EndingStart(next_number) => {
                    if next_number <= number {
                        return Err("ending numbers out of order".to_string());
                    }
                    number = next_number;
                }
                Terminator::End | Terminator::DurationLimit => break,
            }
        }
        Ok(Event::Repeat {
            kind: RepeatKind::Volta,
            count,
            events: body,
            alternatives,
        })
    }

    // Parse a repeat body after an explicit repeat start.
    fn repeat(&mut self, count: u32) -> Result<Event, String> {
        let (body, terminator) = self.sequence(None)?;
        match terminator {
            Terminator::RepeatEnd { count: end_count } => Ok(Event::Repeat {
                kind: RepeatKind::Volta,
                count: end_count.unwrap_or(count),
                events: body,
                alternatives: Vec::new(),
            }),
            Terminator::End => Ok(Event::Repeat {
                kind: RepeatKind::Volta,
                count,
                events: body,
                alternatives: Vec::new(),
            }),
            Terminator::EndingStart(first) => self.alternatives(body, count, first),
            Terminator::EndingEnd { .. } => Err("ending end without ending start".to_string()),
            Terminator::DurationLimit => Err("unexpected duration limit".to_string()),
        }
    }
}

/// Assemble a flat marked stream into nested events.
pub(crate) fn assemble(marks: Vec<Mark>, explicit_endings: bool) -> Result<Vec<Event>, String> {
    let mut assembler = Assembler {
        marks,
        pos: 0,
        explicit_endings,
    };
    let mut events = Vec::new();
    loop {
        let (mut chunk, terminator) = assembler.sequence(None)?;
        match terminator {
            Terminator::End => {
                events.append(&mut chunk);
                return Ok(events);
            }
            Terminator::RepeatEnd { count } => {
                // Implicit repeat start at the sequence beginning.
                let (context, body) = split_context(chunk);
                if body.is_empty() {
                    return Err("repeat end with no repeated music".to_string());
                }
                events.extend(context);
                events.push(Event::Repeat {
                    kind: RepeatKind::Volta,
                    count: count.unwrap_or(2),
                    events: body,
                    alternatives: Vec::new(),
                });
            }
            Terminator::EndingStart(first) => {
                let (context, body) = split_context(chunk);
                if body.is_empty() {
                    return Err("ending with no repeated music".to_string());
                }
                events.extend(context);
                events.push(assembler.alternatives(body, 2, first)?);
            }
            Terminator::EndingEnd { .. } => {
                return Err("ending end without ending start".to_string());
            }
            Terminator::DurationLimit => return Err("unexpected duration limit".to_string()),
        }
    }
}
