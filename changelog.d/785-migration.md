---
section: Migration notes
---
- Handle `resource-limit-exceeded` in `oce-author` and CLI stage-1 findings, including
  `EmitError::Invalid` where a size or engine refusal might previously have occurred.
  Reduce table or matrix sizes for excess words and vector widths for excess ports.
  Revalidate after fixing the reported block: the pass stops there (#785).
