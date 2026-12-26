---
section: Migration notes
---
- Check large vector sets, and `VerifyLimits` of your own. `run_vectors` now runs the subject once
  per execution mode, so a set counts `(N + 1) * scenarios * (2 + mutants)` frames, and the
  subject's bytes count twice. A scenario whose trace needs more than half of `max_trace_bytes` is
  `replay-failed` with the cause `trace-too-large`. Split a set that passes the default limits: they
  cannot be raised (#1279).
