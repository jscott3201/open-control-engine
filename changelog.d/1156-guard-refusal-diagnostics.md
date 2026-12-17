---
section: Changed
---
- **Breaking (API):** `oce-cxf` and `oce-api` move some guard refusals to
  `conditional-guard-unknown-parameter`: an unknown name in a form outside the old subset
  (`x > 1`) or a bare literal right of `==` (`p == WaterBased`), once per occurrence (#1156).
