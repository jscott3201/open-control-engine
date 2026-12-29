---
section: Migration notes
---
- After `validate_text` and `validate_text_author_side` of `oce-author`, take the list from the
  report: `validate_text(text)?.findings`. It can hold errors although the call is `Ok`: ask
  `has_errors()` before you use the text. To ignore it on purpose, write
  `let _ = validate_text(text)?;`. A `ParseError` is as before (#1427).
