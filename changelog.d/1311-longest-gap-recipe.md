---
section: Added
---
- The guide has the frame-continuity
  [recipe](https://github.com/jscott3201/open-control-engine/blob/development/docs/host-responsibilities.md#a-rule-that-states-the-longest-gap-it-accepts)
  for a rule that states the longest gap it accepts: one `MaxGap::reported` tracker for each input, no
  tracker of the frames, and no `MissedPoll` for a lost poll (#1311).
