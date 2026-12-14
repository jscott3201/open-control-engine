---
section: Fixed
---
- The host guide corrects CXF load and content-hashing peaks: 24.1 MB for
  declared matrix paths totaling 64 MiB and 13.0 MB for messages filling
  the 4 MiB canonical encoding. The reader admits 8 MiB of messages, but
  that much cannot fit the canonical encoding (#776).
