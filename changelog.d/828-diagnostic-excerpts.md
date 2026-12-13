---
section: Fixed
---
- **Breaking (API):** `oce-author` bounds and escapes CXF `ImportError.subject`, unknown and duplicate keys, namespace terms and IRIs, unresolved references and wire error keys, paths and details. Invisible values on known context bindings yield `WrongShape` instead of `UnknownKey` (#828).
