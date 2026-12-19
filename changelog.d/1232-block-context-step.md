---
section: Changed
---
- **Breaking (API):** in `oce-blocks`, a directly evaluated class that keeps time takes its first
  frame and its step from the context alone. In a debug build `Ctx::step()` panics on a context
  that was not given one; a release build reads `0.0` (#1232).
