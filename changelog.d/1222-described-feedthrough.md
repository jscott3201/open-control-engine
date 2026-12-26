---
section: Changed
---
- `oce_graph::compile` reads an algebraic block's feedthrough from `Block::feedthrough_inputs`. A
  `Block` of your own that overrides it must name the inputs its `feeds_through` does. `topo_sort`
  takes the block order from the graph it is given: pass the model's own (#1222).
