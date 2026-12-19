# Stamp frames with the instants of a schedule

The engine takes the model time of every frame from its host, and blocks that wait or sample on a
period rest on it. A loop wakes a little late each time, and a clock made by adding the period
drifts. `oce-cadence` gives a host the instant it meant instead: `t0 + k * period`, computed from
`k` each time.

The crate is `#![no_std]` and `#![forbid(unsafe_code)]`, uses no `alloc` and has no dependencies,
so a host can link it in firmware too. It reads no clock. `oce-api` is a dev-dependency only.

## Stamp a frame

```rust
use oce_cadence::{Cadence, CadenceError, Slot, seconds_from_nanos};

/// The model time of a frame, from a clock reading in nanoseconds since the run's origin, and the
/// error to raise an alarm for.
fn frame_time(cadence: &Cadence, since_origin: i128) -> (f64, Option<CadenceError>) {
    let reading = seconds_from_nanos(since_origin);
    match cadence.locate(reading) {
        Ok(Slot::OnTime { instant, .. }) => (instant, None),
        // Late or early: run the frame at its own reading.
        Ok(Slot::Between { .. }) => (reading, None),
        // The cadence does not describe this host any more. Run the frame, and raise an alarm.
        Err(error) => (reading, Some(error)),
    }
}

fn main() -> Result<(), CadenceError> {
    // A poll each minute from the start of the run. The horizon is 100 years, far beyond it.
    const CENTURY: f64 = 100.0 * 366.0 * 86_400.0;
    let cadence = Cadence::new(0.0, 60.0, CENTURY)?;
    assert_eq!(frame_time(&cadence, 121_250_000_000), (120.0, None)); // 1.25 s late
    assert_eq!(frame_time(&cadence, 160_000_000_000), (160.0, None)); // 20 s early

    // A wrong declaration: `t0` in UNIX seconds, and readings that count from the run's origin.
    let wrong = Cadence::new(1.7e9, 60.0, 1.7e9 + CENTURY)?;
    let alarm = Some(CadenceError::BeforeStart);
    assert_eq!(frame_time(&wrong, 121_250_000_000), (121.25, alarm));
    Ok(())
}
```

- **`locate`** is for a host whose frames can be late. A reading within the tolerance of an instant
  is `OnTime`: stamp the frame with that `instant`, and the jitter never reaches the engine. Its
  `margin` is the distance to the nearer end of the window; one that keeps shrinking is drift.
- **`instant(k)`** is for a host whose scheduler guarantees the instant: a simulation, a replay or
  a hard real-time loop. `k` counts instants since `t0`, not frames run, so a skipped frame still
  advances it.

Two readings `OnTime` for one `index` are one instant. Do not run a second frame for it: a frame at
an equal time
[advances state again](../../../docs/host-responsibilities.md#one-call-is-one-hosttick-transition).

## Choose the schedule

| Argument | What to say |
| --- | --- |
| `t0` | The first instant. It also sets where in the period the frames fall: a host that polls on the half minute says 30, not 0. |
| `period` | Seconds from one instant to the next. |
| `horizon` | The last instant is the largest one at or before it. Choose it far beyond the run: no stamp depends on it. A far one only raises the shortest period accepted, to 4e-6 s at 100 years from zero. |
| `Tolerance` | How far from its instant a frame is still on time. `Quarter` of the period is the default. `Half` leaves no gap between windows, and a time midway belongs to the later instant. `Seconds` takes any value from zero to below half the period. Zero suits times that are stamps already, not clock readings: `3 * 0.1` is not the `0.3` that a clock reads. |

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

## Precision

An instant takes two roundings, one of `k * period` and one of the sum. For `t0 >= 0` it is within
one unit in the last place of the exact `t0 + k * period` of the two `f64` values. For a negative
`t0` the unit is that of the larger of the product and the result. Adding the period 600 times from
UNIX epoch seconds at 0.1 s is 5.7e-5 s off.

The tests hold these against exact integer arithmetic, and `tests/fixtures/instants.txt` pins a
table of instants bit for bit. The
[design note](../../../docs/design/frame-cadence.md) has the rules and the reasons.
[Crates a host may link](../../../docs/facade-contracts.md#crates-a-host-may-link) has the
stability statement: this crate joins the 1.0 API freeze, and before 1.0 a host pins a commit.
