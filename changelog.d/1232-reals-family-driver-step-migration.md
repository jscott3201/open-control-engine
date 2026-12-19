---
section: Migration notes
---
- Recompile blobs that hold one of the seven Reals classes that keep time, and recapture every
  development snapshot (#1232). In stored fault receipts, state words after the previous time move
  down by one. Code that calls an `oce-blocks` block itself builds its context with `with_initial`
  and `with_step`. A host that calls `restore_state_words` keeps the model time and a checksum
  beside the words, and checks both before it restores them.
