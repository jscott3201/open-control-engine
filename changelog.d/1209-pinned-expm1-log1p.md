---
section: Added
---
- `oce-blocks`' pinned maths module adds `expm1`, `log1p`, `frexp` and `scalbn` for the coming
  held-input steps; no block calls them yet. Every native Linux strict-bit cell now reproduces a
  pinned table of `expm1` and `log1p` bits, each within one unit of a decimal reference (#1209).
