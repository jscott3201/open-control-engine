---
section: Changed
---
- `oce_graph::compile` reads a block's feedthrough from `Block::feedthrough_inputs`. A `Block` of your
  own that overrides it must name the inputs its `feeds_through` does; the default needs nothing
  (#1222).
