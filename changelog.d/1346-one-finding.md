---
section: Fixed
---
- One wrong value has one finding where some had two or three: a parameter of the wrong kind, an Integer
  above 2^53 on a Real parameter (reported as not exact, without a limit), and an `n` of `Stage` below 1,
  where `set_params` no longer names `h`. The same values are refused (#1346).
