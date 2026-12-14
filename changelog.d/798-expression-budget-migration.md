---
section: Migration notes
---
- Revalidate CXF documents with long expressions or many owners of one parameter.
  On an expression work-budget refusal, shorten the source or replace constant
  expressions with equivalent typed literals. Shared results save parse work,
  but each owner still pays evaluation work and name-dependent bindings are
  parsed under each owner's scope. The 64 MiB source ceiling is cumulative,
  reduced by evaluation work: discovery and grounding can each parse the same
  text again in different passes (#798).
