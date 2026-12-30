---
section: Fixed
---
- The host responsibilities promised too little memory for CXF documents. They now give tested
  ceilings for example documents, say that the 200 MB target is not met (largest peaks seen: 214 MB
  to read, 293 MB to load) and count the run state twice for checked execution (#1471).
