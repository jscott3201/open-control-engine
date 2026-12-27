---
section: Added
---
- `Engine::set_params` changes several parameters of a stopped engine in one step. It judges only the
  final values, makes all of the changes or none, and returns the warnings in a `SetParamsReport`.
  `OcError::ParamsRefused` names the causes. Its documentation lists what can only show later (#1370).
