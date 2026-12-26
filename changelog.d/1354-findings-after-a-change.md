---
section: Added
---
- `Engine::param_findings()` lists the warnings about the parameter values that hold now, pending
  changes included. `Engine::resume` returns the same list in a `ResumeReport`. So a change can no
  longer bring in values that a load would warn about without a message (#1354).
