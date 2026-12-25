---
section: Changed
---
- **Breaking (format):** A state snapshot records the declared frame period of its engine, in eight
  bytes that were zero. The length does not change, and an engine without a period writes the bytes
  it wrote before (#1314).
