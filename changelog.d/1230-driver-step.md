---
section: Changed
---
- **Breaking (API):** `oce-graph`'s `EvalContext` gains `step` and `skipped`, and `FrameDriver`
  gains `skipped`: the frame driver now computes each frame's time step once
  (`oce_graph::frame::frame_step`) and hands it to every block, which reads it as
  `oce_blocks::Ctx::step()` (#1230).
