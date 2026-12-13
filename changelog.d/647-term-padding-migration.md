---
section: Migration notes
---
- Trim CXF term strings, typed literals’ `@value` and IRI nodes’ `@id` before loading or importing. Preserve internal ASCII spaces. Handle padded `unit` and `displayUnit` IRI `@id` values as `malformed-document` in the engine (formerly `non-subset-construct`) (#647).
