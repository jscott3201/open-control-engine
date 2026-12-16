---
section: Migration notes
---
- **Breaking (API):** Use one `oce_api::engineering::IoBudget` per document;
  set `io: None` for absent requests. Handle `io-identity-loss`. Replace
  `point_list(None)` with `io().iter()` for connectors, `point_list()` for
  listed declarations or `input_points()` for bindings. Match `SignalDomain`
  and `PointType` (including Ei/Eo). Rebuild `ResolvedModel.inventory` from
  source; join all endpoints and pass optional `PortSettings` to
  `PointListRow::new` (#1087).
