---
section: Changed
---
- **Breaking (API):** `oce-graph`, `oce-blocks`: `compile` reads an algebraic block's feedthrough
  from `Block::feedthrough_inputs`. A `Block` of your own that overrides it must name the inputs its
  `feeds_through` does. `topo_sort` orders blocks by the graph it is given: pass the model's own
  (#1222).
