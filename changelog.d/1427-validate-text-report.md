---
section: Changed
---
- **Breaking (API):** `oce-author`: `validate_text` and `validate_text_author_side` return a
  `ValidateTextReport` with the list in `findings`, and `has_errors()`. The compiler warns about one
  that is not used, as in `validate_text(text)?;`. The findings are the same (#1427).
