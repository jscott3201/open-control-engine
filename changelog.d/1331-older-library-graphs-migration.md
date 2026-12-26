---
section: Migration notes
---
- A CXF document of an older library still loads: `load_cxf` checks no engine version. Every graph
  of open-control-library v0.3.1 and v0.4.0 loads, in Checked and in Reference execution, and none
  is refused with `continuous-loop`. From 0.13.0 or earlier, 0.14.0 refuses blobs and snapshots, by
  version, and registry bundles, because their receipt records no Checked run. Fetch bundles again
  from open-control-library v0.4.1 (#1331).
