# Stamp frames with the instants of a schedule, and say when one was missed

The engine takes the model time of every frame from its host, and blocks that wait or sample on a
period rest on it. A loop wakes a little late each time, and a clock made by adding the period
drifts. `oce-cadence` gives a host the instant it meant instead: `t0 + k * period`, computed from
`k` each time. It also computes the frame-continuity flag, the Boolean input that tells a rule
whether an observation was lost since the previous frame.

The crate is `#![no_std]` and `#![forbid(unsafe_code)]`, uses no `alloc` and has no dependencies,
so a host can link it in firmware too. It reads no clock. `oce-api` is a dev-dependency only.

## Stamp a frame

```rust
use oce_cadence::{Cadence, CadenceError, Slot, seconds_from_nanos};

/// What a tick of the host's timer leads to.
#[derive(Debug, PartialEq)]
enum Tick {
    /// Run a frame at this model time, and raise an alarm for the error if there is one.
    Run(f64, Option<CadenceError>),
    /// The instant has its frame already: run nothing.
    SecondFrameForAnInstant,
}

/// `due` is the instant the timer fired for, `since_origin` the clock reading in nanoseconds
/// since the run's origin, and `last_frame_time` what `Engine::last_frame_time()` reads.
fn tick(cadence: &Cadence, due: u64, since_origin: i128, last_frame_time: Option<f64>) -> Tick {
    let reading = seconds_from_nanos(since_origin);
    let (time, alarm) = match cadence.locate(reading) {
        // On time for the instant this tick serves: stamp the instant.
        Ok(Slot::OnTime { index, instant, .. }) if index == due => (instant, None),
        // Late or early, between two windows or inside another instant's: run at the reading.
        Ok(_) => (reading, None),
        // The cadence does not describe this host any more. Run the frame, and raise an alarm.
        Err(error) => (reading, Some(error)),
    };
    // Ask the engine, not a variable: after a restart a variable is empty.
    if last_frame_time == Some(time) {
        Tick::SecondFrameForAnInstant
    } else {
        Tick::Run(time, alarm)
    }
}

fn main() -> Result<(), CadenceError> {
    // A poll each minute from the start of the run. The horizon is 100 years, far beyond it.
    const CENTURY: f64 = 100.0 * 366.0 * 86_400.0;
    const SECOND: i128 = 1_000_000_000;
    let cadence = Cadence::new(0.0, 60.0, CENTURY)?;
    // 1.25 s late: stamped with the instant.
    assert_eq!(tick(&cadence, 2, 121_250_000_000, Some(60.0)), Tick::Run(120.0, None));
    // The timer fires again in the same window.
    assert_eq!(tick(&cadence, 2, 124 * SECOND, Some(120.0)), Tick::SecondFrameForAnInstant);
    // 20 s early, between two windows.
    assert_eq!(tick(&cadence, 3, 160 * SECOND, Some(120.0)), Tick::Run(160.0, None));
    // The tick for 120 s is served at 170 s, inside the window of 180 s. It runs at 170 s, and
    // the instant 180 s keeps its own frame.
    assert_eq!(tick(&cadence, 2, 170 * SECOND, Some(60.0)), Tick::Run(170.0, None));
    assert_eq!(tick(&cadence, 3, 180 * SECOND, Some(170.0)), Tick::Run(180.0, None));

    // A wrong declaration: `t0` in UNIX seconds, and readings that count from the run's origin.
    let wrong = Cadence::new(1.7e9, 60.0, 1.7e9 + CENTURY)?;
    let alarm = Some(CadenceError::BeforeStart);
    assert_eq!(tick(&wrong, 2, 121_250_000_000, None), Tick::Run(121.25, alarm));
    Ok(())
}
```

- **`locate`** is for a host whose frames can be late. A reading within the tolerance of an instant
  is `OnTime`: stamp the frame with that `instant`, and the jitter never reaches the engine. Its
  `margin` is the distance to the nearer end of the window; one that keeps shrinking is drift.
- **`locate` gives the nearest window, not the instant a late frame was due for.** A frame due at
  120 that runs at 170 is `OnTime` for 180. Stamped 180, it would leave the real instant 180
  without a frame. So a host that serves late ticks compares `index` with the instant it is
  serving, as above, and runs the frame at its reading when they differ.
- **`instant(k)`** is for a host whose scheduler guarantees the instant: a simulation, a replay or
  a hard real-time loop. `k` counts instants since `t0`, not frames run, so a skipped frame still
  advances it.

