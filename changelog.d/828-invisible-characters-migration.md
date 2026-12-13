---
section: Migration notes
---
- Check CXF keys, typing tokens, context bindings and terms with `is_cxf_invisible` rather than the narrower `is_format_or_control`. Correct the source spelling and reload. For `oce check` and `oce import`, handle exit 2 and match refusal codes rather than raw key or subject text: diagnostic excerpts are bounded and escape invisible characters as `\u{…}` (#828).
