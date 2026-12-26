---
section: Changed
---
- **CLI:** `oce verify` judges only the values that hold after all parameter edits of a scenario. So
  it accepts sets that it refused because of the order of the edits. The `detail` of a refused set
  gives up to eight errors, not only the first (#1370).
