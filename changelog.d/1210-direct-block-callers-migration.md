---
section: Migration notes
---
- Code that runs an `oce-blocks` block itself calls `advance_state` once per frame before any block
  emits, except at the first frame and at a step of zero, and `commit_state` last, after every
  block's `update_state`. Without them the state of the eight classes that hold an input does not
  advance. A `Block` of your own that overrides `feedthrough_inputs` must agree with its
  `feeds_through`. `Engine` and `Executable` need no change (#1210, #1222).
