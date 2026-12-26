---
section: Migration notes
---
- A rule that loads can give another result. Move to 0.14.0 and to open-control-library v0.4.1 in one
  step, and replace rule files of v0.3.1 with it: HW-0011, VAV-0005 and VFD-0004 can report a false
  fault from 6 minutes after a start (VAV-0005: 16), and the move is a start, because no older
  snapshot is accepted. SYS-0006 moves some results by one frame, and v0.4.1 expects the new ones.
  AHU-0022 can move more in the hour after a start, where it gives no verdict (#1331).
