---
section: Changed
---
- **Breaking (API):** `oce-author` stops stage 1 at the first block past 4,194,304
  constructed words or 65,536 scalar inputs and outputs combined. It reports
  `resource-limit-exceeded` before naming that block’s ports (#785).
