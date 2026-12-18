---
section: Added
---
- A conditional guard may be any Boolean parameter expression of CDL §7.7.1 with the Table 7.2
  functions. It also reads `==`/`<>` on enums, Booleans and Strings (not in that text) and on
  Reals (listed; Modelica forbids it), the last three until #1186. `if` and other functions are
  refused (#1156).
