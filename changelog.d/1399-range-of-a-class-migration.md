---
section: Migration notes
---
- Call `oce_vocab::parameter_range(class_path, name)` where you passed `&entry.param_rules`. A tool that
  parses the lines of `range`, from `oce-vocab` or `oce catalog --json`, must accept the end
  `(not part of the catalog tag)` and lines such as `Td left out is checked as raisingSlewRate * 10.0`
  (#1399).
