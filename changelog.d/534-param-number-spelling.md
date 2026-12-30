---
section: Changed
---
- **CLI:** `oce catalog --param` refuses a number that a sequence cannot spell (`+3`, `003`, `1.`,
  `.5`) as `malformed-value`, exit 2. It accepted them (#534).
