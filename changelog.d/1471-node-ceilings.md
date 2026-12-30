---
section: Fixed
---
- The host responsibilities promised too little memory for the nodes of a CXF document. They now give
  a tested ceiling for each named document and node count: 254 MB for the heaviest load found (was
  49 MB for 65,536 nodes) and 25 MB for a refusal with an escaped key. No limit changes (#1471).
