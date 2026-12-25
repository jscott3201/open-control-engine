---
section: Migration notes
---
- After an error large enough to overflow a PID, checked execution can refuse every later frame, with
  `derivative-term` or `unlimited-output`. A frame at the last accepted time with a corrected error
  helps, unless the huge error came with the first frame, or a further frame was accepted after it. A
  reset of `PIDWithReset` clears the integral, not the derivative filter. The sure way out is a new
  load. See [the ways out](https://github.com/jscott3201/open-control-engine/blob/development/docs/host-responsibilities.md#when-a-held-input-overflows)
  (#1214).
