---
section: Migration notes
---
- A tuned `PID` or `PIDWithReset` loop that stays inside its limits keeps its tuning. With even frames
  its integral is one frame's action ahead of the old one after the start and after each reset. The
  derivative decays as `exp(-dt*Nd/Td)` and no longer as `1/(1 + dt*Nd/Td)`, so with frames that are
  long against `Td/Nd` a kick is gone after one frame. A loop leaves a limit at a different time
  (#1214).
