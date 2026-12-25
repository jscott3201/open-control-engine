---
section: Migration notes
---
- Revalidate expected outputs of a model with `PID` or `PIDWithReset`. `P` and `D` still show a
  frame's own error; the integral shows it from the next frame on, also after a reset. A frame rate
  raised only to keep the integral stable (`2*Ti*Ni`) can go back to what the process needs.
  Recompile blobs and start fresh state instead of restoring an earlier 0.14.0 development snapshot
  (#1214).
