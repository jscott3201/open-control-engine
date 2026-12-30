---
section: Migration notes
---
- **CLI:** A script that reads the report of one `oce catalog` class without its required values passes
  `--json`. Ports that are not `null` no longer mean that a class resolved. For one class, read the exit
  status or `findings`. In the class list, a class that needs values has a parameter whose
  `default.kind` is `required` (#534).
