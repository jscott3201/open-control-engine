---
section: Migration notes
---
- A function that ends in `engine.resume()` and returns `Result<(), OcError>` now needs
  `engine.resume()?; Ok(())`. Match `OcError::ParamRange { path, .. }`. After each change read
  `ResumeReport::findings`: a `VariablePulse`, `Stage`, `Proof`, `Limiter`, `Hysteresis` or PID with
  unusual values gives a warning there that was silent before. Receipts of `oce verify` do not
  record these (#1354).
