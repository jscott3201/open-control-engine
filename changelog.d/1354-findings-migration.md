---
section: Migration notes
---
- A function that ends in `engine.resume()` now needs `let _ = engine.resume()?; Ok(())`. Match
  `OcError::ParamRange { path, .. }`. Read `ResumeReport::warnings` after each change: unusual
  values of a `VariablePulse`, `Stage`, `Proof`, `Limiter`, `Hysteresis` or PID were silent before.
  If the findings take more than 8 MiB of text, `resume` returns `OcError::Validate`, as a load
  does, and the changes stay pending. Receipts of `oce verify` do not record findings (#1354, #1426).
