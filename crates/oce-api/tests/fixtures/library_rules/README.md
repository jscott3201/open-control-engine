# open-control-library fault-rule fixtures

These are byte-for-byte copies from [open-control-library](https://github.com/jscott3201/open-control-library).
The commit records provenance only. The engine does not pin the library or need a library checkout
for any gate. Change a rule upstream, then copy the files again and update this table.

- **Library commit:** `c3d6285ee89a54f1534907befcf9aef2511e8eb7` (tag `v0.4.0`). The files of AHU-0004
  and AHU-0016 were copied at `5fafc77c4fca5fb148edc37a3fcb79693fd873c2` (tag `v0.3.1`) and are the
  same bytes at both.
- **Library `ENGINE_PIN`:** `00ee4dddc2a5a134dfdea72c27b4d3cee0a43239` (engine 0.13.0) at both
- **License:** open-control-library is dual-licensed MIT OR Apache-2.0, the same terms as this
  repository. The copies keep those terms.

`library_rule_state_continuation.rs` checks restarts against the `oce/vectors/v1` scenarios:
seven for AHU-0016 (900 s persistence) and 13 for AHU-0004 (changes counted over the trailing
hour on a 300 s sample, 3600 s persistence, and `yWindowValid`, which says whether the count can
be read). `slot_output_types.rs` reads both graphs. `oce-verify` and `oce-cli` exercise the
emitted graphs, vectors and all seven mutants. The CLI also checks the authoring files, and holds
the receipt it issues for each rule to the library's own, content ID included. Cards and diagrams
stay upstream.

`library_rule_frame_period.rs` runs five more rules, with 21 moving windows between them, with and
without a declared frame period (`docs/design/declared-frame-period.md` §8). Only their graphs are
copied: the test generates its inputs, and the library runs its own vectors. The test holds each
graph to the content ID in the library's receipt of the rule:

| Rule | Step of the library's vectors | Moving windows | Content ID |
| --- | --- | --- | --- |
| AHU-0022 | 30 s | 120 s and 3 × 900 s | `oce:canon1:697ac3c5abab738454054e797b0ccebba427d5533170fa6b6238c32713825e4c` |
| VAV-0005 | 60 s | 3 × 1800 s | `oce:canon1:97aa83c254990e8eb0e3950679b75cccd88e2019b85edd2fe20926601db89581` |
| HW-0011 | 60 s | 6 × 1800 s | `oce:canon1:12b67e2abf2793908c7eb654594ecae0a2a517769526235eb40d11867eaa806f` |
| VFD-0004 | 60 s | 6 × 900 s | `oce:canon1:5f04f3ca5360d32fa8afb4bb231eaec0a41d4264e2423bba0425c63e02fc2b22` |
| SYS-0006 | 60 s | 2 × 3600 s | `oce:canon1:754cc5fc3bb32f4d7a606d9f34edc70efb2ce28636da40414bcbd45d3a92b7a0` |

| Fixture | Library source path | SHA-256 |
| --- | --- | --- |
| `AHU-0004/graph.cxf.jsonld` | `faults/ahu/AHU-0004/graph.cxf.jsonld` | `c183bd46ac36652a00d53027286b4d6a88371f0e2b69fdf111d913c0840953b6` |
| `AHU-0004/graph.oce` | `faults/ahu/AHU-0004/graph.oce` | `73fc4a9fa7b17874d9d69586e31de2a48d513b1ca081d69916333ffd850215fa` |
| `AHU-0004/mutants/change_one_stage_extra.cxf.jsonld` | `faults/ahu/AHU-0004/mutants/change_one_stage_extra.cxf.jsonld` | `0b672f34e86fb09c360b5e9ab15a858cb4dd17562722169cfe24e534116ae814` |
| `AHU-0004/mutants/change_one_stage_extra.oce` | `faults/ahu/AHU-0004/mutants/change_one_stage_extra.oce` | `5d713249dccb74dc767b12cfa74680dbeebb3fa1f3634aae86a70b95660cf0bf` |
| `AHU-0004/mutants/change_one_stage_short.cxf.jsonld` | `faults/ahu/AHU-0004/mutants/change_one_stage_short.cxf.jsonld` | `13f40e25151d2cafb260f4edf6829f57b548395c4f240f8f7ad5af0fddcb5267` |
| `AHU-0004/mutants/change_one_stage_short.oce` | `faults/ahu/AHU-0004/mutants/change_one_stage_short.oce` | `0bbbfdb08d8a58520390d5ccddc8b23897e5950a8d4a3c064975bf6239bc3aa7` |
| `AHU-0004/mutants/count_threshold_low.cxf.jsonld` | `faults/ahu/AHU-0004/mutants/count_threshold_low.cxf.jsonld` | `1c7e782a9d97e1a1112ebf45bad28c45267a934361e330d7260221ba3fc29805` |
| `AHU-0004/mutants/count_threshold_low.oce` | `faults/ahu/AHU-0004/mutants/count_threshold_low.oce` | `e76238f20445467f481f4225a35a0fb70d8c5711e53caf47306dcbf0c15f93e2` |
| `AHU-0004/mutants/no_persistence.cxf.jsonld` | `faults/ahu/AHU-0004/mutants/no_persistence.cxf.jsonld` | `c89b66b9474e717514fac48d3540801fc54aaf304a82e4ee58468c596d25361f` |
| `AHU-0004/mutants/no_persistence.oce` | `faults/ahu/AHU-0004/mutants/no_persistence.oce` | `8d585c65b252abe09f1c0af3de4fbffae4503b5279629abf318d0fa7c6ff07ca` |
| `AHU-0004/receipt.json` | `faults/ahu/AHU-0004/receipt.json` | `e85f91452765078bc89679dd8d12e5366eac748c7145e29b7ea327ad706bfbf3` |
| `AHU-0004/vectors.json` | `faults/ahu/AHU-0004/vectors.json` | `457820ebeaf4e0ce313f2f6659fa6aecddf8abccc9001555fa06f935f096a8a0` |
| `AHU-0016/graph.cxf.jsonld` | `faults/ahu/AHU-0016/graph.cxf.jsonld` | `8a61057a4e759ab9317234735b028a6a795f963a206a284869ac11a3d98cfc16` |
| `AHU-0016/graph.oce` | `faults/ahu/AHU-0016/graph.oce` | `fc4821c3c46adbe3a29093e33dfcec508d7d6ecfa08a111b753c20ae4fc24312` |
| `AHU-0016/mutants/cooling_threshold_high.cxf.jsonld` | `faults/ahu/AHU-0016/mutants/cooling_threshold_high.cxf.jsonld` | `cfd83e776fc2aeebf2559dd22c7b64649a1d24f435a7887560d9c87159ad2038` |
| `AHU-0016/mutants/cooling_threshold_high.oce` | `faults/ahu/AHU-0016/mutants/cooling_threshold_high.oce` | `bdcb70f3e402133033233af9e2cd0e757d31438ff28efe3c5c29eace1b0585fa` |
| `AHU-0016/mutants/heating_threshold_high.cxf.jsonld` | `faults/ahu/AHU-0016/mutants/heating_threshold_high.cxf.jsonld` | `5502840a4f1b5c83410edba40a2dd8fc9853424b4779df699b0964fe969d09c2` |
| `AHU-0016/mutants/heating_threshold_high.oce` | `faults/ahu/AHU-0016/mutants/heating_threshold_high.oce` | `6a8aa0a04bf6f604bd6a9638949e0c827517e5a8fe9cdb5e369e95d74cbb5db3` |
| `AHU-0016/mutants/no_persistence.cxf.jsonld` | `faults/ahu/AHU-0016/mutants/no_persistence.cxf.jsonld` | `2a154e80bb01e530e76b785e82288a33ff785828d76b380ba494e836023e0f87` |
| `AHU-0016/mutants/no_persistence.oce` | `faults/ahu/AHU-0016/mutants/no_persistence.oce` | `d72bf3082e14a525990da5de63d3e6b7c3b4cf4255a67ef57cd671c18d960525` |
| `AHU-0016/receipt.json` | `faults/ahu/AHU-0016/receipt.json` | `d63de5bb43c6766e4c2a4c0b297c0183bb4430f219e5067183534e85609393c5` |
| `AHU-0016/vectors.json` | `faults/ahu/AHU-0016/vectors.json` | `31b183e5deefc76a68f79c8240927ad2c0200ca534f0f12dcc98855f208cd084` |
| `AHU-0022/graph.cxf.jsonld` | `faults/ahu/AHU-0022/graph.cxf.jsonld` | `1a5268774cdf388192e46c053a465d510410dcc55c1e21fde565f1b0ad035dde` |
| `HW-0011/graph.cxf.jsonld` | `faults/hw/HW-0011/graph.cxf.jsonld` | `c1f9b6c9502dd903867e85e8237584a084a22a33265d7178301aaee33c4cc462` |
| `SYS-0006/graph.cxf.jsonld` | `faults/sys/SYS-0006/graph.cxf.jsonld` | `8c23be92d8bf54135f90f6063a55603f52c0685662253c44dd2910339ea8291a` |
| `VAV-0005/graph.cxf.jsonld` | `faults/vav/VAV-0005/graph.cxf.jsonld` | `d85ecf76bb0aaffb18c13121316a2087bae9c360562d74aab212d26ad1e0734c` |
| `VFD-0004/graph.cxf.jsonld` | `faults/vfd/VFD-0004/graph.cxf.jsonld` | `bf5e8cf5b1730899c030340425d91556889745538e75d69f14e0e08fd8ef7143` |
