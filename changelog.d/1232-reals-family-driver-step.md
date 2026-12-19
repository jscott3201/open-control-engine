---
section: Changed
---
- **Breaking (format):** the Reals classes that integrate, filter, limit or average over time
  store no previous time, so each state region is one word shorter. A 0.13.0 development blob of
  one is refused. Outputs and content ids do not move (#1232).
