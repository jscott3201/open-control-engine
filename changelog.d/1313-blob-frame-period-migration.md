---
section: Migration notes
---
- Set `frame_period: None` where you build an `oce_graph::blob::BlobSource`, or the period you gave
  `RegistryEntry::build` for its blocks. A reader of the blob format of your own has to accept
  section 6 or refuse the blob: a program that has one runs with other state sizes. If you cache
  blobs by content id, add the period to the key: the id does not cover it (#1313).
