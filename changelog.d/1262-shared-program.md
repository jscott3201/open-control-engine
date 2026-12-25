---
section: Changed
---
- The engines that one `RunSeed` starts share its schedule, I/O inventory and load metadata as well
  as its graph. Each child of the 213-block controller adds 74 KB of heap instead of 295 KB. Outputs,
  snapshots and the API are unchanged (#1262).
