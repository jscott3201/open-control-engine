//! The truth: what really happened, judged from the whole history.
//!
//! The oracle knows nothing of the rules. It reads a log of physical facts in the order they
//! happened, with true times in whole ticks, and answers from what the words mean:
//!
//! - an observation was **missed** when the host meant to make it after the frame the engine's
//!   state last holds, and the engine's state holds neither it nor an extra frame that polled the
//!   inputs in its place. One extra frame stands in for one observation;
//! - a **silence** is the time between two moments at which the host's copy of an input was
//!   really current.
//!
//! The engine's state is whatever a restore made it, so a frame that a restore rolled back is an
//! observation the engine does not hold. An engine that holds no frame has lost nothing.
//!
//! A silence that still lasts at a frame is the age of the host's copy: it began when the copy was
//! last really current, also when that was before the engine's state began. A silence that ended
//! inside the state counts from the state's beginning at the earliest.

/// True time, in whole ticks.
pub type Ticks = i64;

/// Something that really happened. The position in the log is the order of events.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Fact {
    /// The host took up its engine, for a schedule that begins then, or now when that is past. An
    /// engine that holds no frame begins here.
    TakenUp { at: Ticks },
    /// The host meant to observe now. `scheduled` is false before the schedule's first instant.
    Due { at: Ticks, scheduled: bool },
    /// The engine accepted a frame. `serves` is the log position of the observation it makes, if
    /// any; `fresh` says that every input was really read for it; `flag` is what the rule was told.
    Frame {
        at: Ticks,
        serves: Option<usize>,
        fresh: bool,
        flag: bool,
    },
    /// The engine's state was saved, under the next number.
    Saved,
    /// The engine's state became the one saved under this number.
    Restored(usize),
    /// The engine's state was reset to its start values.
    Reseeded,
    /// The engine moved its clock without evaluating the interval.
    Reanchored,
    /// The host process died, and with it its copy of every input.
    ProcessDied,
    /// The input's value changed at its source.
    Changed,
    /// The host received the input's value.
    ValueReceived { at: Ticks },
    /// The host heard from the source without a value.
    Heard { at: Ticks },
    /// The host learned that its copy may be out of date.
    KnownStale,
}

/// What the engine's state holds.
#[derive(Clone, Debug)]
struct Held {
    /// The log position of the last frame in this state, or of its beginning.
    since: usize,
    /// When that was.
    at: Ticks,
    /// When the state began.
    born: Ticks,
    /// When the extra frames ran that no missed observation has used up.
    extra: Vec<Ticks>,
    /// Whether the state holds any frame.
    ran: bool,
    /// Whether its clock was re-anchored since.
    reanchored: bool,
}

/// What was lost since the previous frame in the engine's state.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Loss {
    /// A scheduled observation is missing.
    pub observation: bool,
    /// How many scheduled observations are missing.
    pub missing: u64,
    /// The longest time with no frame.
    pub frame_silence: Ticks,
    /// The longest time with no moment at which the host's copy was really current, or nothing
    /// when the host holds no current value at all.
    pub input_silence: Option<Ticks>,
}

/// Judges every accepted frame of a log: its position, its flag and what was lost before it.
/// `period` is the time between two observations the host means to make.
pub fn judge(log: &[Fact], period: Ticks) -> Vec<(usize, bool, Loss)> {
    let begun = |since, at| Held {
        since,
        at,
        born: at,
        extra: Vec::new(),
        ran: false,
        reanchored: false,
    };
    let mut start = begun(0, 0);
    let mut held = start.clone();
    let mut saved: Vec<Held> = Vec::new();
    let mut judged = Vec::new();
    for (position, fact) in log.iter().enumerate() {
        match *fact {
            Fact::TakenUp { at } => {
                start = begun(position, at);
                if !held.ran {
                    held = start.clone();
                }
            }
            Fact::Saved => saved.push(held.clone()),
            Fact::Restored(number) => {
                let state = if saved[number].ran {
                    &saved[number]
                } else {
                    &start
                };
                held = state.clone();
            }
            Fact::Reseeded => held = start.clone(),
            Fact::Reanchored => held.reanchored = true,
            Fact::Frame {
                at,
                serves,
                fresh,
                flag,
            } => {
                if serves.is_none() && fresh {
                    held.extra.push(at);
                }
                let (missing, unused) = missing_observations(log, &held, position, serves, period);
                let loss = Loss {
                    observation: missing > 0 || held.reanchored || (serves.is_some() && !fresh),
                    missing,
                    frame_silence: at - held.at,
                    input_silence: input_silence(log, &held, position, at),
                };
                judged.push((position, flag, loss));
                // A frame that read false has told of its loss, so nothing is used up for it.
                if flag {
                    held.extra = unused;
                }
                held.since = position;
                held.at = at;
                held.ran = true;
                held.reanchored = false;
            }
            _ => {}
        }
    }
    judged
}

/// How many observations the host meant to make since the last frame in this state, apart from the
/// one this frame makes, and which extra frames are left. Had one been made in this state, its
/// frame would be the last.
///
/// An extra frame polls the same inputs, so it stands in for one observation less than a period
/// away.
fn missing_observations(
    log: &[Fact],
    held: &Held,
    now: usize,
    serves: Option<usize>,
    period: Ticks,
) -> (u64, Vec<Ticks>) {
    let mut unused = held.extra.clone();
    let mut missing = 0;
    for (position, fact) in log.iter().enumerate().take(now).skip(held.since + 1) {
        let Fact::Due {
            at,
            scheduled: true,
        } = *fact
        else {
            continue;
        };
        if serves == Some(position) {
            continue;
        }
        match unused.iter().position(|extra| (extra - at).abs() < period) {
            Some(replacement) => drop(unused.remove(replacement)),
            None => missing += 1,
        }
    }
    (missing, unused)
}

/// The longest silence that ends after the last frame in this state, over the moments at which the
/// host's copy equalled the source's value and the host had proof of it. A silence that has ended
/// does not reach back to before the state began. The one that still lasts at the frame does: it
/// began at the last such moment, wherever that lies.
fn input_silence(log: &[Fact], held: &Held, now: usize, at: Ticks) -> Option<Ticks> {
    let mut source = 0_u32;
    let mut copy = None;
    let mut known_stale = false;
    let mut last = held.born;
    let mut last_proof = None;
    let mut longest = 0;
    for (position, fact) in log.iter().enumerate().take(now) {
        let proof = match *fact {
            Fact::Changed => {
                source += 1;
                continue;
            }
            Fact::ProcessDied => {
                copy = None;
                continue;
            }
            Fact::KnownStale => {
                known_stale = true;
                continue;
            }
            Fact::ValueReceived { at } => {
                copy = Some(source);
                known_stale = false;
                at
            }
            Fact::Heard { at } if copy == Some(source) && !known_stale => at,
            _ => continue,
        };
        last_proof = Some(proof);
        let proof = proof.max(held.born);
        if position > held.since {
            longest = longest.max(proof - last);
        }
        last = proof;
    }
    if copy.is_none() || known_stale {
        return None;
    }
    Some(longest.max(at - last_proof.unwrap_or(last)))
}
