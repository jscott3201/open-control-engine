# Verification and evidence

The [generated authority summary](authority-claims.md) mechanically inventories raw provenance
records only. Evidence independence and semantic coverage remain review-only, not inferred counts.

This page is for someone deciding whether to trust this engine near real equipment. It answers one
question: what has actually been proven about the Open Control Engine, and what has not.

Three questions are worth asking of any system that claims to be verified. What can tell it that it
is wrong? Is that thing independent of the system it is judging? And will it tell you which checks
it is not running? This page answers them in that order, and every count on it can be reproduced
from a clone with `find` and `grep`.

The short version first, because it is the part that matters most: four named cases have been
executed through OpenModelica 1.27.1 against pinned Buildings and MSL sources. Nand covers all four
two-input Boolean states; Toggle covers one exact stateful event schedule with initially true input,
repeated rises, and clear priority; Line covers four limit modes across five finite input regions.
Reliefs covers one seven-state exact-bit case for a composed G36 leaf. The global Tier-3 report
remains skipped; no full-sequence, arbitrary Real, general tolerance, solver, or cross-architecture
raw-byte claim follows from these cases. A fifth OpenModelica run, of upstream's Building 33
verification model over one day, is a within-a-bound comparison for one commissioning example and
none of these ([below](#commissioning-on-recorded-data-the-building-33-day)). Single runs, not
repeated, check the event timing of five event-triggered classes exactly
([below](#event-timing-against-openmodelica)) and upstream's Building 33 valve sequence on its 78
synthetic frames, exact at every engine reset. Six pilots over a sweep of solver tolerances check the
classes that hold their inputs between frames, the PID classes aside
([below](#inputs-held-between-frames-against-openmodelica)). Four more do so for the PID classes at
frame periods from 0.25 s to 900 s, with an exact reference as the third witness
([below](#the-pid-classes-against-openmodelica-and-the-reference)). Two of the event-timing runs found the engine and OpenModelica
apart where a pulse is true on two consecutive frames; the settled-value rule of issue #800
resolved both, and eight more pilots in ten runs, against the pinned Buildings classes, check that
rule ([below](#pulses-on-event-inputs-against-openmodelica)), with ten registered differences
(two more are closed: a negated sample on a `Latch`'s `clr`, resolved by issue #810, and one
superseded when the tables moved to OpenModelica 1.27.1). Three more runs
there, from negative start times, equal OpenModelica at every frame: `SampleTrigger` fires its
instants before `t = 0` as the pinned source does (issue #835, which resolved `DVG-000014`). One composite,
`Utilities.OptimalStart`, is replayed in closed loop against the Dymola results the Buildings
repository stores for three of its validation models, at 101 instants each: `optOn` exactly,
`tOpt` within 3 s and the plant's `TZon` within 5 mK. No Dymola runs here, and the comparison
sees only what those traces exercise; two of the three start at negative time and run on the
reference's own clock (issue #835) ([below](#optimalstart-against-the-buildings-dymola-reference-results)).

`CDL.Logical.Pre` is outside those executed-reference claims. The engine's fixed
[HostTick v1 profile](execution-profile.md) delays `Pre` by one HostTick transition rather than one
same-time Modelica event iteration. The profile is covered by exact engine contract tests, not
by an OpenModelica oracle, and no broader stateful conformance claim follows from it.

---

## What can tell this engine it is wrong?

The evidence layers here are all called "tests". They prove different things, and the most
visible of them proves nothing about correctness at all.

| Layer | Artifact | Count | Independent of the engine? |
| --- | --- | --- | --- |
| Tier-2 determinism goldens | `crates/oce-conformance/tests/fixtures/golden/g36_traces/` | 46 traces + 46 `.prov.json` | **No** — engine self-output, by construction |
| Tier-A source references | `tools/golden-gen/goldens/` | 411 provenance records, 409 signal goldens | Yes — CI-enforced code-dependency firewall |
| Tier-A HostTick profile references | `tools/golden-gen/goldens/G36/`, `tools/golden-gen/goldens/CDL/Logical/Pre/` | 22 signal goldens: 20 G36, 2 standalone `Pre` | Independent implementation of the engine profile; not a Modelica oracle |
| Structural oracle | `third_party/modelica-buildings-cdl/cxf/` | 45 vendored translations (44 G36 and the Building 33 sequence); 31 comparable fixtures | Yes — an independent translation of the same upstream source |
| Tier-1 per-block oracle comparisons | `crates/oce-conformance/tests/per_block_*.rs` | 16 suites; 296 CDL signal goldens: 275 existing exact plus 21 exact on qualified Linux, unchanged 1e-12 aligned band on unqualified targets; [bounded receipt](strict-bit-evidence.md) | Yes — Tier-A generator is outside the engine workspace |
| Scoped Tier-3 cross-implementation differentials | `crates/oce-conformance/tests/fixtures/open_modelica/` | 4 named cases: 2 Boolean, 1 finite Real matrix, and 1 composed G36 leaf; global report skipped | Yes — pinned OpenModelica and Buildings execution |
| Event timing against OpenModelica | `crates/oce-conformance/tests/fixtures/open_modelica/{integers_on_counter,discrete_triggered_*,reals_*_with_reset}/` | 5 classes, 2 ten-frame scenarios each, exact; an integrating ramp; one run per pilot | Yes — pinned OpenModelica and Buildings execution, one run |
| Inputs held between frames against OpenModelica | `crates/oce-conformance/tests/fixtures/open_modelica/*/held_input.*` | 6 classes, ten frames each, at 2 or 4 solver tolerances (18 runs): within 2.01e-10 or 4e-12 at the tightest; nightly | Yes — pinned OpenModelica and Buildings execution |
| The PID classes against OpenModelica and the reference | `crates/oce-conformance/tests/fixtures/open_modelica/reals_pid/` | 2 classes in 8 runs at 4 solver tolerances and up to 3 frame periods each (32 runs of the tool): engine and reference within 1e-14, OpenModelica within 2.01e-10 or 1.206e-9 of both at the tightest; nightly | Yes — pinned OpenModelica and Buildings execution, and a reference that shares no code with the engine |
| Dymola reference results, closed loop | `crates/oce-conformance/tests/fixtures/lbnl/` | 1 composite (`Utilities.OptimalStart`), 3 validation traces of 101 instants: `optOn` exact, `tOpt` within 3 s, the plant's `TZon` within 5 mK; nightly | Yes for the reference — Dymola output the Buildings repository stores, not run here; the plant is this repository's transcription |

### Tier-2 determinism goldens — they catch drift, not wrongness

Each of the 46 ASHRAE Guideline 36 fixtures carries a committed whole-sequence trace and a sidecar
provenance record. All 46 records say the same two things:

```json
{ "tier": "2",
  "source": "engine self-output (determinism snapshot); NOT a correctness oracle",
  "depends_on_oce_blocks": true }
```

That is not a caveat added by this page; it is a field in every one of the 46 files, and it is the
whole meaning of the layer. These goldens were produced by running this engine and committing what
it printed. If the engine computes a sequence wrongly and keeps computing it wrongly, all 46 pass
forever. They detect one thing well: that a code change moved a number that was not supposed to
move. Call that drift detection, and do not call it correctness.

Each record also carries a `content_sha256` binding it to the bytes of its CSV, checked per PR by
`crates/oce-cxf/tests/golden_provenance/mod.rs`. That guard is honest about its own limit in its
first paragraph: editing a CSV together with its digest passes by design. It detects drift between
two checked-in artifacts, not fabrication of both.

### Tier-A references — 431 records behind a code-dependency firewall

The reference layer is generated by `tools/golden-gen`, a crate deliberately held **off the
workspace**. The root `Cargo.toml` does not list it among the workspace members, and
`tools/golden-gen/Cargo.toml` declares an empty `[workspace]` table so the root workspace cannot
absorb it. Its entire dependency list is `libm`, `ryu`, and `serde_json` — no `oce-*` crate.

That is enforced mechanically rather than by convention.
`.github/scripts/check-golden-gen-anti-tautology.sh` runs `cargo metadata` over the generator and
fails if any package named `oce-*` appears anywhere in its dependency graph. It fails closed: a
`cargo metadata` error, or output that does not contain the `golden-gen` package itself, is a
failure rather than a pass. It runs as its own CI job and again inside `.agents/gate.sh`.

The layer contains **433 Tier-A provenance records**, every one of them recording `"tier": "A"` and
`"depends_on_oce_blocks": false` — counts verified across the tree, with zero records carrying
`true`. Of these, 411 records check source semantics and 22 check HostTick v1:

- **298 CDL records** — 296 per-signal goldens, plus two fold-time provenance-only records with no
  CSV beside them (`goldens/CDL/Types/types.prov.json`, pinning enum ordinals, and
  `goldens/CDL/Constants/constants.prov.json`).
- **135 G36 sequence signal goldens**, spanning all 46 fixtures; two of them belong to a 1/16 s
  FreezeProtection scenario that reuses that fixture.

**431 of those are signal goldens — 410 with existing exact comparisons and 21 inventoried
accepted Linux exact cases, still aligned-tolerance on unqualified platforms.** The
[per-PR native matrix](strict-bit-evidence.md#per-pr-native-matrix) re-establishes them on every
pull request: Linux x86_64/aarch64 × debug/release on native runners, two byte-identical runs per
cell, 21 signals and 161 samples per run, zero exact mismatches against Tier-A and across cells,
recomputed through `oce_api::Engine` from the PR's own checkout. No stored receipt admits or
skips anything; `receipts.json` only logs one earlier native run. The result holds only for
this pinned corpus. macOS-arm64 is not qualified; neither libm mathematical correctness nor
arbitrary-input or whole-engine exactness follows. The retained capture archives from runs
35492290613 and 37382761120 are reconstructed history, not current qualification.
The 296 CDL signals are compared by the 16
`crates/oce-conformance/tests/per_block_*.rs` suites. All but one go through a shared harness that drives each
block through the frozen facade, asserts the comparison is unmasked, and asserts
`compared_points == reference.n_rows` so a zero-row comparison cannot pass vacuously. The
exception is `per_block_utilities_assert.rs`: `CDL.Utilities.Assert` has no output connector, so it
drives a standalone Assert CXF through the same facade and compares each frame's Warning
diagnostics (count, source, message, time bits) with the golden's `warning` column, after
asserting the golden's row count, exactly. Of the other 15 suites, 12 run `ComparisonMode::Exact`
with zero tolerances (`crates/oce-conformance/tests/block_harness/mod.rs`), and four select each of their 21
libm-dependent Real goldens through the inventory: exact on the two qualified Linux targets,
`ComparisonMode::AlignedTolerance` at the unchanged 1e-12 band elsewhere:
`per_block_reals_transcendental.rs`, `per_block_reals_sources_transcendental.rs`,
`per_block_psychrometrics.rs`, and `per_block_utilities.rs` — with
`per_block_reals_sources_transcendental.rs` counted in both, because its two `CalendarTime`
cases compare exactly while its single `Sin` case is inventoried. Boolean outputs in the aligned
suites still compare by bits even in that mode (`crates/oce-conformance/src/aligned.rs:214`), so
all 296 CDL goldens are exact on qualified Linux targets, versus 275 exact and 21 aligned elsewhere.
The ten signals of `Derivative`, `LimitSlewRate` and `Ramp` (issue #1213) and the two of `PID` and
`PIDWithReset` (issue #1214) are among the 275 although the classes call the pinned `expm1`, `exp` and
`log`; a [table of their own](strict-bit-evidence.md#classes-that-hold-a-decay-in-their-state)
observes such frames in the native Linux cells against exact answers.
The 135 G36 signals are compared by 23 `*_funnel.rs` and four `*_oracle.rs` per-fixture suites in the same
directory. Their recorded comparison regimes tally exactly: 104 `Value::bit_eq` f64, 19 exact
encoded integer, 12 exact 0.0/1.0.

The semantic claim is narrower than the 431-comparison count. **409 signal goldens check CDL /
Buildings source semantics**: 388 existing exact and 21 native-matrix-qualified Linux cases (conservative
aligned-tolerance on unqualified platforms). The remaining **22 exact signals** check HostTick v1:
20 G36 signals belong to `Generic.TimeSuppression`, `CoolingOnly.Controller`, and `ReliefFanGroup`,
and two are the standalone `CDL.Logical.Pre` goldens (`execution_profile: "HostTick v1"`, with a
`diverges_from_modelica_event_iteration` note). Those references are independent of `oce-blocks`,
but their `CDL.Logical.Pre` recurrences implement HostTick v1 and are labeled as profile checks
rather than Modelica event-iteration oracles.

Three provenance fields narrow what a G36 signal golden is evidence of. A script can read all three
from every G36 record:

- **`sequence_derivation`.** The 10 signals of the three fixture-only sequences
  (`ahu_supply_air_temp_reset`, `ahu_economizer`, `vav_single_zone`) are labelled
  `fixture-local-composition`. These fixtures borrow a pattern from a G36 sequence but use
  fixture-local inputs that the G36 `.mo` files do not have. Their goldens check CDL block semantics
  over the fixture topology, and they cite only those CDL block sources. They are not answer keys
  for any G36 sequence.
- **`diverges_from_g36_intent`.** Twelve signals come from fixtures that faithfully copy pinned
  Buildings behaviour contradicting the stated G36 intent:
  - `multizone_vav_economizer_enable` and the single-damper economizer controller reference follow
    `Enable.mo`'s `Or` high-limit wiring, which enables the economizer only above the cutoff;
  - `multizone_vav_supply_temperature` follows `SupplyTemperature.mo`'s cool-down/setup mode swap.
    Its golden drives mode 1 only, so it never exercises the swapped modes: it is labelled
    because its fixture carries the swap, not because its trace shows it. Separately from the
    `.mo`, its CXF fixture writes the nested trim-and-respond parameters as literals where the
    `.mo` binds them to the outer parameters. The literals equal the outer values today.
  - every reference built on `Generic/TrimAndRespond.mo` — `trim_and_respond_have_hol_false`,
    `multizone_vav_supply_fan` (its pressure reset; `supply_fan_status` carries the note only
    because the label is per scenario) and `multizone_vav_supply_temperature` — follows the
    block's graph, not its documentation. The documentation says the setpoint is `iniSet` while
    the device is off, but `iniSet` reaches the sampled `UnitDelay` only at a `samplePeriod`
    instant. After an off window that holds no sample instant, the reset resumes from the stale
    pre-trip value once the re-armed delay elapses. The standalone golden pins both sides of
    that boundary (GitHub issue #354).

  The economizer goldens agree with the pinned `.mo`, not with Guideline 36.
- **`frame_rate_dependence`.** Three signals change with the frame step: `relief_damper_command`,
  `discharge_pressure_setpoint` and `return_fan_speed` of
  `multizone_vav_return_fan_direct_pressure`, at its 1 s frames. The generator, like the engine,
  takes the exact response of a PI to the error each frame holds until the next one
  ([inputs held between frames](execution-profile.md#inputs-held-between-frames)), so the PI itself
  adds no dependence at any frame period. What remains is the hold. In this sequence the error
  comes from a `MovingAverage`, whose output moves between frames, and the loop sees it only at
  frames. The golden checks that convention, not continuous-time `.mo` behaviour.

  The criterion is `k·dt/Ti ≥ 2` for a PI whose error comes through a block with a moving output,
  such as a `MovingAverage`, a `FirstOrderHold` or another PI. An error that moves by `d` over a
  frame is integrated as if it had stayed, which misses up to `(k/Ti)·d·dt/2`: at that ratio, the
  whole move or more. Two loops with a moving error lie below it: the damper loop of
  `cooling_only_controller` (0.1) and `multizone_vav_supply_fan` (≈0.0017). No such loop lies in
  `[0.2, 2)`.

  The labels are measured as well.
  `crates/oce-conformance/tests/g36_frame_period_independence.rs` runs every sequence with an
  integrating PI once at its golden's frames and once with each frame split, with the inputs of the
  golden's frame in every part, and compares the outputs at the golden's instants. The outputs that
  differ by more than rounding are exactly the three labelled ones, and `supply_fan_speed` of
  `multizone_vav_supply_fan`, by 3.2e-5.

  Five more signals carried the label until issue #1214: `heating_coil_command` of
  `multizone_vav_freeze_protection` and three outputs of the single-damper economizer controller
  at 60 s frames, and `return_fan_speed` of `multizone_vav_return_fan_airflow_tracking` at 1 s.
  The PI took a forward-Euler step then, which overshoots behind a limit once a frame is longer than
  `Ti·Ni`, and at 60 s two of these outputs alternated between their limits.

  `multizone_vav_freeze_protection` and `multizone_vav_freeze_protection_fine_step` run one
  fixture at 60 s frames and at 1/16 s over 330 s (5,281 rows), long enough for the 300 s stage
  timers. The fine-step scenario steps the mixed-air and supply-air temperatures so that both
  heating-coil PI controllers ramp, saturate, leave saturation and hold. The engine matches both
  bit-exactly (`crates/oce-conformance/tests/g36_freeze_protection_funnel.rs`). Separately,
  `crates/oce-conformance/tests/g36_freeze_protection_heating_coil_continuous_time.rs` solves the
  `CDL/Reals/PID.mo` PI with anti-windup in closed form. That solution is piecewise linear and
  exponential, and it is exact here because every input breakpoint lies on the frame grid. Every
  row of both goldens equals it to rounding: within 1e-14, and 1.1e-16 at most. A closed form with
  `Ti` off by 1%, `Ni` off by 5% or `yMax = 0.95` is more than 5e-3 off somewhere. A stepped
  integration converges to the closed form at first order as its step shrinks, at `k = 1` and at
  `k = 0.37`.

  The fine-step stage column must match a stage schedule derived from FreezeProtection.mo, and
  that schedule, not the golden, picks which PI each row is checked against.

  One limit: FreezeProtection.mo has `k = 1`, so these goldens cannot distinguish the
  anti-windup gain `1/(k·Ni)` from `k/Ni` or `1/Ni`. The `k ≠ 1` form is pinned by the CDL PID
  Tier-A goldens (`k = 0.37`, saturating at `yMax = 0.42`), which do separate the three forms.
  The engine matches them exactly in `crates/oce-conformance/tests/per_block_reals_dynamics.rs`
  (`reals_dynamics_blocks_match_exact_oracle`, cases `reals_pid_pi_recurrence` and
  `reals_pid_with_reset_pi_recurrence`). In `oce-blocks`, the unit test
  `saturated_step_factor_is_the_exponential_decay_for_any_gain_and_frame_period`
  (`pid_anti_windup_tests.rs`) runs the limited step at `k` = 0.1, 1 and 10 and requires the
  same factor `exp(−dt/(Ti·Ni))` at each, which the other two forms do not give.

  **What the PI goldens share with the engine.** They are compared bit for bit, so the generator
  evaluates the PI by the same published listing (`docs/design/pid-held-input-step.md`, §3, without
  a derivative term) and the same pinned `libm`, written a second time in its own workspace. A
  mistake in that listing would be in both. It is held off by the generator's own tests, which
  compare its PI with a closed form, a fine-step integration and exact answers; by the kernel's
  2,239 cases against an oracle in high-precision arithmetic
  (`tools/pid-held-input-step/`); and by OpenModelica's run of a PI through both of its limits
  ([the Building 33 day](#commissioning-on-recorded-data-the-building-33-day)). Every such golden's
  provenance says so.

  `crates/oce-conformance/tests/g36_reference_frame_rate_labels.rs` recomputes each ratio from the
  fixture's resolved PI parameters and the golden's time grid. It traces where each PI's error comes
  from and which outputs each at-threshold PI with a moving error reaches, and requires the labels
  to match exactly. A new integrating PI scenario fails that suite until someone reviews it.

`crates/oce-conformance/tests/g36_reference_provenance_labels.rs` pins the derivation and
divergence labels. It also checks each note against the vendored source or fixture it describes.

"Bit-exact" here has a precise definition, in `crates/oce-conformance/src/exact.rs`: finite Reals
compare by IEEE-754 bits, NaN compares equal to any NaN payload, and each signed infinity compares
only to itself. Integer and Boolean cells compare their encoded values exactly.

The L1 funnel band is an **additional** layer applied over 103 of the 104 Real G36 outputs, never the
primary check. The fine-step FreezeProtection heating-coil command is compared exactly and
against the continuous-time oracle, but is not routed through the band. Boolean and Integer outputs are deliberately kept off it, because the funnel is
type-blind and a band could otherwise admit a value between two discrete levels
(`crates/oce-conformance/tests/g36_funnel_band/policy.rs:17-21`).

### The structural oracle — it bounds fixture fidelity, not block behavior

Every conformance test in the workspace derives from the same 46 catalog fixture documents. The
47th CXF document, `member_list_interface.jsonld`, is a resolver contract fixture and has no
conformance trace. A structurally wrong catalog fixture therefore fails nothing — it makes the
entire suite validate the wrong sequence, consistently and permanently. Neither goldens nor oracles
can see that, because both are computed from the fixture.

The check that can is `crates/oce-cxf/tests/fixture_structural_oracle.rs`. It compares each fixture
against `modelica-json`'s independent CXF translation of the same upstream G36 class — 44 `.jsonld`
documents vendored under `third_party/modelica-buildings-cdl/cxf/`, at Buildings commit
`a131864e4c4df22ebcd52bb8da439de0087ac365` and modelica-json commit
`85721b828a6ff8d9d3c1a48ff9a59808d2fa31fb`, pinned and byte-checked by a hash manifest in both
directions. The comparison flattens the oracle's composite hierarchy, resolves every conditional
against the fixture's own parameter values on both sides, canonicalizes array instances and vector
ports, and compares instances and undirected edges — counting orientation flips separately, since
CXF §8.2 admits either endpoint as the `isConnectedTo` subject.

The verdict table is itself a committed golden
(`crates/oce-cxf/tests/fixtures/golden/structural_oracle_verdicts.txt`), and its VERDICTS line
reads:

```text
VERDICTS: EXACT=30 EXACT-XFOLD=1   EXCLUDED=15
```

So: **30 EXACT plus 1 EXACT-XFOLD over the 31 comparable fixtures.** The XFOLD case is
`multizone_vav_economizer_controller_single_damper_relief_damper_fixed_21`, where one
constant-folded subtree (`ecoHigLim`, 146 reference instances against 0 of ours) is excluded and
named in the golden. The 15 excluded fixtures are listed with reasons and are **never counted as
passes**: three are this repository's own compositions with no upstream class, and twelve are
parameter-specialized reductions of `AirEconomizerHighLimits` that are structurally unverifiable by
design.

State the limit next to the result: this compares **graph structure only**. It contains no
numerics and executes no engine code path. It bounds how faithfully the fixture corpus represents
upstream G36. It says nothing whatsoever about whether a block computes the right number.

### Tier 1 and the global Tier-3 report

This is not a footnote. It is the boundary of everything above.

When conformance report assembly succeeds, it emits five tiers. Tier 1 and Tier 3 are hard-coded as
skipped on every successful path:

- **Tier 1** — per-block "same response" against the Buildings library. Skipped with the summary
  `"per-block Buildings-oracle comparison is the per-block corpus, not a full-sequence run"`
  (`report.rs:131-136`). A per-block corpus does exist — the `per_block_*.rs` suites described
  above — but it compares against re-derived references, not against Buildings executed output, and
  it is not wired into the tier report.
- **Tier 3** — the global row remains skipped because the report cannot represent partial external
  coverage (`report.rs:138-143`). The separate Nand, Toggle, Line, and Reliefs tests do not enter the
  report.

The scoped Nand fixture retains two byte-identical raw OMC runs, one semantic And control, strict
raw-to-canonical projection, and the exact facade comparison. Toggle retains two byte-identical raw
runs, a one-token Latch control, and the same class of projection and facade checks at explicit event
instants. Both are native `linux/arm64` cases.

Line retains two repeat-identical native runs on each of `linux/arm64` and `linux/amd64`, with both
platform manifests and configs under the shared OCI index. Its canonical bytes match across the two
architectures. Four closed views drive the public facade at the emitted timestamp bits and compare
OpenModelica and engine outputs against an independent 40-cell expected-bit table. Each architecture
retains keep-first canonical output and inspection metadata. The structural sentinel executes the
explicit keep-first path again from retained raw input, compares both artifacts byte-for-byte, and
derives input-schedule mismatches at rows 2, 4, 6, and 8. This projection control is not a
facade-comparator control, and this stateless block can remain green when given internally consistent
pre-event rows. The external limit-flag change, swapped output mapping, and four arithmetic reference
mutants fail through the facade comparator at pinned rows. This proves only the fixed finite matrix;
raw cross-architecture bytes,
other Line inputs, non-finite values, signed zero, subnormals, and solver behavior remain outside it.

Reliefs also retains two repeat-identical native runs on each architecture and compares one strict
keep-last canonical table across them. The seven retained rows are the initial state followed by the
first complete five-input tuple change. The facade drives those tuples at the emitted timestamp bits
and reads only the declared `yOutDam` and `yRetDam` roots; topology checks bind those roots to the
internal Min and Max drivers. All 14 output cells are compared exactly against an independent bit
table. A parameter-only `uOutDamMax` change, swapped root mapping, a nonexistent root, keep-first
projection, and inconsistent final limits exercise separate failure or overwrite paths. The final
limit control fixes all 21 raw input tuples plus the seven selected tuples, timestamps, and source
rows before checking the overwritten outputs. This is one composed G36 leaf at one parameterization,
with no claim about other G36 classes or parameters.

Each native architecture record binds every checkout file used through native artifact publication,
including workflow, sandbox helpers, OCI metadata, wrappers, and canonicalizer tool inputs. Assembly
and final-manifest generation happen after native publication, so their scripts are bound by the
final artifact manifest rather than represented as native generator inputs.

Reliefs records one immutable generation contract in
`crates/oce-cxf/tests/open_modelica_reliefs_reference/generation-revision.json`. Its revision is the
exact checkout observed while the candidate native artifacts ran, not a reachability requirement.
During generation, each record must equal checkout `HEAD`. The candidate assembler requires both
native records to share that observation and the complete generator-input digest map, verifies the
current exact input bytes, and emits the candidate contract and manifest together. Retained
validation uses those committed bytes and does not inspect Git history. Zero, stale, unrelated, or
rehash-substituted observations still fail the fixed contract.

The Line and Reliefs workflows install Rust 1.97.1 and Python 3.13.7 for host-side artifact
processing and record compiler, Cargo, Python, and architecture identities in each native log. MSL
materialization uses `git archive` with the explicit `Modelica/package.mo -export-subst` attribute
override. For the pinned source, both the committed and materialized `Modelica/package.mo` SHA-256 values are
`c3a060fc29842aaf3b7a565b93dbe80fe29d6a769848e3b077f5101117a65191`; separate fields preserve the
boundary even though the bytes are equal. Buildings uses no local attribute override, and its
committed and materialized file hashes are also recorded separately.

All four regeneration paths disable container networking. The retained Line and Reliefs workflows
are manual only after evidence capture; normal CI validates committed evidence and does not run
Docker. These four are the only scoped Tier-3 cases. The other OpenModelica runs on this page (the
event timing of five classes, `Integers.OnCounter` among them, the held-input pilots, the pulse pilots
and the Building 33 runs) are outside that tier and are not repeated, and no Spawn or FMI external case exists. One
whole composite is compared with Dymola output, `Utilities.OptimalStart` against the Buildings
library's stored reference results, and no Dymola runs for it
([below](#optimalstart-against-the-buildings-dymola-reference-results)). These four cases cannot
make the engine-wide report pass.

The Reliefs manual workflow produces and verifies one candidate native artifact per architecture,
then runs the same two-architecture assembler used for ratification and uploads its candidate
manifest and contract. Its green status proves that those workflow outputs enter the assembler; it
does not say that the committed fixture is fresh. Admission still requires committing the emitted
contract and assembled evidence, followed by retained-graph validation. Repository Python
entrypoints disable bytecode writes so ignored `__pycache__` files cannot pollute a generation
checkout. That Python validator is POSIX-only; the equivalent Rust validator remains the
cross-platform retained-evidence check and uses handle metadata on Windows.

Regeneration assumes a trusted host account, checkout, Docker client, Git and shell tools, and
executable search path. Rust and Python artifact tools are pinned and recorded; that does not turn
the rest of the host into sandbox inputs. The recorded sandbox limits the OpenModelica container;
it does not defend against another process running as the invoking user.

### Event timing against OpenModelica

Five classes apply an event on a Boolean input: `Integers.OnCounter`, `Discrete.TriggeredSampler`,
`Discrete.TriggeredMax`, `Reals.IntegratorWithReset` and `Reals.PIDWithReset`. The
[execution profile](execution-profile.md#events-on-a-boolean-input) says none fires at frame 0
for a trigger already true and each shows its event at the frame where its condition rises (issue
#768). Every other reference for that rule (hand derivations, golden-gen, the Building 33
derivation) implements the engine's discretisation; OpenModelica does not.

**What ran.** A pilot model per class (`tools/openmodelica-event-reference/events/`) drives two
instances at 1 s frames from tables with constant segments, so each input is held as the engine
holds it: the trigger true from the initial instant, falling and rising again, and the control,
the trigger false at the initial instant and rising at frame 1. Inputs change at the trigger's
rising frames too (the sampled value, the reset value, the PI's error), so the comparison sees
which frame's inputs an event takes. OpenModelica 1.27.1 ran each pilot once, in the
digest-pinned container the other cases use, against the same Buildings and MSL commits, under
cvode at tolerance 1e-6; `canonicalize.py` keeps, at each frame instant, the last row written
within 1e-6 s of it, the values after any event there. `regenerate.sh` repeats the run; a
provenance record per class binds the pilot, the raw result and both tables by SHA-256.

**What it shows.** At all ten frames of all ten scenarios the engine, driven through the facade
with the tables' inputs, equals OpenModelica exactly
(`crates/oce-conformance/tests/open_modelica_event_triggers.rs`): every output is exact in both
tools, because the integrator's input is 0 and the PI's integral time is 1e20 s, so its output
is the proportional part plus the held or reset integral. OpenModelica fires no `when` at the
initial instant: the one row it writes at t = 0 holds the initial-equation values. A
recurrence of each class under the rule equals OpenModelica's output at every frame; the two
readings the rule replaced, an event at frame 0 and an event shown one frame late, each differ
from it in every class, and a reference rewritten under either fails the facade comparison at the
first frame it changes.

A sixth pilot integrates a nonzero, stepped input through `IntegratorWithReset` with two resets
(`open_modelica_integrator_ramp.rs`). With inputs held between frames the engine equals OpenModelica
at every one of its ten frames, on 1, 1/16, 1/32 and 1/64 s frames alike: bit for bit at the start
and at the two reset frames, where the tool assigns the value, and elsewhere within 1e-8, which is
the tool's own error at those frames. The inputs and steps are dyadic, so the engine's answers are
also the exact solution bit for bit. Before issue #1212 the engine trailed by one frame of the input
held at the last reset or at the start, because each frame credited its input to the interval before
it ([Inputs held between frames](execution-profile.md#inputs-held-between-frames)).

A seventh pilot counts, with `OnCounter`, the `Change` pulses of a signal that changes on
consecutive frames (`open_modelica_event_pulses.rs`). OpenModelica counts each change (the count
reaches 9); so does the engine since the settled-value rule of issue #800. Before it the engine
counted one per run of consecutive changes (to 6): `DVG-000002`, now resolved, keeps that count as
its evidence. **The test runs nightly, not per PR:** it is in `oce-conformance`'s `conformance`
binary, which no per-PR job runs.

### Inputs held between frames against OpenModelica

Eight classes take the input of a frame to hold until the next one and answer it exactly
([Inputs held between frames](execution-profile.md#inputs-held-between-frames)). Six of the eight
have a pilot here; `PID` and `PIDWithReset` have
[their own](#the-pid-classes-against-openmodelica-and-the-reference). It runs the pinned Buildings
class in the pinned OpenModelica 1.27.1 image on the same held inputs, over ten 1 s frames, and the
engine is compared with it at every frame (`open_modelica_held_inputs.rs`, issue #1215).

One run at one solver tolerance cannot say whose error a difference is, so each pilot runs at several.
The table gives the largest difference at any frame, in the output's own unit:

| Class | 1e-6 | 1e-8 | 1e-10 | 1e-12 | Bound at 1e-12 |
| --- | --- | --- | --- | --- | --- |
| `Derivative` | 8.6e-6 | 1.7e-7 | 2.1e-9 | 7.3e-11 | 2.01e-10 |
| `LimitSlewRate` | 8.7e-6 | 1.5e-7 | 1.8e-9 | 4.0e-11 | 2.01e-10 |
| `Ramp` | 4.6e-6 | 1.3e-7 | 2.2e-9 | 2.1e-11 | 2.01e-10 |
| `MovingAverage` | 4.8e-10 | | | 3.1e-13 | 4e-12 |
| `TimerAccumulating` | 3.0e-10 | | | 9.1e-13 | 4e-12 |
| `IntegratorWithReset` | 4.0e-10 | | | 4.8e-14 | 4e-12 |

For the first three classes the difference is the error of the solver's own steps, 5 to 73 times the
tolerance, and the bound allows 200 times. It has reached no floor at 1e-12: in uncommitted runs of
all three it goes on falling down to 1e-15.

The other three are linear between two frames, which the solver integrates without an error of its
own. What is left there is that OpenModelica sees each step of a table late, by two parts. The first
is the hysteresis of its relations, `1e-4 * tolerance * (t + 1)` s: up to 1e-9 s at 1e-6, and it falls
with the tolerance. The second is up to about 1e-12 s over these ten seconds, and no tolerance
lowers it, so these three classes end at a floor: in uncommitted runs at 1e-11 to 1e-15 they keep the
figures of 1e-12. It grows with the time. In the runs of `PIDZeroErrorPilot` the whole lateness is
7.9e-12 s at 480 s and 1.0e-10 s at 9000 s, at 1e-10 and at 1e-12 alike (`row_time` in
`reals_pid/zero_error.period-60.*.canonical.csv` and `zero_error.period-900.*.canonical.csv`). The cause of
the second part is not known. The bound of these three is set by the floor.

`passed` of `TimerAccumulating` is equal at every frame. The engine gives these answers on 1, 1/16 and
1/64 s frames alike.

Where `LimitSlewRate` and `Ramp` change from the limiting rate to the decay, inside a frame,
OpenModelica has no event: the source writes the choice as `smooth(1, noEvent(..))`, and the raw results
have no row there. The solver steps over the change, and only its tolerance bounds the error it makes.

**What the comparison can see.** The same test writes each class in textbook form under the hold and
under the mistakes a hold can make: the formula of 0.13.0, the hold one frame late, the frame's own
input over the interval before it, and a missed change of the two limiters. Each is wrong by 0.14 or
more at some frame, and by more than 0.01 at every frame the test pins for it. Moving any one
engine value by ten times the bound fails the comparison. The pilots do not reach `k` and
`y_start` of `IntegratorWithReset` away from their defaults or its `trigger` true at the first frame, a
start time other than 0, an interval long enough for a decay to end (`h/Td` is at most 2), the forms that
avoid overflow, the floor of `Derivative`'s `T`, or `enable = false`; the tests of `oce-blocks` cover
these.

A seventh run is recorded as a reference only. `BooleanToReal(SampleTrigger)` into
`IntegratorWithReset` integrates to 0 in OpenModelica, because a sample has no width. The engine
integrates it for one frame until it iterates events (issue #1166), and no test compares the two.

### The PID classes against OpenModelica and the reference

`PID` and `PIDWithReset` hold the error of a frame until the next one and take the exact response of
their equations to it. The output can leave and reach a limit several times inside one frame
(`docs/design/pid-held-input-step.md`). Four pilots in eight runs compare three witnesses
(`open_modelica_held_inputs/pid_step.rs`, issue #1216):

- **the engine**, through the facade;
- **OpenModelica 1.27.1**, which runs the pinned `PID.mo` and `PIDWithReset.mo` under cvode;
- **the reference**, `tools/pid-held-input-step/pilots.py`: exact rationals and decimal exponentials.
  It gives the expected values.

Each run drives a `PID` and a `PIDWithReset` that acts directly. The second is the mirror of the first
in all but `crossing`:

| Run | What happens | Frame periods |
| --- | --- | --- |
| `released` | the default PI held at a limit, released, driven back to it, released again | 0.25, 1, 2 s |
| `crossing` | the default PI from one limit through the band to the other. Beside it a PID with no parameter at its default, from 8 s: nine switches, a trigger true from the start, and a reset at the instant of an error step | 0.25, 1, 2 s |
| `four_switches` | a PID (`Ti = 20`, `Td = 10`, `Ni = 1`) through four switches under one error | 0.5, 8, 48 s |
| `zero_error` | the default PID with an error of 0 after a kick of its derivative term, four times | 0.25, 5, 20, 60, 900 s |

The solver knows no frame period. In the first three runs the inputs change only where every listed
period has a frame, so one table serves all of them, and at 48 s all four switches lie in one frame. In
`zero_error` each row of inputs is a frame, and every period has a run of its own.

**The engine and the reference** differ by at most 2.1e-15 at any frame of any run. The bound is 1e-14.
It holds on uneven frames too: the first three runs are repeated with frames 1 to 7 rows apart.

**OpenModelica** differs from both by the same amount in every digit shown. The table gives the largest
difference of an output at any frame, at the finest frame period of each run:

| Run | 1e-6 | 1e-8 | 1e-10 | 1e-12 | Bound at 1e-12 | Solver steps at 1e-12 |
| --- | --- | --- | --- | --- | --- | --- |
| `released` | 4.3e-6 | 4.7e-8 | 6.9e-10 | 1.1e-11 | 2.01e-10 | 700 |
| `crossing` | 1.7e-4 | 9.3e-7 | 2.5e-8 | 5.2e-10 | 1.206e-9 | 2938 |
| `four_switches` | 4.0e-5 | 2.6e-7 | 5.9e-10 | 2.6e-11 | 2.01e-10 | 887 |
| `zero_error`, 0.25 s | 2.6e-5 | 1.2e-7 | 1.0e-9 | 3.6e-11 | 2.01e-10 | 3986 |
| `zero_error`, 5 s | 7.4e-6 | 1.2e-7 | 4.5e-10 | 1.4e-11 | 2.01e-10 | 5231 |
| `zero_error`, 20 s | 9.8e-7 | 1.2e-7 | 4.0e-9 | 2.7e-11 | 2.01e-10 | 5790 |
| `zero_error`, 60 s | 9.8e-7 | 1.2e-7 | 8.0e-9 | 2.7e-11 | 2.01e-10 | 5827 |
| `zero_error`, 900 s | 9.8e-7 | 1.2e-7 | 4.9e-9 | 3.0e-11 | 2.01e-10 | 6060 |

The difference falls with every step of the tolerance and has reached no floor, so it is the solver's
error. The solver sees each step of its table late here too. At 1e-12 that is up to 1.1e-13 s in
`released`, 2.2e-13 s in `crossing`, 5.3e-13 s in `four_switches` and 1.0e-10 s at the end of `zero_error`
on 900 s frames. It moves an output by at most 1.4e-12, in `crossing`; in `zero_error` on frames of 20 s
and longer the output has settled before the next step and does not move.

A limited output hides the integrator state, so the states are compared as well. That is done between the
reference and OpenModelica only: of the engine, the outputs are compared. At 1e-12 the states differ by
3.3e-10 in `crossing` and by 7.8e-11 or less elsewhere, within the same bounds.
`reals_pid/pid_step.sweep.csv` has every pair at every frame period.

The bound of `crossing` is 6 times that of the other runs, because the output of its second controller
shows an error of the filter `k*Nd = 6` times. The filter does not make up all of the 5.2e-10, which is
at 14.25 s. The integrator of this controller runs from -6 to 8.6, cvode weighs an error by the size of
the state, and the output shows the integrator's error once: 3.3e-10 of the 5.2e-10. The other 2.0e-10 is
the filter's.

**At a switch** OpenModelica has no event. `Limiter.mo` writes its choice as `smooth(0, noEvent(..))`, and
the raw results have no row there. The solver repeats a step over the kink, shorter, until its error
passes the same test as any other. At 1e-12 the integrator state is at most 7.8e-11 off at either end of
an interval with a switch, and 3.3e-10 in `crossing`: no more than the bound that the steps have anyway.

**The error of 0 after a kick** is the case that a first version of the step got wrong: on frames of 20 s
and longer the output never left its limit. Here it has left the limit by the next frame at every period,
in both controllers, and ends at the reference's value.

**What the comparison can see.** The same test writes the controller in textbook form, once as it is and
once under each mistake. `reals_pid/pid_step.mistakes.csv` lists what each would show, at which frames,
and how far off:

| Mistake | Runs that show it | Smallest and largest distance |
| --- | --- | --- |
| the formula of 0.13.0 | all | 2.5e-3 (`released` at 0.25 s), 2.0 |
| the hold one frame late | all but `four_switches`, whose error stays the same until its last frame | 0.05, 2.0 |
| the frame's own error over the interval before it | all | 0.05, 2.0 |
| the first switch in an interval missed | all | 7.2e-4 (`released` at 0.25 s), 1.6 |
| the last switch in an interval missed | all | 7.2e-4 (`released` at 0.25 s), 1.0 |
| no anti-windup | all | 0.075, 2.0 |
| no derivative term, so no kick | all but `released`, which has none | 0.69, 2.0 |
| a trigger true at the first frame taken for a reset | `crossing` | 0.45 |
| a reset that takes `P + D` from the frame before | `crossing` | 1.4 |

Each is at least three million times the bound of its run. Moving any one engine value by ten times the
bound fails the comparison.

**Two older runs still pass.** The pilots of `PIDWithReset` with `Ti = 1e20` s
(`open_modelica_event_triggers.rs` and `open_modelica_pulse_events.rs`) check the reset with the integral
at rest. The Building 33 valve ([below](#commissioning-on-recorded-data-the-building-33-day)) equals
OpenModelica to the solver's tolerance on its 78 frames, and its day keeps its receipt. No table of
either changed.

**What these runs do not show:**

- modes P and PD, `yMax = yMin`, a NaN or infinite input, and a repeated time;
- `Ti*Ni = Td/Nd`, values so large that the step scales them, and a leave that rounding alone decides
  (`Ti*Ni` below about 1e-13 of `Td/Nd`);
- a reset target outside the limits, and a second rise of `trigger`;
- a missed frame in OpenModelica: its tables have a constant period, and only the engine runs on uneven
  frames;
- the `PID` class away from `k = 1` and `r = 1`; both classes share one step.

Tests in `oce-blocks` cover the first three points. Mode PD, equal limits and the second point are held to
the same reference there, the two resets of the third to values worked out by hand
(`reset_outside_the_limits_is_clamped_at_the_event` and
`falling_and_rising_on_consecutive_frames_resets_at_every_rise`). Each run was recorded twice on
`linux/arm64` with equal files.

### Pulses on event inputs against OpenModelica

Eight pilots in ten runs (`tools/openmodelica-event-reference/events/PulseConsumersPilot.mo`,
`SampleTriggerPilot.mo`, `SampleTriggerOffGridPilot.mo`, and from the review of GitHub #805
`InitNegatedPilot.mo` and `InitMixturesPilot.mo`, each with an off-grid copy, and
`LatchClearPilot.mo`, from its second review `MixedFallbackPilot.mo`, and from issue #810
`ClearRisePilot.mo`; `regenerate.sh ... pulses`), and three runs of issue #835 that start before
`t = 0` (`SampleTriggerNegativeStartPilot.mo`, `SampleTriggerNegativeStartShiftedPilot.mo`,
`SampleTriggerNegativeStartOffGridPilot.mo`), run the
**pinned Buildings classes**, not transcriptions, in the same container, at 1 s frames with each
input held, and `crates/oce-conformance/tests/open_modelica_pulse_events.rs` drives the engine with
the same blocks wired the same way (issue #800, design note
[Event inputs fed by one-frame pulses](design/pulse-event-inputs.md)). Every compared signal equals
OpenModelica 1.27.1 at every frame, bit for bit, except a timer within 1e-6 (OpenModelica's table
changes land about 1e-10 s after a frame that is not an instant of a sample) and a mean within
1e-12 (OpenModelica prints 16 significant digits), and ten registered known divergences (the three
runs from before `t = 0` are exact):

| Shape | Frame 0 | Agreement |
| --- | --- | --- |
| `Change(u)`, changes at 2, 3, 5, 7, 8, 9 s, into `TriggeredSampler`, `TriggeredMax`, `TriggeredMovingMean`, `IntegratorWithReset`, `PIDWithReset`, `Latch.u`, `Toggle.u`, `TimerAccumulating.reset` | no event | every frame; each consecutive change is an event |
| `Not(Change(u))`, `Or(Change(u), level)` into `OnCounter` | no event | every frame (OpenModelica 9 and 7 counts) |
| `Latch`, `Toggle` behind `Change(x)`, `x` true from the start | `y = 1` (the initial equation reads the initialisation pulse) | every frame |
| `SampleTrigger` at 1 and 2 s from an instant at t = 0 into `OnCounter`, `TriggeredSampler`, `TriggeredMax` (negative `u`), `IntegratorWithReset`, `PIDWithReset`, `TimerAccumulating.reset`, `Toggle`, `Latch` | the instant fires: a sample, `max(u, abs(u))`, a reset, a toggle | every frame |
| `TriggeredMovingMean(n = 3)` behind `SampleTrigger(1 s)` | samples twice: `initial()` and the instant | every frame (2.8333 at 1 s) |
| G36 `TrimAndRespond`'s hold latch: `Latch(u = SampleTrigger(1 s), clr = And(Not(hold), SampleTrigger(1 s)))`, hold true at 3 and 4 s | `y = 0` | every frame: latched at 3 and 4 s, where the rising edge never fired |
| `Not(SampleTrigger(1 s))` into `TriggeredSampler` | OpenModelica fires when the sample falls | `DVG-000018`: the engine never samples; OpenModelica 1.27.1 samples at every instant (1.25.1 never did) |
| `SampleTrigger(1 s, shift 0.5 s)` into `OnCounter`; `SampleTrigger(1.4 s)` into `OnCounter` | — | every frame |
| `SampleTrigger(1 s)` from an off-grid start (frames at 0.25 + k s) into `OnCounter`, `TriggeredSampler`, `Latch` | no instant, no event, `Latch` false | every frame |
| `Or(Change(u), Pre(b))` into `OnCounter` (a fallback cone) | — | `DVG-000003`: 4 against 6 counts from 8 s |
| `SampleTrigger(0.5 s)` into `OnCounter` (two instants a frame) | — | `DVG-000004`: 10 against 19 |
| `SampleTrigger(1.4 s)` into `TriggeredSampler` | — | `DVG-000005`: the frame's `u`, not the instant's, at 2, 5 and 9 s |
| `Pre(SampleTrigger(1 s))` into `OnCounter`, off-grid start | — | `DVG-000006`: 1 against 9 |
| `Not(Change(x))`, `Not(Edge(x))` with `x(0)` true and false, on and off the grid, into every consumer | `x(0) = true`: fires (count 1, a sample, a reset, `Latch` and `Toggle` true); `x(0) = false`: nothing | every frame, but two timers off the grid (`DVG-000011`: a reset between frames) |
| `Not(SampleTrigger(1 s))`, on and off the grid, into every consumer | OpenModelica fires where the start is an instant; the engine does not | `Latch` every frame; the other eight `DVG-000018`: `OnCounter` 0 against 1 to 10, and a sample, a maximum, a mean, a reset or a toggle at every instant. 1.25.1 fired only `IntegratorWithReset` and `PIDWithReset`, just after each instant (`DVG-000010`, superseded; its tables are kept). `TimerAccumulating` off the grid also reads the reset 0.25 s late, as `DVG-000011` |
| `Or`, `Xor` of `Change(x1)` (an initialisation pulse) and `SampleTrigger(1 s)`; `And(Not(Change(x1)), SampleTrigger)`; a three-leaf mixture; `Or(Not(Change(x1)), level)`; on and off the grid, into `OnCounter`, `Latch`, `Toggle` | `i -> w -> s` | every frame |
| `And(Not(Change(x1)), Not(SampleTrigger(1 s)))`, `Xor(Not(Change(x1)), SampleTrigger(1 s))`, on and off the grid, into `OnCounter`, `Latch`, `Toggle` | `i -> w -> s` | `Latch` every frame; `OnCounter` and `Toggle` `DVG-000018`: 1 throughout against a count and a flip at every instant |
| `Or(Not(Change(x1)), Pre(false))` at frame 0 (a fallback cone) | OpenModelica fires | `DVG-000007`: the engine does not (frame 0 only) |
| `Latch`, `Toggle` with `u = Not(Change(a))` and `clr = Change(a)` or `Change(b)`, and `u = Change(a)`, `clr = Not(Edge(a))` | — | every frame |
| `Latch`, `Toggle` with `u = SampleTrigger(2 s)`, `clr = Not(SampleTrigger(2 s))` | `y = 1`; OpenModelica 0 | `DVG-000018`: OpenModelica 1.27.1 0 throughout, set in the first iteration and cleared by the fall in the second. The engine gives `Latch` 1 throughout and `Toggle` 1 1 0 0 1 1 0 0 1 1, which is 1.25.1's table at every frame since issue #810: both blocks store `clr`'s previous `w` and clear on its rise. Before, the engine cleared a frame after each instant: `DVG-000008`, resolved, its engine tables and the 1.25.1 tables kept |
| `Latch`, `Toggle` with `u = Not(SampleTrigger(2 s, shift 0.5))`, `clr = Xor(SampleTrigger(2 s, shift 0.5), a)`, `a` = F,T,T,F,F,T,F,T,T,F, frames at 1.5 + k s, `a` changing inside the sample's own event (`ClearRisePilot`) | `y = 1` | `DVG-000018`: OpenModelica 1.27.1 1 0 0 1 1 0 0 0 0 1 against the engine's 1 throughout. The engine equals 1.25.1's table (1 1 0 0 0 0 0 0 0 0 before issue #810) |
| The same blocks with `a` from a held table | `y = 1` | `DVG-000018`, the same values in both tools as the row above. 1.25.1 changed its table in a time event of its own just after the sample's (3.5e-10 s after the frame at 2.5 s, growing to 1.15e-9 s at 10.5 s), so its sample saw the old level and it gave 1 0 0 0 0 0 0 0 0 0. 1.27.1 takes the change inside the sample's event, which is the engine's convention: a level read at frame `k` is in effect in the same event iteration as the frame's sample |
| `Toggle(u = SampleTrigger(1.5 s), clr = Nor(SampleTrigger(2 s), SampleTrigger(3 s)))`, an instant between frames (`MixedFallbackPilot`) | `y = 1`; OpenModelica 0 | `DVG-000013`, open: frame snapping, as `DVG-000005`, and the fall of a sample. OpenModelica 1.27.1 0 throughout against 1 1 0 1 1 1 0 0 1 0 (1.25.1: 1 1 1 0 0 0 1 1 1 0) |
| Two-input consumers with one input on a fallback cone (`Latch(u = Change(a), clr = Pre(Not(Change(a))))`, `OnCounter(trigger = Change(b), reset = Edge(Change(b)))`, `Toggle(u = Not(SampleTrigger(3 s, shift 0.5)), clr = Pre(b))`) | — | every frame for the first two (the block keeps the rising edge on both inputs); the `Toggle` `DVG-000012` at frame 1, the `Pre` a frame late, as on every engine |
| `BooleanToReal(Change(a))` as the data input of `TriggeredSampler`, `TriggeredMax`, `TriggeredMovingMean`, `IntegratorWithReset`, `PIDWithReset`, trigger `Not(Change(a))` | — | `TriggeredMax`, `TriggeredMovingMean` every frame; the others `DVG-000009` (the block keeps the rising edge, one frame after OpenModelica's second iteration) |
| `SampleTrigger` at periods 1, 1.5, 2 and 3 s from -6 s, and at phase 0.5 s (period 1 s shifted by 0.5 and -0.5, period 2 s by 0.5 and 2.5) from -5.5 s, both starts an instant; all eight from -4.25 s, an instant of none; each into `OnCounter` and `TriggeredSampler`, the held input moving an eighth of a frame after each frame | Both fire where the start is an instant, and neither where it is not | Exact in all 32 columns (issue #835 resolved `DVG-000014`). The engine before it fired no instant before `t = 0`: every count was behind by the instants before zero (period 1 s from -6 s: 0 0 0 0 0 0 1 2 3 4 against 1 to 10), and every sampler held `y_start` until the first instant at or after zero; those tables are kept |

They are the limits the owner ruled on (decision 2): a cone with a `Pre` keeps the rising edge,
several instants in one frame fire once (with a once-only warning), every event inside a frame
interval is shown at the frame with the frame's values, and, from the review of GitHub #805, a
data input carrying a converted pulse. Two entries are not such limits. `DVG-000013` is open and not
accepted, by the owner's ruling of 2026-11-28. `DVG-000018`, the fall of a sample, is an interim
difference: the tables moved from OpenModelica 1.25.1 to 1.27.1 with issue #1187, which has a sample
true in the first event iteration only, as the specification does. The engine is to do the same and
does not yet; issue #1166 builds it. Against 1.25.1's tables every pilot column was also run on
the engine before the rule: none agreed there and not after it. A pass model of the
event-iteration note (`docs/design/event-iteration.md`), independent of the engine and recorded on
the pull request of issue #1187, gives the new tables of the eight runs with a sample in a negated
or mixed cone at every frame of the 160 output columns it covers. With one instant per frame,
which is what issue #1166 builds, five of the 160 stay apart, all by frame snapping: `DVG-000004`,
`DVG-000005`, `DVG-000011`'s two and the off-grid timer of `DVG-000018`. `DVG-000014` was no limit
of the rule either, and issue #835 resolved it ([design
note](design/sample-trigger-negative-start.md)): the three runs from before `t = 0` equal
OpenModelica in all 32 columns, and the register keeps the engine tables from before the change
(`<stem>.clamped_index.engine.csv`), which a test holds to the frames where they parted. Those
runs' held input moves just after each frame, so an instant between frames samples the value the
engine reads at the next frame and frame snapping does not show in them. One thing they do not
show: a run starting just after an instant can fire at that frame in the engine and not in the
pinned source (owner ruling of 2026-12-01). The trigger's [first-frame
window](design/periodic-sample-index.md) now includes the boundary's clock unit; these runs did
not measure its trailing edge. They are documented in the [execution
profile](execution-profile.md#conformance-boundary). These are single runs on `linux/arm64`; the
engine side is checked bit for bit, the OpenModelica side by digest.

**What these runs do not show:** `PIDWithReset`'s integration and its derivative term (the
[PID runs above](#the-pid-classes-against-openmodelica-and-the-reference) compare both), other parameters, another tool or tool version, and
repeat-identical or cross-architecture runs: each pilot ran once, on `linux/arm64`, and none of
the four cases' OCI, projection-mutation or two-run checks apply. Two regenerations wrote
byte-identical raw results, tables, logs (omc's timing lines are dropped) and records; for issue
#835 two more regenerations of all thirteen runs did too.

### `Integers.Stage` with a zero hold against OpenModelica

`CDL.Integers.Stage` turns a Real between 0 and 1 into a number of stages, and `holdDuration = 0`
is an admitted value of a required parameter. Until issue #874 nothing tested it at `n` above 1,
and the block's goldens come from a re-derivation of the same equations.

**What ran.** `StagePilot.mo` (`tools/openmodelica-event-reference/events/`,
`regenerate.sh ... stage`) runs the **pinned `Stage.mo`** in the same container, at twenty 1 s
frames with `u` held: fifteen traces, each into one `Stage` at `holdDuration = 0` and one at a
hold above 0, at `n` = 1, 2 and 4. Each NaN-free trace drives every `Stage` twice, from a variable
set inside the frame's own sample event and from a held table; the two agree at every frame.
`crates/oce-conformance/tests/open_modelica_stage.rs` drives the engine through the facade with
the same parameters and inputs.

**A staging command that stops following its input.** OpenModelica confirms that these are the
source's own behaviour, and the engine equals it at every frame:

| Trace (`holdDuration = 0`) | OpenModelica and the engine |
| --- | --- |
| `n = 2`, `u` = 0, .2, .2, .6, .6, then 0 but for one frame | 0 1 1 2, then 2 to the end: **the top stage is never left** |
| `u = 0.8` from the start, `n` = 1, 2 and 4; and `n = 2` with `u` moving afterwards | `pre_y_start` at every frame: **a start above `h` never stages** |
| `n = 4`, `pre_y_start = 2`, `u` = .5, -.1, .5, 1, 1, 1, 1, .3, … | 2 at every frame |
| `n = 2`, `pre_y_start = 1`, `u` = 0, -.1, .6, .6, .2, 1, … | 1, then 0 to the end: **0 is never left** |
| `n = 1`, `u` = 0, .5, 1, -.1, .5, 0, 1, -.1, … | 0, then 1 to the end |

The `when` fires on a rising edge of `time >= pre(tNext) and (checkUpper or not checkLower)`.
With a zero hold the first operand is always true, and at the top stage, at 0, or from a start
above `h` the second is true for good, so no edge follows. The same traces with a hold of 2 to
5 s follow `u` in both tools (the hold makes `time >= pre(tNext)` fall and rise). OpenModelica
also warns at the initial instant that `y = pre_y_start = 0` violates the output's declared
`min = 1`. The block's rustdoc, its vocabulary note (`oce catalog`) and
`crates/oce-blocks/src/integers_stage_tests.rs` say and pin the same.

**The load warns** (issue #879). A model with a `Stage` at `holdDuration = 0` loads with the
warning `stage-zero-hold`, one for each such instance, its subject the instance and its message
the latches above; CDL admits the value, so the load is not refused. The test above holds every
run to it: each run at a zero hold loads with exactly that warning, each run at a positive hold
with none, and the outputs are the ones in the tables. The vocabulary note's text cannot cite the
code (it is two bytes under its 400-byte bound, and its ruled sentences stay whole), so its
`evidence` does (`warns: stage-zero-hold`), and `oce-vocab`'s `engine_agreement.rs` holds both the
citation and the note's pitfall to the warning. The authoring layer reports the warning as advice,
a warning finding that refuses nothing (its decision 14 as amended, issue #879). At `n = 1` both thresholds
are 0 at either stage, so the first change is the last (`one_stage`: 0, then 1 to the end), and the
warning covers it too. Both `+0.0` and `-0.0` warn. Positive holds do not warn because the
clock is unknown at load. At any frame time `t` where adding a positive hold leaves `t`
unchanged, HostTick refuses the whole frame with `ModelTimeUnrepresentable`, even on
startup or an idle frame (see the [execution profile](execution-profile.md#integersstage)).

**Where the engine differed: `DVG-000015`, resolved, and the NaN run.** On 5 of the 30 runs the
engine before issue #874's build did not equal OpenModelica. Since that build it equals
OpenModelica on the first four, and differs on the NaN run alone:

| Run | OpenModelica, and the engine since issue #874 | Engine before issue #874 | Register |
| --- | --- | --- | --- |
| `n = 4`, hold 0, `u` = 0, .3, .5, .6, .8, .9, 1, 1, .9, .8, .6, .5, .3, 0, 0, 0, .3, .6, .9, 1 | 0 2 2 3 4, then 4 to the end | 0 2 2 2 2 2 2 2 2 2 2 2 2 1, then 1 to the end | `DVG-000015`, resolved |
| `n = 2`, hold 0, `u` = 0, .2, .6, .2, .6, .2, .6, .6, .2, .2, 0, .6, 0, .6, … | 0 1 2, then 2 | 0 1 1 1 2, then 2 | `DVG-000015`, resolved |
| the same `u`, hold 1 s (the frame period) | 0 1 2 1 2 1 2 2 1 1 1 2 1 2, then 2: follows `u` | 0 1 1 1 2, then 2: **stopped at the top stage** | `DVG-000015`, resolved |
| `n = 2`, hold 2 s, `u` inside the hysteresis band of 0.5 after an event (.495, .495, .6, .6, .495) | … 1 1 1 2 2 1 … | … 1 1 1 1 2 2 … (frames 5 and 7) | `DVG-000015`, resolved |

| Run | OpenModelica | Engine | Register |
| --- | --- | --- | --- |
| `n = 2`, hold 0, `u` = 0, NaN, .8, .8, 1, … | 0 0 2, then 2 | 0 at every frame | outside any entry (issues #363, #653) |

The first four had one cause. A Modelica tool iterates an event until no discrete variable
changes: after the `when` fires it evaluates `checkUpper`, `checkLower` and
`time >= pre(tNext)` again with the new thresholds and `tNext`, so the condition can fall inside
the event and rise at a later frame. The engine evaluated the block once a frame and kept the
firing evaluation's condition and checks, so **once an event had fired**, a `holdDuration` up to
the frame period behaved like 0, at a zero hold the engine could stop at its first event, and a
sample in a hysteresis band right after an event was read from the other side of the band.
Since issue #874 the block stores the checks and the condition its equations settle to in a
firing frame, computed once more against the new thresholds and `tNext`: two evaluations are
the fixed point, so there is no loop, and the schedule is still evaluated once
([execution profile](execution-profile.md#integersstage); design note
[`Stage` stores its settled state](design/stage-settled-state.md)). The test carries the pinned
equations as a recurrence: iterated to a fixed point it equals OpenModelica and the engine at
every frame of the 28 NaN-free runs; evaluated once a frame it equals the engine's table from
before the change. The fifth is the tool's own: what a relation answers for NaN is not the
language's, the engine's IEEE comparisons are all false and fire to 0, and OpenModelica's run
stays put and then stages.

The engine's outputs are kept in `stage.engine.csv` beside OpenModelica's (the test writes it
under `OCE_BLESS_STAGE=1`), and the test holds the NaN run to exactly its frames.
**`DVG-000015` is resolved** (issue #874): the register keeps the engine table from before the
change, `stage.single_evaluation.engine.csv`, beside OpenModelica's as its evidence, bound by
digest, and the test checks that the kept table still differs from OpenModelica at exactly the
entry's frames while the engine now equals it there. By the owner's rulings of 2026-12-02 the
evidence landed alone (GitHub #878), the divergence was registered open in a change of its own
(GitHub #887), and the fix followed its design note (GitHub #881). The NaN run is pinned by the
same test and is outside any entry (issues #363 and #653), and the load-time warning for
`holdDuration = 0`, `stage-zero-hold`, came with issue #879.

**What this run does not show:** a hold that is not a whole number of frames (the next
subsection, registered as `DVG-000016`), `h` other than the default `0.02 / n`,
`n` above 4, another tool or tool version, or another architecture: one pilot, run on
`linux/arm64`; two regenerations wrote byte-identical files. The test is in `oce-conformance`'s
`conformance` binary, which runs nightly, not per PR. The next subsection runs holds off the
frame grid, `h` at both bounds and `n = 8`.

### `Integers.Stage` with a hold off the frame grid against OpenModelica

Every hold of the run above is a whole number of frames. The
[design note for the `Stage` fix](design/stage-settled-state.md) (section 2.3) says what happens
otherwise from a model of the equations, and the owner ruled on 2026-12-02 (issue #874) that a
hold that is not a multiple of the frame period is accepted as frame sampling, on the argument
that the engine's effective hold is the authored one rounded up to the frame grid, so `y` never
changes faster than authored. This run puts the tool under that argument, and the owner revised
the accepted limit on it the same day (below). It landed as evidence only (GitHub #888), before
the `Stage` fix; the fix (issue #874) re-blessed the engine's two tables, and the expiry rule of
issue #883 re-blessed the 0.1 s table again. The figures below are today's engine's, with the
earlier engines' beside them where they moved. **The 17 runs on 1 s frames that differ are
registered as `DVG-000016`**, an accepted and documented limit (GitHub #893; the owner's ruling
below). **No run on 0.1 s frames differs:** the six that did under the exact expiry comparison,
by clock arithmetic alone, were `DVG-000017`, resolved by issue #883's build (below).

**What ran.** Two pilots in the same container (`regenerate.sh ... stage-off-grid`,
`simulate_stage_off_grid.mos`), the pinned `Stage.mo` in each:

- `StageOffGridPilot.mo`: thirty 1 s frames, 25 runs. Holds of 0.3, 0.5, 1.5 and 2.5 s on a trace
  that crosses the stage 2 threshold, sits in its hysteresis band and reaches and leaves the top
  stage (`cross`, `n = 2`), a ramp (`ramp`, `n = 4`), a long stay at the top stage
  (`top_stage`) and `n = 8` (`eight`); the note's counterexample (`n = 2`, hold 0.3 s,
  `u` = 0, 0.6, 0.2, 0.6) and its late expiry (hold 2.5 s, `u` = 0.6, 0.6, 0.6, 0.2); `h` at
  both validated bounds, `0.001 / n` and `0.5 / n`, at holds of 0.5 and 1.5 s; and a start below
  `-h` (`pre_y_start = 1`, `u` = -0.1, 0.3, 0.6) at `holdDuration = 0`, 1.5 s and, as a control
  on the grid, 2 s.
- `StageTenthFramePilot.mo`: two hundred 0.1 s frames, 9 runs: holds of one, three and ten
  frames on a trace that changes stage every frame (`cycle`, `n = 8`), one that alternates
  across 0.5 (`alternate`) and one at the top stage (`top_stage`).

**How the input is held.** `u` changes at a frame instant and is constant until the next. As
above, each trace drives every `Stage` twice, from a variable set inside the frame's own sample
event and from a held table. The two agree at every frame of all 34 runs but at five cells of the
0.1 s pilot: `alternate` at frames 8 to 11 and `top_stage` at frame 78, at a hold of one frame.
There the holds end at a running sum of 0.1, which rounds to just before `k / 10`
(0.7999999999999999 s against 0.8 s), so the table-driven copy ends its hold on the value from
before the table's change. OpenModelica 1.27.1 takes the two instants as written; 1.25.1 found the
end of the hold after the change. The test pins the five cells with both values, and the engine is
compared with the sample-driven copy. Between frames
OpenModelica goes on evaluating `time >= pre(tNext)` on the held value and fires the `when`
wherever the hold ends. The runs keep the protected `tNext` of each sample-driven instance, which
changes exactly when the `when` fires, and `canonicalize.py` writes every firing with its instant
to `<stem>.firings.csv` (666 and 790 firings) beside the frame projection. OpenModelica finds
the end of a hold between frames a little late (under 4e-8 s at 1 s frames and up to 7.3e-8 s at
0.1 s frames, where the lateness adds up over 66 consecutive firings), always inside the 1e-6 s
window the projection takes as the frame; a hold that ends on a frame instant fires inside the
frame's own event or just after it, on the frame's new `u`.

`crates/oce-conformance/tests/open_modelica_stage_off_grid.rs` drives the engine through the
facade with the same parameters and inputs and compares at frames. The
engine's outputs are in `stage_off_grid.engine.csv` and `stage_tenth_frame.engine.csv`
(`OCE_BLESS_STAGE_OFF_GRID=1` rewrites them). At 0.1 s frames the engine is run on three clocks,
because the frame instant differs in the last place between them: the table's `k / 10`,
`k * 0.1`, and 0.1 added `k` times.

**Frame for frame.** The engine equals OpenModelica on 11 of the 34 runs, on the table's clock
at 0.1 s frames (on `k * 0.1` `alternate` at 1 s differs at 11 frames; on 0.1 added `k` times
the three 1 s runs differ at 173, 77 and 31). Before issue #874's build it equalled it on 5:
every run at half a frame differed, at 9 to 23 frames, and the runs at 0.3 s at 6 to 23, where
they now differ at 2 to 9 (`counterexample` at more frames than before, 9 against 6).

| Run (1 s frames) | Hold 0.3 s | 0.5 s | 1.5 s | 2.5 s |
| --- | --- | --- | --- | --- |
| `cross`, `n = 2` | differs at 5, 10, 19, 23, 25 | **equal** | 3, 16, 18-19, 24-25 | 3-5, 14, 17-20, 22-23 |
| `ramp`, `n = 4` | 13, 24, 27, 29 | **equal** | 3, 23-24, 27 | 3-5, 8, 13-14, 16-18, 24-29 |
| `top_stage`, `n = 2` | 11, 27 | **equal** | 27 | 12, 20, 23, 27 |
| `eight`, `n = 8` | 21, 26 | **equal** | 2-4, 8, 14-16, 20-22, 26-28 | 3-9, 12, 20-27 |
| `counterexample`, `n = 2` | 2, 5, 8, 10, 18, 21, 24, 26, 28 | | | |
| `late_expiry`, `n = 2` | | | | 3-4, 6-7, 9, 18-20, 22, 25 |
| `h_low`, `h = 0.0005` | | **equal** | 7, 14, 16, 22, 24, 28 | |
| `h_high`, `h = 0.25` | | **equal** | 4, 19-20, 24 | |

| Run (1 s frames) | Hold 0 | 1.5 s | 2 s |
| --- | --- | --- | --- |
| `start_low`, `pre_y_start = 1` | **equal** | 2, 4, 8, 10, 15-16, 18, 24, 29 | **equal** |

| Run (0.1 s frames, the table's clock) | Hold 0.1 s | 0.3 s | 1 s |
| --- | --- | --- | --- |
| `cycle`, `n = 8` | differs at 25 frames, 3 to 199 | 81 frames, 87 to 194 | **equal** |
| `alternate`, `n = 2` | 20 frames, 3 to 197 | 56 frames, 87 to 194 | **equal** |
| `top_stage`, `n = 2` | frame 169 | frame 170 | **equal** |

**What OpenModelica confirms of the note's models.**

- *The expiry is seen late.* On `late_expiry` OpenModelica fires at 2.5 s on the 0.6 it holds
  (`y = 2` at frame 3) and starts the next hold there; the engine fires at frame 3 on 0.2
  (`y = 1`) and counts its next hold from 3 s.
- *The tool fires again every hold while the condition stays true, and its hold drifts against
  the frames.* On `top_stage` at 0.3 s it fires 32 times between 1 s and 10.3 s on the same held
  sample, `y = 2` each time, and the hold's phase against the 1 s frames takes every tenth of a
  second in ten firings. When `u` leaves the top stage at 11 s the answer comes at 11.2 s.
- *The counterexample, exactly.* OpenModelica fires at 1, 1.3, 1.6, 1.9 and 2.2 s and gives
  0 2 2 2: frame 2, `u = 0.2`, falls inside a hold. The engine gives 0 2 1 2, as the note
  predicts: it sees the expiry at 1.3 s at the 2 s frame, on 0.2.
- *The fourth zero-hold latch.* From a start below `-h` at `holdDuration = 0` the output is
  `pre_y_start` at every frame and OpenModelica never fires; the engine equals it. With a hold
  of 1.5 or 2 s the same trace stages in both.

**What separates the two.** `open_modelica_stage_hold_claim.rs` carries `Stage.mo` as a
recurrence. In continuous time with `u` held between frames, on exact tenths of a second, with
the frame's `u` taken before a hold that ends at the same instant, and iterated to a fixed
point, it gives OpenModelica's output at every frame of all 34 runs and fires at each of
OpenModelica's instants and at no other. Iterated to a fixed point at each frame alone (the rule
the engine applies since issue #874) it gives the engine's output on every run and clock, which
the test asserts directly; evaluated once at each frame it gives the engine before that build.
The model decides `time >= pre(tNext)` by the engine's [expiry rule](execution-profile.md#dwell-expiry)
where it stands for the engine and exactly where it stands for the tool; on the exact grid the two
agree. Two things separate the engine from OpenModelica:

1. *The two holds have different lengths.* Each engine hold runs to the first frame at or after
   the expiry, less the tolerance; OpenModelica's is exact. Both fire again whenever a hold ends with the
   condition true, whether or not `y` changes (at the top stage it does not), so the two firing
   sequences have different periods and their phases walk against each other: the engine is
   ahead in some places and behind in others.
2. *The expiry is seen late*, on a newer sample (above).

Both are a hold off the frame grid. Until issue #883's build there was a third, *clock
arithmetic* (below): every hold of the 0.1 s pilot is a whole number of frames, and it was all
that separated that pilot. Settled at each frame on an exact clock (time in tenths of a second),
the equations give OpenModelica's output on every run whose hold is a whole number of frames,
and the engine now gives it on the `f64` clocks too; the same equations under the exact
comparison give, on every run and clock, the engine table from before that build, so on the six
0.1 s runs that differed the `f64` clock was the whole cause. At 1 s frames the exact clock gives
the engine's output on every run, so each of the 17 1 s runs that differ does so by its hold
alone.

Before issue #874's build a fourth cause governed the engine wherever the hold was at most the
frame period: *the single evaluation* of `DVG-000015`, now resolved (0.3 and 0.5 s at 1 s frames,
where the engine changed `y` at most four times in thirty frames, 0.1 s at 0.1 s frames, and one
change of `h_low` at 1.5 s). The engine then differed from the settled equations on 15 of the 34
runs.

**The engine keeps its own hold.** On every run and clock the engine never fires, and so never
changes `y`, sooner than `holdDuration`, less the expiry tolerance, after its own last firing,
and not before the first hold has run. The 2,023 changes of `y` are read from the engine's own
tables and checked with the block's own comparison, restated in the test; the 2,760 firings (a
firing need not change `y`) are those of the settled equations, which equal the engine's output
on every run and clock, so for them it holds by construction (`tNext = t_fire + holdDuration`,
and the rule's tolerance). OpenModelica's firings are a hold apart too. Under the exact
comparison there were 1,823 changes and 2,570 firings (a hold that waited a frame is fewer
holds), and the engine before issue #874's build, which compared exactly, kept the hold exactly,
with 661 changes and 931 firings. This is the property that protects equipment, and it holds to
within the tolerance: on these runs the earliest firing is one unit in the last place
(3.6e-15 s, at a time between 16 and 32 s) before its `tNext`, on accumulated time.

**The engine is not always the later of the two.** Each engine change of `y` is set beside
OpenModelica's output. Of the 289 changes on the 1 s runs (142 before issue #874's build: 87
met, 17 trailed, 26 led and 12 crossed):

| Beside OpenModelica | Changes | Longest |
| --- | --- | --- |
| it reaches the same stage in the same frame interval | 206 | |
| it is there already: the engine trails | 23 | there for 4.5 s at a 2.5 s hold, 2.5 s at 1.5 s; 0 s at 0.3 s, where it came back at the frame instant |
| it is elsewhere and follows while the engine is still there: the engine leads | 44 | 1.5 s later at a 2.5 s hold, 1.0 s at 1.5 s, 0.2 s at 0.3 s |
| it is elsewhere and does not follow before the engine leaves, or before the run ends | 4 | |
| it moved in that frame interval, to another stage | 12 | 3 followed, up to 2.0 s later; 9 not |

| Run | Trails (frame: seconds OpenModelica has been there) | Leads (frame: seconds until it follows) | Other |
| --- | --- | --- | --- |
| `cross` 0.3 s | 24: 0 | 5: 0.1, 10: 0.2, 19: 0.2, 23: 0.2, 25: 0.2 | |
| `ramp` 0.3 s | | 13: 0.1, 24: 0.2, 27: 0.2 | not followed at 29, the last frame |
| `counterexample` 0.3 s | 3: 0, 9: 0, 22: 0, 25: 0, 27: 0 | 2: 0.2, 5: 0.1, 8: 0.2, 10: 0.2, 18: 0.2, 21: 0.2, 24: 0.1, 26: 0.2, 28: 0.2 | |
| `top_stage` 0.3 s | | 11: 0.2, 27: 0.2 | |
| `eight` 0.3 s | | 21: 0.2, 26: 0.2 | |
| `cross` 1.5 s | 4: 1.0, 17: 1.0, 26: 2.5 | | |
| `cross` 2.5 s | 6: 3.5, 15: 1.0, 21: 4.5, 24: 2.0 | | crossed at 3 |
| `ramp` 1.5 s | 4: 1.0 | | crossed at 23 |
| `ramp` 2.5 s | 6: 1.0, 9: 1.0, 15: 2.0 | 18: 0.5 | crossed at 3, 24 |
| `late_expiry` 2.5 s | | 6: 1.5, 9: 1.0, 22: 1.0, 25: 0.5 | crossed at 3, followed 2.0 s later |
| `top_stage` 1.5 s | | 27: 0.5 | |
| `top_stage` 2.5 s | 21: 1.0, 24: 1.0 | 12: 0.5, 27: 1.0 | |
| `h_low` 1.5 s | 29: 1.5 | 7: 1.0, 16: 0.5, 22: 1.0, 24: 0.5 | crossed at 14, followed 1.0 s later |
| `h_high` 1.5 s | | 4: 1.0 | |
| `eight` 1.5 s | | 4: 0.5, 16: 0.5, 22: 0.5, 28: 0.5 | crossed at 2, 8 (followed 1.0 s later), 14, 20, 26 |
| `eight` 2.5 s | | 9: 1.0, 12: 0.5, 27: 0.5 | crossed at 3; not followed at 6, 21, 24 |
| `start_low` 1.5 s | 17: 2.5, 19: 1.0, 25: 1.0 | 2: 1.0, 4: 0.5, 10: 0.5 | |

On the eight runs not listed every engine change meets OpenModelica's (the six at a hold of half
a frame, and `start_low` at 0 and 2 s). A trail of 0 s at 0.3 s is OpenModelica leaving the stage
between the two frames and coming back at the frame instant itself.
`top_stage` at 1.5 s is the plain lead: `u` leaves the top stage at 27 s; the engine, whose
last firing was at 25 s, goes to 1 at frame 27; OpenModelica, which fired
again at 26 s without changing `y`, goes to 1 at 27.5 s. `h_low` at 1.5 s waits at frame 4 in
both, armed, for `u` to leave the band (OpenModelica's hold ended at 3.5 s); the engine before
issue #874's build moved there by the single evaluation.

These times are **observed, not bounds**. Where OpenModelica follows the engine to a stage it
does so less than `holdDuration` later on every 1 s run. The other direction is not bounded by
the hold: OpenModelica has been at the stage the engine arrives at for up to 4.5 s at a 2.5 s
hold, and at holds above the frame period the two outputs differ for up to eight frames in a row
(`eight` at 2.5 s), because
after one differing firing the two are different firing sequences on different samples, not one
sequence displaced.

**Owner ruling (2026-12-02, issue #874), revised on this evidence, and reworded with the expiry
rule (2026-12-04, issue #883).** The accepted limit reads:
"The engine never changes stage sooner than `holdDuration`, less the expiry tolerance, after its own last change (the tolerance is at most `1e-9 * holdDuration` plus four units in the last place of the larger of the frame time and `tNext`, beside the rounding of `tNext` itself; `docs/design/dwell-expiry-tolerance.md`). Against a Modelica tool, a hold that is not a multiple of the frame period gives a different firing sequence; no bound on how far apart the two are is claimed, and the measured maxima (lead 1.5 s, trail 4.5 s, 8 differing frames at a 2.5 s hold on 1 s frames) are observations. A hold that is a multiple of the frame period is the documented way to follow the tool, at any frame period whose instants the host supplies to within a unit in the last place."
(The text the owner adopted said "of the frame time"; "the larger of the frame time and `tNext`"
is the design note's correction after the ruling.)
In this run's terms: the longest lead is 1.5 s (`late_expiry` at 2.5 s, frame 6, where
OpenModelica had not moved in that frame interval); the longest OpenModelica took to follow at
all is 2.0 s, after a crossing (the same run, frame 3). Of the 23 trails 4 are longer than the
hold, 1 equals it and 18 are shorter; the longest is 4.5 s. The measured maxima are the fixed
engine's as well as the earlier engine's.

**`DVG-000016`, open, an accepted and documented limit** (GitHub #893). The 17 runs on 1 s frames
that differ, every one at a hold of 0.3, 1.5 or 2.5 s, are registered under this ruling, after
the `Stage` fix re-blessed the two off-grid engine tables, so the evidence shows frame sampling
alone. By the owner's ruling it is an entry of its own, not the `DVG-000005` kind: there the
count of samples agrees, here firing counts differ widely. Its disposition quotes the limit
above, and it binds the engine's and OpenModelica's tables of both pilots by digest, the 0.1 s
pair as the control on the frame grid. `open_modelica_stage_off_grid.rs` names the entry on each
of the 17 runs at their exact frames, and fails if an open entry compared there has no rows, if
a row names an entry that is not open there, if a run under the entry has a hold on the frame
grid, or if a bound table's digest moves. No run at 0.1 s frames differs; the six that did were
`DVG-000017` (below).

**By hold.** These figures were first computed on the settled recurrence, as a model of the
engine after the fix (GitHub #888). The engine now equals that recurrence on every run and
clock, and they did not move. On the 1 s pilot, by hold:

| Hold | Changes | Meets | Trails (longest) | Leads (longest) | Not followed | Crossed | Longest run of differing frames |
| --- | --- | --- | --- | --- | --- | --- | --- |
| 0.3 s | 82 | 54 | 6 (0 s: OpenModelica came back at that instant) | 21 (0.2 s) | 1 | 0 | 1 |
| 0.5 s | 90 | 90 | 0 | 0 | 0 | 0 | 0 |
| 1.5 s | 70 | 42 | 8 (2.5 s) | 13 (1.0 s) | 0 | 7 | 3 |
| 2.5 s | 37 | 10 | 9 (4.5 s) | 10 (1.5 s) | 3 | 5 | 8 |

At a hold of half a frame the engine equals OpenModelica at every frame; at 0.3 s it differs at
single frames (between 2 and 9 of 30); at 1.5 and 2.5 s it gives what it gave before the fix, but
for `h_low` at 1.5 s. At 0.1 s frames it changes `y` at every one of the 199 frames of `cycle`
from the first at a hold of one frame, as OpenModelica does; under the exact comparison it
changed at 174, and the engine before the fix at 29.

**0.1 s frames and the expiry comparison (issue #883).** A hold of three frames ends at
`t + 0.3`, which in `f64` is past the third frame's instant for some `t`. OpenModelica finds the
instant within 1e-6 s and fires at the named frame every time (65 of 65 holds on `cycle` at
0.3 s, 18 of 18 at 1 s). So does the engine, on all three clocks, since it decides the expiry by
the [expiry rule](execution-profile.md#dwell-expiry): all 27 columns of the 0.1 s engine table
(nine runs, three clocks) equal OpenModelica's at every frame, and every one of the engine's 578
changes of `y` on each clock meets OpenModelica's
(`at_tenth_second_frames_the_engine_equals_openmodelica_on_every_clock`).

Under the exact comparison `t >= tNext` the engine waited one more frame wherever the hold's end
landed past its frame. That engine's table is kept
(`stage_tenth_frame.exact_expiry.engine.csv`), and these are its figures:

| `cycle`, the holds of the engine under the exact comparison | Table clock (`k / 10`) | `k * 0.1` | 0.1 added `k` times |
| --- | --- | --- | --- |
| hold 0.3 s: at the named frame / one frame longer | 49 / 12 | 48 / 13 | 22 / 32 |
| hold 1 s | 18 / 0 | 18 / 0 | 6 / 11 |
| frame pairs with `t(k) + 0.3 > t(k + 3)`, of 197 | 41 | 39 | 123 |
| frame pairs with `t(k) + 1 > t(k + 10)`, of 190 | 0 | 5 | 121 |

The last two rows are properties of the clocks and hold today as well: the engine now fires at
the named frame at each of those pairs. On the table's clock the first late hold of the kept
table is at frame 87 and every later frame of the run is shifted by it, which is why `cycle` and
`alternate` differed from frame 87 on. There the engine was the late one, by one frame, and on an
input that moves every frame that sent the two outputs through different stages for many frames
(24 in a row on `cycle` at 0.3 s on the table's clock, 87 on `k * 0.1`): of its changes over the
nine runs 452, 413 and 440 met OpenModelica's on the three clocks, and 41, 93 and 95 did not
(before issue #874's build 142, 89 and 60 met and 40, 93 and 95 did not). At a hold of one frame
OpenModelica fires 199 times, at every frame from the first; that engine differed from it at 25
frames of `cycle` from frame 3 on, where a one-frame hold ends an ulp past the next frame on the
table's clock.

**`DVG-000017`, resolved** (issue #883; registered open and not accepted by GitHub #894). The
six runs that differed on the table's clock were not `DVG-000016`: every hold is a whole number
of frames, and on an exact clock the engine's rule gives OpenModelica's output on all nine. By
the owner's ruling of 2026-12-02 on issue #883 they were registered as `DVG-000017`, "an open
entry that is **not** an accepted limit (the `DVG-000013` kind)", for that issue to decide, and
the owner's rulings of 2026-12-04 decided it: the exact comparison is retired for the dwell-time
classes, and the entry is resolved. On `cycle` the first hold to end past its frame starts at
frame 2 at a one-frame hold (`0.2 + 0.1 = 0.30000000000000004`, one ulp past 0.3) and at frame 84
at a three-frame hold (`8.4 + 0.3 = 8.700000000000001`, one ulp past 8.7), where OpenModelica
fires 1.6e-8 s after the frame (in 1.27.1 as in 1.25.1); every hold of the kept table that ends
past its frame on the six runs does so by one ulp, far inside the tolerance. The entry binds the
kept engine table and OpenModelica's 0.1 s table by digest.
`the_resolved_entry_keeps_the_table_of_the_exact_expiry` holds the kept table to the frames where
it parted from the tool (25, 81, 20, 56, 1 and 1 of 200) and today's table to OpenModelica's on
every run, and `open_modelica_stage_hold_claim.rs` holds the pinned equations under the exact
comparison to the kept table on every run and clock. A run that differs can still be pinned in
`open_modelica_stage_off_grid.rs` only under an open entry.

**What this run does not show:** a bound on how far the engine trails
OpenModelica or on how long the two outputs differ (the figures above are what these traces
gave), a varying frame period, an input that moves between frames, a frame clock away from 0
(the pilots run from 0 to 30 s and to 20 s; `oce-blocks`' `dwell_frame_clock_tests.rs` runs the
block, with no tool beside it, from 1e6 s and UNIX epoch time), another tool or tool version, or
another architecture: two pilots, each run on
`linux/arm64`; two regenerations wrote byte-identical files. OpenModelica finds a hold's end
later with every firing in a row, and faster than linearly (8.0e-9 s late at the 20th of the 66
firings of `cycle` at a hold of three 0.1 s frames, 2.8e-8 s at the 40th, 7.3e-8 s at the last);
at a hold of one frame it takes all 199 inside the frames' own events. All of it is inside the
projection's 1e-6 s window, and how many more firings in a row would leave the window was not
measured. The tests are in `oce-conformance`'s `conformance` binary, which runs nightly, not per
PR.

### Commissioning on recorded data: the Building 33 day

The commissioning verifier (OBC §12; [design note](design/commissioning.md)) has one worked
example on recorded data: OBC §12.6's cooling-coil valve sequence against one day of LBNL
Building 33's trends (issue #755). Its receipt is a golden
(`crates/leverage/oce-verify/tests/fixtures/commissioning/building33/receipts/day.receipt.json`),
and `oce verify --commission` prints it byte for byte.

**What ran.** The sequence is a `CoolingCoilValve` **authored from the vendored model, not
vendored**: upstream's modelica-json translation does not load (issue #760), so by the owner's
ruling the example runs from a transcription of the vendored `.mo`, written in the oce text form
and emitted with `oce emit`. **The verdict is about that transcription, not about upstream's
translation.** The trends are the six vendored files, read in place. The spec is the design
note's worked spec unchanged: the window 0 to 86,400 s from 2018-06-07 00:00 PDT, the funnel
built around the engine series, no parameter edit. Of its tolerances, `atolx` 1 s and `rtoly`
0.01 are §12.6's (Fig. 12.12's caption: 1 s in time, 1 % in y); `atoly` 0, `rtolx` 0 and the 5 s
comparison grid are the design note's choices, 5 s being the trend interval.

| Output | Status | Compared | Masked | Uncovered | Worst exceedance | First exceedance | Time outside the band |
| --- | --- | --- | --- | --- | --- | --- | --- |
| `yCooVal` | **fail** | 17,281 | 0 | 0 | 0.020876090816691617 at 65,965 s | 61,770 s | 4,085 s (817 instants, 61,770 to 67,755 s) |

The band is 1 s wide and 0.01 high everywhere (`half_width` 1.0, `half_height` 0.01): 1 % of the
engine series' range, which spans 0 to 1 on this day. Outside 61,770 to 67,755 s, about 17:09 to
18:49 local time, the trended valve is inside the band at every instant. The receipt's `frames`
block (`executed` 2, `substituted` 75,566, `refused` 15) counts the whole replay, every frame the
trend files hold to 493,800 s, not the compared day; the 15 refused frames lie at 485,400 to
493,800 s, after the supply-air trend ends. Its `model` field names upstream's example model, as
the spec writes it; only its `content_id` identifies the transcription that ran.

**What the figures rest on.** Four checks, each from outside the authored file
([fixture README](../crates/leverage/oce-verify/tests/fixtures/commissioning/building33/README.md)):

- *Structure*: every parameter value, connector (type, unit, quantity, display unit, bounds),
  block class, modifier and the 21 connections of the emitted CXF and the loaded engine equal
  what a script read from the `.mo` with its own parser.
- *Behaviour*: over 78 synthetic frames that take every branch the valve signal can show (PI
  active, its upper saturation under the supply-air high limit and its lower saturation with the
  anti-windup acting, the line clamped below, the outdoor-air and fan-feedback hysteresis, the
  fan status, each reset, and a one-frame disable whose re-enable, on the next frame, is a second
  `Change` event and a second reset), the engine's valve signal equals a derivation written from the `.mo`
  and the vendored CDL block sources: bit for bit where no integral reaches the valve, and elsewhere
  within 2.3e-16 of the integral's exact answer to the held error, worked out in 60-digit arithmetic.
  One modifier cannot show in the valve signal for any input, the line's upper clamp
  (`limitAbove`), because the PI's output never exceeds `yMax = 1`, the line's `f2`; only the
  structural check sees it. Eleven mutants of the transcription (a swapped connection, a wrong
  gain, a dropped limit, a lower PI limit below zero, reverse acting, …) are each caught by the
  derivation; the day's receipt alone catches five, because on this day the high limit never
  cuts the signal and the enable is on throughout.
- *The continuous model*: OpenModelica 1.27.1, in the digest-pinned container the other
  OpenModelica cases use, simulated upstream's own `ControlsVerification_CoolingCoilValve`,
  unmodified at the pin, over the same day (cvode, tolerance 1e-6, trends interpolated linearly).
  The engine's signal stays within **0.0034** of it at every 5 s instant (largest at 67,335 s),
  well inside the band. This is one run on one architecture (`linux/arm64`), compared within a
  bound, and none of the exact-bit, repeat-identical or two-architecture properties of the four
  cases above is claimed for it.
- *The continuous model at the resets* (issue #787): the same container ran upstream's
  `CoolingCoilValve` on the 78 synthetic frames, each frame's inputs held. It reinitialises the
  integrator at all nine changes of the enable, **and so does the engine**; at those the engine
  equals it to 1e-12, as it does wherever the enable is off or the line cuts the PI (32 frames).
  The engine before issue #768 was 0.09, 0.045, 0.018 and 0.018 away at the four re-enables. The
  ninth, 382 s, is a re-enable one frame after a disable: `Change` is true at both frames, and
  under the settled-value rule of issue #800 each is an event (`DVG-000001`, resolved). At the
  other frames the valve carries the PI's integral, and **the engine equals OpenModelica to the
  solver's tolerance**, 2.1e-6 at most (187 s, where the PI leaves its upper limit inside a step).
  Until issue #1214 the engine credited each frame's error to the interval before it and took one
  explicit step: it was one frame of integral action behind, 0.009, after each re-enable, and
  0.0277 away at 187 s. Run on the same held inputs at 1, 1/16 and 1/64 s frames, the engine now
  gives the same signal to 1e-12: the number of frames the inputs are held over does not matter.
- *The envelope*: the run's curves, `errors.csv` included, are the funnel port's on the run's two
  series, bit for bit. The port prints byte for byte what the pinned `pyfunnel==2.1.1` printed on
  x86_64 Linux for the Building 33 day of the funnel differential (decision 13). That recorded
  case is this day as the engine ran it before issue #1214: the same trend, and an engine series
  at most 7.4e-5 from today's (69,830 s).

**What OBC shows for the same example.** OBC §12.6's text says only that the computed and the trended signals
"show good agreement, which is also demonstrated by verifying the time series with the funnel
software", under the same tolerances. Its Fig. 12.12, as we read the published SVG
(`funnel_valve_control.svg`, read 2026-11-22), plots the error over about 0 to 315,700 s: it is
zero everywhere except about
62,000 to 68,000 s on the first day, where it reaches about 0.02 (read from the plotted path; the
axis tops out at 0.02). Our verdict differs from OBC's prose, not from OBC's figure. Run over
OBC's whole window, 0 to 315,710 s (upstream's `StopTime`), the same spec gives the same worst
instant and 4,120 s outside the band, 35 s more than the first day alone. And OpenModelica's run of
upstream's own model, put through the same funnel against the same trend, leaves the band from
the same first instant, 61,770 s, to 67,755 s (834 instants, worst 0.0234 at 67,335 s). We
attribute the `fail` to the recorded controller's departure from the CDL sequence that afternoon,
which §12.6 puts down to the ALC controller's discrete time step and its proprietary anti-windup,
and not to the transcription. The basis: the transcription is at most 0.0034 from OpenModelica's
run of upstream's model, which cannot account for an excess of 0.02 beyond a band 0.01 high, and
that OpenModelica run fails over the same stretch. No tolerance was tuned; with the trend as the
funnel's reference instead, the day fails too (worst 0.0210 at 65,965 s).

**What an honest reader may conclude:**

- the transcribed `CoolingCoilValve`, run by this engine, reproduces upstream's model as
  OpenModelica runs it within 0.0034 over this day, and takes every branch its valve signal can
  show as the `.mo` and the CDL sources say, with each frame's inputs held until the next one: on
  the 78 frames OpenModelica's run of upstream's model agrees to its own solver's tolerance, and at
  each reset to 1e-12, a re-enable one frame after a disable included (issue #800);
- under OBC §12.6's own tolerances, LBNL Building 33's recorded valve signal on 2018-06-07 leaves
  the funnel for about 68 minutes of the late afternoon, by at most 0.021, and is inside it the
  rest of the day, which is what OBC's Fig. 12.12 shows as we read the published SVG.

**What they may not conclude:**

- anything about upstream's modelica-json translation, which does not load;
- anything about another building, another day, another controller or another sequence: this is
  recorded data from one air handler on one day;
- that the tolerances are right for commissioning in general: 1 s and 1 % are §12.6's choice for
  this example, and a band 1 % high is tight for a signal a controller computes with a different
  integrator;
- that the fan feedback hysteresis is checked on this data. `uFanFee` declares no unit, so by the
  owner's ruling the mapping gives it none on either side and the raw percent (60.9 to 72.5)
  reaches a port whose thresholds are 0.05 and 0.15, where upstream's model scales it by 0.01
  first. The hysteresis is on either way here; on a feedback between 0.15 % and 15 % the two
  would disagree;
- that the outdoor-air cut-off is checked on this data. Upstream converts its 2 degF hysteresis
  delta as an absolute temperature (`TOutDelta` 256.48 K), so the cut-off's lower threshold is
  26.67 K and, once on, it never turns off; the transcription keeps upstream's value. The day's
  outdoor air (48.89 to 65.68 degF) starts above the 50 degF cut-off and never falls below 48 degF,
  so the enable is on all day under upstream's delta and under a corrected one alike, and a test
  finds every figure the same with the corrected threshold;
- that the indicator was exercised: `cooValSta.uFanSta` masked nothing, because the fan was
  enabled all day (the eligible-only ruling in #745 therefore leaves this run unchanged).

**What CI executes.** The day runs in the leverage lane with no slow-test override: about 0.8 s
and a 36 MB peak for one run of the library in a debug build, about 0.7 s and 36 MB for the
`oce` binary, and 0.1 s and 33 MB for a release `oce`, which prints the same receipt bytes. The
replay runs every frame the trend files hold, 75,583 frames to 493,800 s, and compares only the
window's instants; over OBC's whole window, 0 to 315,710 s, the debug binary takes 1.2 s and
44 MB. In a parallel run of both crates' suites (debug), a test that runs the day once takes
0.7 to 1.2 s, and the longest, five mutants of a day each, about 6 s, against the `ci` profile's
60 s slow-test mark. No CI job runs Python, Docker, pyfunnel or
OpenModelica: the derivations, the capture and the OpenModelica run are scripts checked in beside
their outputs, and the tests read the outputs.

### OptimalStart against the Buildings Dymola reference results

`Buildings.Controls.OBC.Utilities.OptimalStart`, a composite of 9 to 71 leaves with one nested
`OptimalStartCalculation` for each of heating and cooling it is configured to compute, is the one
composite compared with the output of an external simulator (GitHub #832, issue #836). The
Buildings repository stores Dymola results for its validation models; three are copied byte for
byte at the repository's Buildings pin (`crates/oce-conformance/tests/fixtures/lbnl/`), and
`crates/oce-conformance/tests/utilities_optimal_start_lbnl.rs` replays them.

**What ran.** The heating-only and cooling-only specializations
(`crates/oce-cxf/tests/fixtures/utilities/`, whose README says how they were made and how they
differ from the pinned sources) run on 1 s frames in closed loop with a transcription of each
validation model's zone plant: an integrator room, a PI-driven heating or cooling load, an
outdoor sine and the occupancy schedule. Three traces, `OptimalStartCoolingPositiveStartTime`
(9.6 days), `OptimalStartCoolingNegativeStartTime` (7.6 days) and `OptimalStartHeating` (9 days),
are each compared at their 101 recorded instants:

| Signal | Band | Largest measured difference (positive cooling, negative cooling, heating) |
| --- | --- | --- |
| `optOn` | exact | 0 |
| `tOpt` | 3 s | 1.23 s, 1.22 s, 2.37 s |
| the plant's `TZon` | 5 mK | 1.49 mK, 1.68 mK, 3.41 mK |

The `tOpt` band comes from the frame: the time the calculation measures to reach the setpoint,
and the instant `optOn` switches the plant, are each known to 1 s. `tOpt` changes once a day, at
04:00, when the time to occupancy reaches `tOptMax`; the test checks that the engine's moves at
no other frame. One reference sample falls on that instant (sample 76 of the negative-start
trace) and holds the value before the update, as Dymola records an event; there, and only there,
the engine's value at the frame before the instant is accepted too, within the same band, and
each trace pins how many such samples it has.

**What it does not show:**

- **Negative start times beyond these two.** The negative-start cooling and the heating models
  start at `-660000 s` and `-172800 s` and are replayed there, on the reference's own clock:
  `tOpt`, `optOn` and `TZon` match at 101 of 101 instants each, where before issue #835 the
  engine's `SampleTrigger` fired no midnight before `t = 0` and `tOpt` matched at 37 and 67
  (measured in issue #835, not re-measured since).
  Both starts are whole 1 s frames with a midnight trigger of `shift = 0`; no other start, and
  no trigger phase before zero, is compared here (the `SampleTrigger` runs above are).
- **Every parameter.** Only the 101 recorded instants are compared, 6,600 to 8,300 s apart, and
  the traces never reach some of the margins the parameters set. Multiplying `uHigh` by 4,
  `thrOptOn` by 20 or the constant `tReaMin` by 10, shortening `truHol`'s hold from 11 h to 1 h,
  or moving `hysOpt.uLow` from -60 to -1 leaves every output and plant state of every frame of
  all three traces bit-identical, and doubling `temSloDef` does on the heating trace, so no
  comparison of these traces can see them. Moving the midnight trigger `samTri` by an hour
  (`shift` 3600 s) or raising `reqStaUp.t` from 0 to 1 K passes the comparison as well. Doubling
  `temSloDef` is caught on both cooling traces, a PI `Ti` three times larger in the plant on all
  three and a heating room that starts 1 K warmer on its trace, the last two by `TZon` alone.
- **101 independent `tOpt` values.** `tOpt` holds one value from one 04:00 update to the next,
  so each trace's 101 `tOpt` comparisons test 8 to 10 independent values: 10 on the
  positive-start cooling trace, 8 on the negative-start one, 10 on the heating trace, each the
  initial 0 or one day's update.
- **Dymola itself.** No Dymola runs here: the files are Dymola's output as the Buildings
  repository stores it (`last-generated=2025-11-15`, no tool version recorded). The plant is
  this repository's transcription of the validation models', not Buildings code; its `TZon`
  matching Dymola's within 3.41 mK is the check on it.
- **The fixtures' origin.** They are a flattening written outside this repository, checked
  against the pinned `OptimalStart.mo` and `OptimalStartCalculation.mo` by block set, nets,
  parameter values, conditional components and declared attributes; no modelica-json translation
  of the class is compared.
- **The other specializations.** `optimal_start_heating_cooling.jsonld` and
  `optimal_start_none.jsonld` are imported and pinned as ModelGraph snapshots but not replayed,
  though the Buildings repository has reference results for both of their validation models,
  which start at `t = 0`.

**What CI executes.** The import and its snapshots (`oce-cxf`'s `resolve_utilities_optimal_start`)
run per PR in the `crate-tests` job. The replay is in `oce-conformance`'s `conformance` binary,
which no per-PR job runs: it runs nightly in `release-gate.yml` and in `bash .agents/gate.sh
full`, about 10 s a trace in a debug build.

---

## Is the thing that judges it independent of it?

The answer differs by layer.

**Tier-2: no, and it never claimed to be.** The reference *is* prior engine output. Its provenance
records say so in a field a script can read.

**Tier-A: yes at the code level, mechanically enforced, with one honest caveat.** The firewall
guarantees the generator cannot import the implementation under test, so a Tier-A golden can never
be a replay of `oce-blocks`. What the firewall cannot guarantee is *derivational* independence.
`tools/golden-gen/src/main.rs:9-11` states the caveat itself: some exact oracles share a pinned math
kernel or restate the same documented recurrence the engine uses. Where that is true, a Tier-A pass
is evidence about plumbing and transcription of a shared formula — not an independent check that the
formula is right. A mechanical shared-kernel detector is filed as follow-up work and does not exist
today, so treat the boundary between "independently derived" and "independently transcribed" as
un-audited per class.

**The structural oracle: yes.**
`modelica-json` is an LBL tool, not one of ours, translating upstream `.mo` sources this project did
not author, at a pinned commit whose bytes are gated. It is also the narrowest claim: structure
only, over 31 of 46 fixtures.

**The scoped OpenModelica cases: yes at execution and source boundaries.** A digest-pinned image
executes the pinned Buildings `Nand`, `Toggle`, `Line`, and G36 `Reliefs` classes with inputs supplied
by MSL sources. The wrappers contain no expected output. Each comparison remains a discrepancy
detector rather than an oracle verdict: analytical evidence comes first in adjudication, and a
mismatch cannot change a golden, tolerance, or report status. Their scope is four Boolean pairs for
Nand, one event schedule for Toggle, one finite four-mode/five-region matrix for Line, and one
seven-state exact-bit case for the composed Reliefs leaf.

One more thing an evaluator should weigh: independence of the oracle does not make the *comparison*
independent of when it runs. See the next section.

---

## Will it tell you which checks it is not running?

Yes, and it does so in the place where it is hardest to ignore — the end of every gate run.

### The gate prints what it does not cover

`.agents/gate.sh` finishes by printing a literal block headed `NOT COVERED BY THIS SCRIPT — a green
run here does not prove these pass`. Four of its entries are:

- **The cross-architecture determinism matrix**: per PR, and again nightly, four native cells,
  x86_64 on `ubuntu-latest` and aarch64 on `ubuntu-24.04-arm`, each in debug and release codegen,
  with a fan-in that compares across architectures and debug against release. One machine cannot
  reproduce it; CI is the only place it runs. In its `determinism` and `full` modes the script
  does run the subset under release codegen on the local host: one cell of the four, and no
  comparison.
- **The strict-bit raw-output matrix** over four native cells on every PR (both architectures,
  debug and release), two captures each, and its
  eight-capture comparison. Local synthetic controls and macOS observations are not native Linux
  evidence.
- **`cargo deny check advisories`.** It needs network access and a writable advisory database, so it
  runs in `advisories.yml` and in the release gate's cargo-deny job instead.
- **That these commands still match `pr-gate.yml`.** Nothing verifies that mechanically. An attempt was
  made and withdrawn; the comment on the `gate` job of the dormant `.github/workflows/ci.yml`
  records why — every design either compared argv strings, which `RUSTFLAGS=--cap-lints=allow`
  leaves byte-identical while neutering clippy, or reimplemented enough of `if:` / `needs:` / matrix
  semantics to become its own untested gate. CI does *execute* the script, but only after a merge:
  `gate (full)` in the release gate, nightly on the `development` tip and on release PRs. No per-PR
  job runs it, so before a merge the author's own run is the only one; the script says outright that
  the CI run is coverage, not parity.

The block also names the blob round trip's aarch64 leg, the macOS and Windows cells, the firmware
images on their targets, the golden-gen hygiene job and the five crate suites that only CI runs per
PR. The script holds the whole list.

Every run but a `full` one adds further lines: it did not run the workspace test suite or the
doctests, because the per-PR gate does not run them either, and a `docs`, `leverage` or `light`
run ran nothing under release codegen. The report also names which row of the
[lane-matched local proof](ci-and-the-gate.md#the-local-proof) the run was.

### The CI split, read in the dangerous direction

CI is dev-light and release-heavy. The per-PR gate into `development` runs the state-determinism
subset for **`oce-api`, `oce-blocks`, and `oce-expr`** — the `determinism-matrix` job
and the corresponding steps inside the gate script, in four native cells (x86_64 on
`ubuntu-latest`, aarch64 on `ubuntu-24.04-arm`, each in debug and release codegen). The cells emit
populated portable and target-bound engine-state vectors. The `determinism-compare` fan-in requires
the portable bytes to match across architectures and the
target-bound bytes to differ, and both to match across debug and release codegen within an
architecture. Each architecture then parses the other's target-bound snapshot and
requires `restore_state` to return the target-domain refusal.

The release-codegen cells of that matrix and the debug-against-release comparisons are per-PR
evidence again (issue #556). From issue #502 they ran only after the merge, because a release
cell took 11 to 18 minutes; once the integration tests of `oce-api`, `oce-author`, `oce-cxf` and
`oce-conformance` were built as a few binaries each (GitHub #546, #551, #553, #554) a release
cell took about three minutes and they came back. The nightly release gate runs the same four
cells again. The strict-bit matrix is separate and has run under release codegen on every pull
request throughout, in two of its four cells.

Separately, the scoped **`oce-conformance` strict-bit subset runs per-PR**: `strict_bits` and the
four affected per-block suite binaries, in four native Linux cells (x86_64 and aarch64, debug and
release), two independent
process captures per cell and a fail-closed eight-capture comparison. That [per-PR native matrix](strict-bit-evidence.md)
covers the 21 formerly banded Real cases; Linux exact comparison is not a macOS qualification.

The remainder of `oce-conformance` still follows release/full-gate coverage. The complete set of
431 reference comparisons — 410 existing exact plus 21 exact on qualified Linux, unchanged 1e-12
aligned elsewhere — runs in the full local gate and release workflow (nightly against
`development`, release PRs, pushes to `main`, and manual dispatch; not on each merge since
issue #545). The whole suites of `oce-graph`,
`oce-validate`, `oce-model`, `oce-cxf` and `oce-store` also run per PR, on x86_64 in debug codegen
(`crate-tests`). They include two `oce-cxf` input-hygiene audits: fixture port order and the
structural oracle, with the vendored-tree and Tier-2 digest guards. The leverage lane runs the
suites of the leverage crates. **A change outside these named subsets can show every check green
without running its own tests.** A green PR is not evidence that the rest of a changed crate passed.

One more disclosure worth knowing before you read a PR's checks: `CI OK` is the single status
that summarizes the per-PR gate. Confirm it reported, not merely that nothing is red.

Full detail is in [CI and the gate](ci-and-the-gate.md).

### Coverage, stated as a fraction rather than a claim

Per-block Tier-A goldens cover **132 of the 133 CDL classes** in the registry. The registry pins 136
entries — 133 CDL classes plus 3 reserved internal lowering classes
(`crates/oce-blocks/src/registry/manifest_tests.rs:21`) — and the golden tree contains exactly 132
distinct CDL block `class_path` values, once the two non-block fold-time records are set aside.

The one without a per-block oracle, and why:

| Class | Status |
| --- | --- |
| `CDL.Logical.Sources.Constant` | indirect G36-sequence evidence only |

Two of the covered classes carry a narrower golden than an output-port source check:

| Class | What its golden pins |
| --- | --- |
| `CDL.Logical.Pre` | the HostTick v1 one-transition projection (first tick emits `pre_u_start`, later ticks the previous input); no Modelica event-iteration oracle |
| `CDL.Utilities.Assert` | a `warning` observation column (one Warning record per evaluation with `u` false) compared against completed-frame diagnostics; it has no output port |

"Indirect G36-sequence evidence" means the class is exercised inside sequences whose outputs are
oracle-compared, so a gross error would likely surface — but nothing pins that class's behavior in
isolation against Modelica semantics.
Which classes exist and what "supported" means for sequences is in
[CDL coverage](cdl-coverage.md).

---

## What this adds up to

If you are evaluating this engine, the defensible summary is:

- Determinism is **tested**, on two architectures, per PR, against committed goldens, in debug
  and release codegen, with debug compared against release.
- Agreement with CDL / Buildings **source semantics** is bounded by 409 oracle comparisons: 388
  existing exact plus 21 exact on qualified Linux and at the unchanged 1e-12 aligned band on
  unqualified targets. The [retained strict-bit evidence](strict-bit-evidence.md) applies only to
  the pinned corpus/toolchain. References behind the code-dependency firewall cover 132 of 133
  classes; the scoped strict-bit subset runs per-PR, while the remainder needs the release/full gate.
- HostTick v1 agreement is checked separately by 22 exact signals: 20 G36 signals across the
  three `Pre`-dependent fixtures and two standalone `CDL.Logical.Pre` goldens. Those are profile checks, not Modelica event-iteration evidence.
- Fixture fidelity is bounded structurally against an independent LBL translation of upstream
  sources, per PR, for 31 of 46 fixtures.
- Agreement with an **executed Buildings implementation** is bounded for one exhaustive
  `CDL.Logical.Nand` Boolean case, one stateful `CDL.Logical.Toggle` schedule, one finite
  `CDL.Reals.Line` matrix, and one composed G36 Reliefs leaf. Global Tier 3 remains skipped.
- Agreement with **Dymola's stored results** is bounded for one composite,
  `Utilities.OptimalStart`, in closed loop on three validation models at 101 instants each
  (`optOn` exact, `tOpt` within 3 s, the plant's `TZon` within 5 mK), nightly; two of the three
  start at negative time and run on the reference's own clock (issue #835).

The gate will tell you which broader checks it skipped. The scoped OMC artifacts do not change those
disclosures.

See also: [Testing standard](../TESTING.md) for the bar every change is held to, and
[CI and the gate](ci-and-the-gate.md) for what runs when.
