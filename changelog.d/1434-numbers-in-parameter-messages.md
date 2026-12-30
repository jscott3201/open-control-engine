---
section: Changed
---
- A finding about a parameter writes a number below `1e-4` or from `1e16` with an exponent: a limit reads
  `1e-37` and not 37 digits. The text still reads back to the same number. Codes and the format of a
  report do not change (#1434).
