---
section: Migration notes
---
- With a positive `h` below `1e-10`, the output of `Greater`, `GreaterThreshold`, `Less` and
  `LessThreshold` now turns off when the input returns to the limit, where it stayed on. It can switch more
  often. Look for such an `h` in your files and site values: write `1e-10` or more for a dead band, or `0`
  for none. Nothing changes for `h = 0` or `h >= 1e-10` (#1429).
