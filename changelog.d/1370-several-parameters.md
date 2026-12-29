---
section: Added
---
- `Engine::set_params` changes several parameters of a stopped engine in one step: all or none, judged
  by the final values. Its `SetParamsReport` has the warnings, or, past 8 MiB of text, one error;
  `resume` then refuses the values. `OcError::ParamsRefused` names the causes (#1370, #1426).
