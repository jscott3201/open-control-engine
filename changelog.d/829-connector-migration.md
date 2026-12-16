---
section: Migration notes
---
- Set `signals: Vec::new()` on flat `oce-model` literals; keep imported evidence. Run
  `oce_validate::unify_and_validate` before export and handle agreement errors there.
  Resolve conflicting declarations and use one quantity key. Recheck input domains and
  absolute versus difference conversions. Re-export CXF, refresh IDs and receipts,
  recompile blobs from source and start with fresh state (#829) (#632) (#743).