Two readings `OnTime` for one `index` are one instant. Do not run a second frame for it: a frame at
an equal time
[advances state again](../../../docs/host-responsibilities.md#one-call-is-one-hosttick-transition).
The check reads the engine's last frame time, as above.

## Compute the frame-continuity flag

A rule that must know whether an observation was lost reads a Boolean input, frame continuity:
true when no scheduled observation was missed since the previous frame. The engine does not
compute it. `FrameContinuity` does, for one engine and one schedule.

```rust
use oce_cadence::{Break, Cadence, EngineMarks, FrameContinuity};

/// One frame, in the order the tracker needs. `last_frame_time` reads the engine
/// (`Engine::last_frame_time()`), and `execute` runs the frame at the time and with the flag it is
/// given and says whether the engine accepted it. Returns the flag.
fn frame(
    continuity: &mut FrameContinuity,
    time: f64,
    polled: bool,
    last_frame_time: impl Fn() -> Option<f64>,
    execute: impl FnOnce(f64, bool) -> bool,
) -> bool {
    // 1. Report what the poll revealed, before every frame that runs on a held value.
    if !polled {
        continuity.report(Break::MissedPoll);
    }
    // 2. The marks, from the engine. 3. The flag: total, so no error stops the loop.
    let marks = EngineMarks::new(last_frame_time());
    let (continuous, token) = continuity.flag(time, marks);
    // 4. and 5. Write the flag into the inputs, and execute at the same time, bit for bit.
    let accepted = execute(time, continuous);
    // 6. Accept only a frame the engine accepted.
    if accepted && let Some(token) = token {
        let _ = continuity.accept(token);
    }
    continuous
}

fn main() -> Result<(), oce_cadence::CadenceError> {
    let cadence = Cadence::new(0.0, 60.0, 3.2e9)?;
    // A new tracker in every new process, and for every engine it loads, restores or seeds.
    let mut continuity = FrameContinuity::new(cadence.into());
    // Stands in for the engine: the time of the last frame it accepted.
    let engine = core::cell::Cell::new(None);
    let mut run = |time: f64, polled: bool| {
        let execute = |time, _flag| {
            engine.set(Some(time));
            true
        };
        frame(&mut continuity, time, polled, || engine.get(), execute)
    };
    assert!(run(0.0, true));
    assert!(run(60.0, true));
    // The frame due at 120 s never ran: the next one reads false, and the one after it true.
    assert!(!run(180.0, true));
    assert!(run(240.0, true));
    // A poll failed: the frame runs on held values and reads false.
    assert!(!run(300.0, false));
    assert!(run(360.0, true));
    Ok(())
}
```

- **The order matters.** Nothing else touches the engine from the marks to the `accept`: no
  restore, no re-seed, no re-anchor, no other frame. A host that never calls `accept` reads false
  for ever.
- **The tracker cannot detect a re-anchor.** The marks hold no skipped model time until the
  engine has a re-anchor call (issue #1167). A host that skips model time reports
  `Break::Reanchor`.
- **The marks come from the engine**, never from the host's own bookkeeping:
  `Engine::last_frame_time()` on the facade, `Executable::time()` on the `no_std` blob entry.
  That is how the tracker finds a restore, a re-seed, and a frame that ran without a verdict.
- **A tracker has no saved form**, and it is not `Clone`. Make a new one in every new process,
  and for every engine the process loads, restores or seeds. It costs one false frame on an
  engine that holds a frame. Under `MaxGap::reported` it also reads false until a sighting has
  come and one more frame has passed, unless it is seeded from the tracker it replaces (below).
- **`verdict`** gives the detail behind the flag: the reason, the number of empty windows, the
  margin to the window's end and the causes consumed.
- **One late frame gives one false verdict.** Frames at 0, 60, 170 and 180 read true, true, false,
  true: the late frame was accepted, so the frame after it has lost nothing more.

**The tracker cannot see everything.** A frame on a held value, a clock that lost time, a restore
under a running tracker and a lapsed subscription are the host's to report, with
`report(Break::…)`. The
[host responsibilities](../../../docs/host-responsibilities.md#frame-continuity-is-host-computed)
list every duty, with a sequence that reads true wrongly without it. The one silent failure is a
frame that lands in a neighbouring instant's window: on the default tolerance, jitter below a
quarter of the period excludes it.

### A host with no fixed phase, and inputs that arrive by change of value

A `MaxGap` is a schedule without instants.

- `MaxGap::frames(start, period)`: each accepted frame is a sighting, at most one and a half
  periods after the one before. For a loop that sleeps a period after each frame. The host submits
  no frame beside its scheduled ones. `frames_with_gap` takes a gap from one period to below two.
- `MaxGap::reported(start, gap)`: each `sighted(time)` call is a sighting, and frames are not. For
  an input that arrives by change of value or more slowly than the frames: one tracker per
  subscription, with a sighting for each notification that carries the value and each successful
  re-read. True means only "no silence longer than `gap`".

A host supplies the conjunction of its trackers' flags. A new `reported` tracker in a process that
kept running is seeded from the tracker it replaces and from nothing else: the host reports every
loss of time it knows of, reads `last_sighting()` from the old tracker, and gives the new one that
time, moved to the new engine's time, with `sighted`. It may lie before the start. When
`last_sighting()` is `None` the tracker has dropped its sighting, and the host gives nothing. A
new process reads every input again instead.

### A clock that can be set

A host that stamps with a clock nobody sets, and that runs through a suspend, has nothing to
check. One whose stamping clock can be set reads it with a second clock, as one pair, for every
frame, and asks `ClockCheck`:

```rust
use oce_cadence::ClockCheck;

const SECOND: i128 = 1_000_000_000;
// Find a loss of more than 15 s: above the noise of a pair, below `period / 2 - 2 * jitter`.
let mut check = ClockCheck::new(15 * SECOND as u64);
// (the stamping clock, the second clock), in nanoseconds.
assert!(!check.lost_time(1_000 * SECOND, 0));
assert!(!check.lost_time(1_060 * SECOND, 60 * SECOND));
// Set back a minute: report `Break::ClockStep` before this frame's verdict.
assert!(check.lost_time(1_120 * SECOND, 180 * SECOND));
```

Stamp the frame from the very reading that was checked.

## Choose the schedule

| Argument | What to say |
| --- | --- |
| `t0` | The first instant. It also sets where in the period the frames fall: a host that polls on the half minute says 30, not 0. |
| `period` | Seconds from one instant to the next. |
| `horizon` | The last instant is the largest one at or before it. Choose it far beyond the run: no stamp depends on it. A far one only raises the shortest period accepted, to 4e-6 s at 100 years from zero. |
| `Tolerance` | How far from its instant a frame is still on time. `Quarter` of the period is the default. `Half` leaves no gap between windows, and a time midway belongs to the later instant. `Seconds` takes any value from zero to below half the period. Zero suits times that are stamps already, not clock readings: `3 * 0.1` is not the `0.3` that a clock reads. |
| `MaxGap` | In place of a cadence, for a host with no fixed phase: a start time and the longest gap between sightings. It has no horizon and no check of the clock's resolution. |

Keep the run's origin near its start. One unit in the last place is 3.7e-9 s a year into a run and
2.4e-7 s at UNIX epoch seconds. Subtract the origin from a nanosecond clock in integers, then call
`seconds_from_nanos`.

## What is refused, and when

Everything that could fail later is checked when the cadence is built. `new` and `with_tolerance`
return the first of these that applies:

| Error | Cause |
| --- | --- |
| `Start` | Not finite, or beyond the engine's frame-time limit. |
| `Period` | Zero, negative, not finite or beyond that limit. |
| `Horizon` | Before `t0`, not finite or beyond that limit. |
| `Tolerance` | Seconds below zero, or not below half the period. |
| `Gap` | A maximum gap outside its range: with frames as sightings, below one period or not below two; with reported sightings, not above zero or beyond the frame-time limit. |
| `Resolution` | The clock is too coarse at the cadence's largest time to tell its windows apart. `new` needs a period of eight units in the last place there. For a horizon of 100 years that is 4e-6 s when `t0` is zero and 8e-6 s when `t0` is in UNIX epoch seconds. |

After that `locate` refuses only three times: `NotFinite`, `BeforeStart` (before the first window)
and `PastHorizon` (after the last window). Any of them means that the declaration is wrong (a `t0`
on another time base than the readings, for example), that the clock is, or that the horizon has
passed. Run such a frame at its own reading, because control must not stop, and raise an alarm:
frames are not stamped until the cause is fixed. The engine refuses only a reading that is not
finite or is beyond its frame-time limit.

The last window is whole, so a late reading of the last instant is on time also when it is past the
horizon. A `PastHorizon` reading is never before the last stamp, so the engine does not refuse it as
a step back.

A `FrameContinuity` refuses with a `ContinuityError`, and every refusal reads false:

| Error | Cause |
| --- | --- |
| `NotFinite` | The time of a verdict or of a sighting is not finite. |
| `EngineTime` | The engine's last frame time is not finite. Pends `Restore`. |
| `Regression` | The frame is before the engine's last one. Pends `ClockStep`. |
| `BeforeStart`, `PastHorizon` | The frame is outside the schedule. |
| `StaleToken` | `accept` was given a token that is not the latest verdict's, or a used one. |
| `NotReported` | `sighted` was called on a schedule that is not `MaxGap::reported`. |

## Precision

An instant takes two roundings, one of `k * period` and one of the sum. For `t0 >= 0` it is within
one unit in the last place of the exact `t0 + k * period` of the two `f64` values. For a negative
`t0` the unit is that of the larger of the product and the result. Adding the period 600 times from
UNIX epoch seconds at 0.1 s is 5.7e-5 s off.

The tests hold these against exact integer arithmetic, and `tests/fixtures/instants.txt` pins a
table of instants bit for bit. The tracker runs beside a reference implementation of the design
note's rules in `tests/continuity`, with an oracle that judges random histories from what really
happened; `tests/fixtures/verdicts.txt` pins a table of verdicts. The
[design note](../../../docs/design/frame-cadence.md) has the rules and the reasons.
[Crates a host may link](../../../docs/facade-contracts.md#crates-a-host-may-link) has the
stability statement: this crate joins the 1.0 API freeze, and before 1.0 a host pins a commit.
