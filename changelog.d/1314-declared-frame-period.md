---
section: Added
---
- A host can declare how often it runs frames: `EngineOptions::frame_period` and
  `Engine::with_options`. Moving windows then keep only the history that this period needs: 136 state
  words instead of 7,214 for half an hour at a frame a minute (#1314).
