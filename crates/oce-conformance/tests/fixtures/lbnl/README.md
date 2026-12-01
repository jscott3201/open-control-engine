# Buildings library reference results

Dymola reference results of three `Buildings.Controls.OBC.Utilities.Validation` models, copied
byte for byte from `Buildings/Resources/ReferenceResults/Dymola/` of
[lbl-srg/modelica-buildings](https://github.com/lbl-srg/modelica-buildings) at commit
`bdc6ba43168f05e0c0f1c524a303791ddc0515bc`. They are data read by
`tests/utilities_optimal_start_lbnl.rs`; nothing here is compiled.

| File | Validation model | Start, stop (s) |
| --- | --- | --- |
| `Buildings_Controls_OBC_Utilities_Validation_OptimalStartCoolingPositiveStartTime.txt` | `OptimalStartCoolingPositiveStartTime` | 34000, 864000 |
| `Buildings_Controls_OBC_Utilities_Validation_OptimalStartCoolingNegativeStartTime.txt` | `OptimalStartCoolingNegativeStartTime` | -660000, 0 |
| `Buildings_Controls_OBC_Utilities_Validation_OptimalStartHeating.txt` | `OptimalStartHeating` | -172800, 604800 |

The Modelica Buildings Library is distributed under a revised 3-clause BSD license; its full text
is vendored at `third_party/modelica-buildings-cdl/Buildings/legal.html`.
