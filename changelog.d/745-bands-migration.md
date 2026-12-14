---
section: Migration notes
---
- Re-run vector sets with masked tolerances and commissioning runs with masked or
  uncovered samples. Review new failures and replace stored receipts and curves.
  Split Real plots at `nan`, retaining any preceding left limit; do not interpolate
  across gaps or pass gapped files to pyfunnel as one series. Use `masked_intervals`
  for exclusions. Drop imports of `MAX_MASKED_EXCEEDANCE`; the list is always empty.
  No input syntax changes (#745).
