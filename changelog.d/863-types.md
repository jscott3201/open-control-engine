---
section: Fixed
---
- **Breaking (API):** `oce-cxf` and `oce-api` reject foreign primitive datatype names and
  check literal tags even on unevaluated fields. Typed terms require XML Schema `string`;
  typed bounds require a supported numeric datatype (#863).
