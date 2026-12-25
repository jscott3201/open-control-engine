---
section: Changed
---
- **Breaking (API):** `oce-verify`: `run_vectors` also runs Checked execution, counts it in the
  frame, load-byte and byte-frame budgets, and shares one replay's `max_trace_bytes` between a
  scenario's two traces. The receipt structs gain fields (#1279).
