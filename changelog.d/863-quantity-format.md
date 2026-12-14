---
section: Changed
---
- **Breaking (format):** A prefix-qualified `S231:quantity` `@id` now contributes its expanded
  IRI to the canonical content ID and §7.10 comparisons. Bare strings remain literal. Compact
  and full IRIs now agree; a compact-looking string and that IRI can conflict (#863).
