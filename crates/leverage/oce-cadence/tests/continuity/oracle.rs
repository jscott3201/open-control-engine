//! The truth: what really happened, judged from the whole history.
//!
//! The oracle knows nothing of the rules. It reads a log of physical facts in the order they
//! happened, with true times in whole ticks, and answers from what the words mean:
//!
//! - an observation was **missed** when the host meant to make it after the frame the engine's
//!   state last holds, and the engine's state holds neither it nor an extra frame that polled the
//!   inputs in its place;
//! - a **silence** is the time between two moments at which the host's copy of an input was
//!   really current.
//!
//! The engine's state is whatever a restore made it, so a frame that a restore rolled back is an
//! observation the engine does not hold.

/// True time, in whole ticks.
pub type Ticks = i64;

/// Something that really happened. The position in the log is the order of events.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Fact {
    /// The host declared its schedule, which begins then. An engine that holds no frame stands at
    /// the start of the schedule as last declared.
    Declared { at: Ticks },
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
    /// The log position of the last frame in this state, or of the schedule's declaration.
    since: usize,
    /// When that was.
    at: Ticks,
    /// When the state's extra frames polled the inputs.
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
    let mut held = Held {
        since: 0,
        at: 0,
        extra: Vec::new(),
        ran: false,
        reanchored: false,
    };
    let mut start = held.clone();
    let mut saved: Vec<Held> = Vec::new();
    let mut judged = Vec::new();
    for (position, fact) in log.iter().enumerate() {
        match *fact {
            Fact::Declared { at } => {
                start = Held {
                    since: position,
                    at,
                    extra: Vec::new(),
                    ran: false,
                    reanchored: false,
                };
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
                let missing = missing_observations(log, &held, position, serves, period);
                let loss = Loss {
                    observation: missing > 0 || held.reanchored || (serves.is_some() && !fresh),
                    missing,
                    frame_silence: at - held.at,
                    input_silence: input_silence(log, held.since, position, at),
                };
                judged.push((position, flag, loss));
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

/// Observations the host meant to make between two log positions, apart from the one this frame
/// makes. Had one been made in this state, its frame would be the previous frame.
///
/// An extra frame polls the same inputs, so it stands in for an observation less than a period
/// away.
fn missing_observations(
    log: &[Fact],
    held: &Held,
    now: usize,
    serves: Option<usize>,
    period: Ticks,
) -> u64 {
    let mut missing = 0;
    for (position, fact) in log.iter().enumerate().take(now).skip(held.since + 1) {
        let Fact::Due {
            at,
            scheduled: true,
        } = *fact
        else {
            continue;
        };
        let replaced = held.extra.iter().any(|extra| (extra - at).abs() < period);
        if serves != Some(position) && !replaced {
            missing += 1;
        }
    }
    missing
}

/// The longest silence that ends after `since`, over the moments at which the host's copy equalled
/// the source's value and the host had proof of it.
fn input_silence(log: &[Fact], since: usize, now: usize, at: Ticks) -> Option<Ticks> {
    let mut source = 0_u32;
    let mut copy = None;
    let mut known_stale = false;
    let mut start = 0;
    let mut last = None;
    let mut longest = 0;
    let mut living_proof = false;
    for (position, fact) in log.iter().enumerate().take(now) {
        let proof = match *fact {
            Fact::Declared { at } => {
                // A host that goes on living keeps its copy of the input.
                let held = last.filter(|_| living_proof);
                start = at;
                last = Some(held.map_or(at, |held: Ticks| held.max(at)));
                continue;
            }
            Fact::Changed => {
                source += 1;
                continue;
            }
            Fact::ProcessDied => {
                copy = None;
                living_proof = false;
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
        living_proof = true;
        // Before the schedule starts there is no silence to count.
        let proof = proof.max(start);
        if position > since {
            longest = longest.max(proof - last?);
        }
        last = Some(proof);
    }
    if !living_proof || known_stale {
        return None;
    }
    Some(longest.max(at - last?))
}
