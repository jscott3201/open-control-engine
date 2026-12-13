---
section: Fixed
---
- `oce-api` now documents that `RunSeed::fresh_engine` and `Engine::resume`
  can return `OcError::Build(BuildError::StateTooLarge { .. })` if state-word
  reservation fails within the size limit. Hosts can retry with the same seed (#1014).
