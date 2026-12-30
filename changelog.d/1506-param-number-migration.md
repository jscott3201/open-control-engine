---
section: Migration notes
---
- **CLI:** Write an `oce catalog --param` number as a sequence does: `3` for `+3` or `003`, `1.0` for
  `1.`, `0.5` for `.5` (#534). For a Real parameter, write a whole number above 2^53 in magnitude with a
  fraction or an exponent: `9007199254740994.0` for `9007199254740994` (#1506).
