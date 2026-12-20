---
section: Added
---
- `oce-cadence` computes the frame-continuity flag: `FrameContinuity` reads false when a scheduled
  observation was missed, under a `Cadence` or a `MaxGap`, and `ClockCheck` finds a stamping clock
  that lost time. The
  [host contract](https://github.com/jscott3201/open-control-engine/blob/development/docs/host-responsibilities.md#frame-continuity-is-host-computed)
  lists what a host reports (#1271).
