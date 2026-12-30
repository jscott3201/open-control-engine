---
section: Added
---
- `oce_blocks::SMALL` and `oce_blocks::MIN_TIMETABLE_PERIOD` are public: `Constants.small` of the CDL
  source, `1e-37`, and the smallest period of an Integer or a Boolean time table, `1e-6` s. The
  blocks and the parameter check read both from there. No limit changes (#1436).
