# Buildings library reference results

Dymola reference results of three `Buildings.Controls.OBC.Utilities.Validation` models, copied
byte for byte from `Buildings/Resources/ReferenceResults/Dymola/` of
[lbl-srg/modelica-buildings](https://github.com/lbl-srg/modelica-buildings) at the repository's
Buildings pin, commit `a131864e4c4df22ebcd52bb8da439de0087ac365`
(`third_party/modelica-buildings-cdl/README.md`). They are data read by
`tests/utilities_optimal_start_lbnl.rs`; nothing here is compiled. Each file records
`last-generated=2025-11-15` and no Dymola version.

| File | Validation model | Start, stop (s) | Git blob |
| --- | --- | --- | --- |
| `Buildings_Controls_OBC_Utilities_Validation_OptimalStartCoolingPositiveStartTime.txt` | `OptimalStartCoolingPositiveStartTime` | 34000, 864000 | `dfbaf0eeb3984bfd3ce45074352019001bcf9b19` |
| `Buildings_Controls_OBC_Utilities_Validation_OptimalStartCoolingNegativeStartTime.txt` | `OptimalStartCoolingNegativeStartTime` | -660000, 0 | `cd7ab1416c5983a49c733f4c27510b350e021b27` |
| `Buildings_Controls_OBC_Utilities_Validation_OptimalStartHeating.txt` | `OptimalStartHeating` | -172800, 604800 | `33ec157ff7f11c3142b173a54eeaf8bebcd42258` |

To verify a copy, compare `git hash-object <file>` with the blob upstream holds at the pin
(`gh api 'repos/lbl-srg/modelica-buildings/contents/<path>?ref=<pin>' -q .sha`). The three blobs
are also the same at commit `bdc6ba43168f05e0c0f1c524a303791ddc0515bc`, which the files were
first copied from, and so are the two sources of the block they check (`OptimalStart.mo`,
`BaseClasses/OptimalStartCalculation.mo`; `oce-cxf/tests/fixtures/utilities/README.md`).

The Modelica Buildings Library is distributed under a revised 3-clause BSD license; its full text
is vendored at `third_party/modelica-buildings-cdl/Buildings/legal.html`.
