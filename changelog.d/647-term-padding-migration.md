---
section: Migration notes
---
- Remove leading and trailing whitespace from term strings, typed literals’ `@value` and IRI nodes’ `@id` before loading or importing CXF. Internal ASCII spaces in strings remain significant (#647).
