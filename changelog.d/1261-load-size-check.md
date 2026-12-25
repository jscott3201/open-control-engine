---
section: Changed
---
- A load checks the 64 MiB cap for the program manifest and the snapshot separately, so a model
  loads that only the two together kept out. A resume that lengthens a String parameter past the cap
  no longer stops a capture (#1261).
