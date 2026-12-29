---
section: Added
---
- `Engine::param_findings()` lists the warnings about the parameter values that hold now, pending
  changes included, or gives one error past 8 MiB of text. `Engine::resume` returns the warnings in
  a `ResumeReport`. A change no longer hides what a load would warn about (#1354, #1426).
