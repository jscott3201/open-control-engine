---
section: Changed
---
- **Breaking (API):** `oce-author` carries optional `Sequence.io` and `Boundary.io`
  through the builder, text, wire and CXF. `oce-diff` compares each explicit field.
  **CLI:** `oce vocab` lists `@io` and `io-settings`; inspect the refusal's `io`
  object for the code, subject and field (#1087).
