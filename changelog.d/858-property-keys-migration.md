---
section: Migration notes
---
- Correct CXF keys and context bindings at the source, using exact ASCII spellings such as `S231:unit` or `qudt:hasUnit` with the proper namespace. Move custom non-ASCII properties to an extension vocabulary. Reload and verify previously ignored values. Match `malformed-document`, `vocabulary-namespace-mismatch` or the importer's `unknown-key` rather than parsing diagnostic excerpts (#858).
