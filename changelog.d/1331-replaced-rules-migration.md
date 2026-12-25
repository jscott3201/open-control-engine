---
section: Migration notes
---
- A rule that loads can give another result. Before you move to 0.14.0, replace HW-0011, VAV-0005 and
  VFD-0004 of open-control-library v0.3.1 by their v0.4.0 versions: the old ones can report a false
  fault from 6 minutes after a start (VAV-0005: 16), and the move is a start, because no older
  snapshot is accepted. SYS-0006 moves some results by one frame, in both releases (#1331).
