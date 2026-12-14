---
section: Migration notes
---
- Check that every positive `Stage` hold advances each frame time in binary64.
  On refusal apply host policy and resume only with an admissible
  observation. Input changes cannot help. If needed, recommission with
  a suitable hold or a fresh relative clock after checking absolute-time uses.
  Never shift saved state or invent ticks. Before raw `eval_tick` calls use
  `oce_graph::frame::check_time` before staging; direct `oce-blocks` callers
  must check `Block::time_is_representable` (#1057).
