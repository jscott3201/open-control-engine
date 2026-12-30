---
section: Migration notes
---
- **CLI:** `oce import` can write to stderr at exit 0, and nothing turns that off. Do not merge stderr
  into the output (`oce import f > out.oce 2>&1`): use `-o`, or redirect stdout alone. A wrapper that
  takes any stderr as a failure reads the exit status (#1430).
