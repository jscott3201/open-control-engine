---
section: Migration notes
---
- Where `oce verify` refuses several edits of one block together, `path` is now the first of them in
  path order and only a place to start; before, it was the first one still refused after the others
  were made. `detail` names the errors, up to eight, and counts the rest: correct those and run
  again. `code` and `cause` stay the same. A vector set that split its edits over scenarios because
  of their order can join them (#1370).
