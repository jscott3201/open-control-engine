---
section: Migration notes
---
- Add `"provided": []` to `host` in each stored `oce/bind/v1` request, and bind again: a report
  belongs to the exact bytes of its request. The decisions stay the same. If you read reports,
  accept the decision `provided`, whose `selected` holds the key `provided`, not `point` or
  `derivation`. To declare an input as your own, see the
  [guide](https://github.com/jscott3201/open-control-engine/blob/development/crates/leverage/oce-bind/README.md#a-signal-that-the-host-computes)
  (#1300).
