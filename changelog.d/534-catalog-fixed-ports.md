---
section: Changed
---
- **CLI:** `oce catalog --json` lists the ports of the 31 classes whose required values do not change
  them, where `inputs` and `outputs` were `null`. They stay `null` for the eight classes whose ports
  depend on a value (#534).
