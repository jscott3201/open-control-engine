---
section: Migration notes
---
- **CLI:** For `oce catalog`: a script that reads the report of a class without its required values
  passes `--json`; one that takes a `null` port list as "does not resolve" reads the exit status or
  `findings`; and a `--param` number drops a leading `+` or zero and has a digit on each side of its
  `.` (`3`, `1.0`, `0.5`) (#534).
