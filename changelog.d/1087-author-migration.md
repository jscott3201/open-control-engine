---
section: Migration notes
---
- **Breaking (API):** In `oce-author`, omit `io` for unchanged wire documents.
  Use `SequenceBuilder::io` and `Boundary.io` for explicit requests. Match
  `io-settings` and use `IoFault::code()` for the cause. Write `@io("…")`
  in text or a string under `urn:oce:io` in CXF (#1087).
