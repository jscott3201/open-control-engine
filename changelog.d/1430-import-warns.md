---
section: Changed
---
- **CLI:** `oce import` warns on stderr when `oce validate` refuses the sequence it wrote, and names
  the first ten findings by code, block and parameter. It still writes the file and exits 0, stdout
  is unchanged, and `--render never` does not turn the warning off (#1430).
