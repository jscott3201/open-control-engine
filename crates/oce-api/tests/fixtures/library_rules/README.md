# open-control-library fault-rule fixtures

These are byte-for-byte copies from [open-control-library](https://github.com/jscott3201/open-control-library).
The commit records provenance only. The engine does not pin the library or need a library checkout
for any gate. Change a rule upstream, then copy the files again and update this table.

- **Library commit:** `c76da45404f4efa66980ef4c59aad47fb34f88f4`
- **Library `ENGINE_PIN`:** `605c8000c0b26e23d02cd86ff6bd60bd55b34831` (engine 0.9.0)
- **License:** open-control-library is dual-licensed MIT OR Apache-2.0, the same terms as this
  repository. The copies keep those terms.

`library_rule_state_continuation.rs` checks restarts against the `oce/vectors/v1` scenarios:
seven for AHU-0016 (900 s persistence) and ten for AHU-0004 (3600 s moving window and
3600 s persistence). `slot_output_types.rs` reads both graphs. `oce-verify` and `oce-cli`
exercise the emitted graphs, vectors and all five mutants. The CLI also checks the authoring
files and library receipts. Cards and diagrams stay upstream.

| Fixture | Library source path | SHA-256 |
| --- | --- | --- |
| `AHU-0004/graph.cxf.jsonld` | `faults/ahu/AHU-0004/graph.cxf.jsonld` | `261d94d0c17c45899c7de140d709aa976da1e0e1138abfdde4c937e856bb79cd` |
| `AHU-0004/graph.oce` | `faults/ahu/AHU-0004/graph.oce` | `1708f60f9b3c8bc1ea9fbc1b69d7b901836435b375b14741cfe4fa73f050f39a` |
| `AHU-0004/mutants/count_threshold_low.cxf.jsonld` | `faults/ahu/AHU-0004/mutants/count_threshold_low.cxf.jsonld` | `c7b333401bb1c81da34bf0e06d628dba2ce101b193f8dbc3f0361d8f805ae813` |
| `AHU-0004/mutants/count_threshold_low.oce` | `faults/ahu/AHU-0004/mutants/count_threshold_low.oce` | `704a21908fa8ed71ae5584df44b78e8e9a8ce4aef95736e742c438b2a62a9933` |
| `AHU-0004/mutants/no_persistence.cxf.jsonld` | `faults/ahu/AHU-0004/mutants/no_persistence.cxf.jsonld` | `219567bb92e5abaa82860a5cbd879094afac1121f2eac8002306430a92d07da8` |
| `AHU-0004/mutants/no_persistence.oce` | `faults/ahu/AHU-0004/mutants/no_persistence.oce` | `67409b8f9f2137d10dc2d57469dd30bf574b240a1f1fde8d2f207293c983b4d5` |
| `AHU-0004/receipt.json` | `faults/ahu/AHU-0004/receipt.json` | `7d8a0ad7ad7ca8ad64b97d7b662220a84c5235d24540b7dcd37c1e3df2eeb70e` |
| `AHU-0004/vectors.json` | `faults/ahu/AHU-0004/vectors.json` | `e0bdbf365029c286e7b92ba1bb465b1551a032ba8f6cfd7a7f16467cdbd7f955` |
| `AHU-0016/graph.cxf.jsonld` | `faults/ahu/AHU-0016/graph.cxf.jsonld` | `cd0eb9b0934e6ec4e30dd910bad8711322718f9af9e008cae81944317c85417f` |
| `AHU-0016/graph.oce` | `faults/ahu/AHU-0016/graph.oce` | `04d6009452921fbda0658b4e1fb28b91341bc996fea07f653d8f53130c3a18c6` |
| `AHU-0016/mutants/cooling_threshold_high.cxf.jsonld` | `faults/ahu/AHU-0016/mutants/cooling_threshold_high.cxf.jsonld` | `0bf23259adbfe17800f2bbc2ca636f41ab9d19a49f5af53c05abe44fe8968daf` |
| `AHU-0016/mutants/cooling_threshold_high.oce` | `faults/ahu/AHU-0016/mutants/cooling_threshold_high.oce` | `a1ab47e2050efca7a442a1fd8268c3491bd0ac43b2f3399ce1710f22e688f2b7` |
| `AHU-0016/mutants/heating_threshold_high.cxf.jsonld` | `faults/ahu/AHU-0016/mutants/heating_threshold_high.cxf.jsonld` | `8243b065bf6ed41e6f1079035cfddca1049077c495b096bdfa8139ffc44a1fad` |
| `AHU-0016/mutants/heating_threshold_high.oce` | `faults/ahu/AHU-0016/mutants/heating_threshold_high.oce` | `53f0d060350109f85a8382ee38c8d6dd138daf8f962bec6b02c3b3e8db50a032` |
| `AHU-0016/mutants/no_persistence.cxf.jsonld` | `faults/ahu/AHU-0016/mutants/no_persistence.cxf.jsonld` | `11830637e7ebf6af9db4532446cb85f58c08a396d9367507937258e14e89e633` |
| `AHU-0016/mutants/no_persistence.oce` | `faults/ahu/AHU-0016/mutants/no_persistence.oce` | `bf35acd708cae814f5a141949a97d20e93c448d4e95d978f8b551f559604c3ba` |
| `AHU-0016/receipt.json` | `faults/ahu/AHU-0016/receipt.json` | `bb0019492f12bb49690f78a9b7095efddc0f6e5b5ccdfe08a6a75d7ccd7d09df` |
| `AHU-0016/vectors.json` | `faults/ahu/AHU-0016/vectors.json` | `a92b4c1631602c47d68a238d096ecff8715b119b81ddbf5e0976b2cdeaf4441b` |
