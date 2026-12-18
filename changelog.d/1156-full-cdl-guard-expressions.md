---
section: Added
---
- A conditional guard may be any Boolean parameter expression of CDL §7.7.1 with the Table 7.2
  functions. It also reads `==`/`<>` on two values of one enumeration type, which that text does
  not list; on Booleans, Strings and Reals they are refused (#1186). `if` and other functions
  are refused (#1156).
