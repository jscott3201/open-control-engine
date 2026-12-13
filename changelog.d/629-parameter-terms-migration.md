---
section: Migration notes
---
- Remove all three term attributes and their aliases from Integer and Boolean parameter nodes before loading or importing CXF. Check the block catalog as well as explicit `isOfDataType` declarations (#629).
