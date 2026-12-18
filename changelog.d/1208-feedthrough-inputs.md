---
section: Added
---
- `oce_blocks::Block::feedthrough_inputs`, defaulted, and `FeedthroughInputs` describe the inputs
  an output feeds through from in constant space; every width-driven class answers one, so the
  continuous-loop check stays linear on a wide block (#1208).
