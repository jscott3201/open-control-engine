---
section: Changed
---
- A finding about a parameter writes a number below `1e-4` or from `1e16` with an exponent: a limit reads
  `1e-37`, not 37 digits. The one about `Td/Nd` writes a whole number without `.0`, as in `1e-12/20`. Each
  text reads back to the same number, and no code changes (#1434).
