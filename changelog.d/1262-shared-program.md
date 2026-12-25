---
section: Changed
---
- The engines that one `RunSeed` starts share its schedule, I/O inventory and load metadata as well
  as its graph. In Checked, each child of the 213-block controller adds 90 KB of heap, not 311 KB
  (Reference: 74 KB, not 295 KB). Outputs, snapshots and the API are unchanged (#1262).
