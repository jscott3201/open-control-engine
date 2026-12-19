---
section: Added
---
- `oce-cadence`, a `no_std` crate with no dependencies, gives a host the nominal instants of its
  schedule: `Cadence::instant` for frame `k`, `Cadence::locate` for a late clock reading, and
  `seconds_from_nanos`. It joins the 1.0 API freeze (#1190).
