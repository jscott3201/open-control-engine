---
section: Changed
---
- **Breaking (API):** in `oce-graph`, `blob::Executable::restore_state_words` accepts some words
  it used to refuse: words taken at another model time, and in the reference mode corrupt words
  of a PI or PD `PID` or a `LimitSlewRate`. No previous time is stored to check them by (#1232).
