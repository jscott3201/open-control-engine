---
section: Migration notes
---
- Delete match arms and receipt rules for `derivative-scale`, `filter-numerator`, `filter-step-ratio`,
  `filtered-value`, `weighted-filter-input`, `integral-increment`, `-sum`, `-slope` and `-gain`,
  `corrected-integral-error` and `anti-windup-numerator`, `-denominator` and `-correction`. A PID now
  names `proportional-term`, `derivative-term`, `proportional-plus-derivative` or `unlimited-output`,
  at emit, and no longer `derivative-difference` (#1214).
