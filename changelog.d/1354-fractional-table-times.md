---
section: Fixed
---
- `Engine::set_param` accepts a fractional time, such as 1.5, in a Logical or Integer `TimeTable`,
  as a load does. Before, it applied the rule for the output cells to the time column too (#1354).
