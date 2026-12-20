---
section: Fixed
---
- `CDL.Reals.Line` with a limit on now warns as upstream does: `line-support-points-not-increasing`
  on each evaluation where `x2 > x1` is false. Each such `Line` adds a record and 39 bytes to the
  checked warning reservation, so a tight arena can be refused with `CheckedLoadError::Reservation` (#767).
