---
section: Fixed
---
- **CLI:** `oce catalog --param` refuses a whole number above 2^53 in magnitude for a Real parameter,
  exit 2, as a sequence does. It rounded the number, or took one past 64 bits, and said nothing
  (#1506).
