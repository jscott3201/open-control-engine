---
section: Fixed
---
- `oce-conformance` now resolves opposite-zero ties to `-0.0` for lower bounds
  and `+0.0` for upper bounds, and reports zero error as `+0.0` across targets
  and build profiles. Comparison verdicts are unchanged (#686).
