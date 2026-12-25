---
section: Migration notes
---
- Declare your frame period in the upgrade to this release: it starts your programs cold anyway, and
  a later first declaration, or another period, does so again. Give the shortest normal time between
  two frames. Add the period to the key of stored blobs, because the content id does not cover it.
  Keep the number with each run: the window warning does not print it (#1314).
