---
section: Changed
---
- A checked load refuses a hand-built model whose `Integers.Stage` has a non-finite
  `holdDuration`, as a numeric fault of the seeded next-event time. It used to load and be
  refused when it ran. CXF documents and blobs with one are refused as before (#1232).
