---
section: Migration notes
---
- Run `oce verify` again on every vector set and replace its receipt. If a scenario is refused in
  Checked execution, guard the divisor before the block at `checked.refusal`: a Switch after it does
  not help, and no vector can expect a refusal. Read
  `reference_status` where you read `status` for the comparison alone. Stamp registry bundles again:
  `oce fetch` refuses one stamped by 0.13.0 or earlier. In Rust, add `..` or `numeric` to matches on
  `RefusalCause::Engine` (#1279).
