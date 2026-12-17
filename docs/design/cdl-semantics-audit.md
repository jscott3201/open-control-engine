# Engine divergences from the CDL specification

**Proposal for review, [#1142](https://github.com/jscott3201/open-control-engine/issues/1142);
related [#347](https://github.com/jscott3201/open-control-engine/issues/347).** Inventory at
`development` `492bc2f0` (the 0.12.0 sync). The owner's rulings of 2026-12-17 on #1142 set the
scope: CDL-legal constructs load and run with CDL's synchronous meaning; every documented
divergence is removed or recorded with the reason a sampled host cannot avoid it; time stays `f64`
seconds unless only integer ticks can remove a divergence; a document may declare its own
enumeration; `TrueHoldWithReset` leaves the CDL namespace. This note proposes; it changes no code,
golden or published claim.

## 1. Method and limits

| Read | What |
| --- | --- |
| Public specification | The OBC CDL chapter (§7) and CXF chapter (§8) as published at obc.lbl.gov on 2026-12-17, and their source `specification/source/cdl.rst` in `lbl-srg/obc` at `1e7d48c6` (2026-11-19). The two agree on every clause cited here. The source adds a `start` attribute to the four predefined types and says it is under review by the Standard's committee; this note does not act on it. Section numbers are OBC's. |
| Not read | The text of ANSI/ASHRAE Standard 231-2026. The project has read its table of contents only ([CDL coverage](../cdl-coverage.md#the-standard-this-page-measures-against)); nothing here is a claim about the Standard. Quotations from the OBC text are paraphrased. |
| Elementary blocks | The vendored Buildings sources (pin `a131864`) of `Pre`, `MovingAverage`, `LimitSlewRate`, `Derivative`, `Ramp` and `G36.Types.HeatingCoil`; the vendored modelica-json translation of `HeatingCoil` and `CXF-Core.jsonld`. |
| Engine docs | [Execution profile](../execution-profile.md) (every rule and all 17 `DVG-` entries of `crates/oce-conformance/tests/fixtures/known_divergence/register.json`), [CDL coverage](../cdl-coverage.md), [CXF composite subset](../cxf-composite-subset.md), [CXF round trip](../cxf-round-trip.md), [host responsibilities](../host-responsibilities.md). |
| Engine code | `oce-graph`: `topo.rs`, `tick.rs`, `events.rs`, `blob/encode.rs`, `blob/decode.rs`. `oce-blocks`: the `Block` trait, `dynamics.rs`, `reals_integrator.rs`, `pid.rs`, `reals_moving_average.rs`, `reals_filters.rs`, `reals_ramp.rs`, `discrete*.rs`, `logical_timing.rs`. `oce-model`: `enumerations.rs`, `types.rs`. `oce-cxf`: `resolve/specialize.rs`, `resolve/value_types.rs`, `export.rs`. `oce-expr`: the crate header. |
| Corpus | The 47 G36 fixture documents under `crates/oce-cxf/tests/fixtures/g36/` and the 688 documents of `open-control-library` at `d660aa3`, scanned by class name. |

Not done: a fresh equation-by-equation audit of all 133 elementary classes (the per-class goldens
and OpenModelica pilots own that), any run of code or of OpenModelica, and any CXF dialect question
that is not an execution or load-acceptance divergence (§6 lists those it found, for #1137 and
#1138).

**The reading this note applies.** A host frame is a sampling instant. Between frames the host's
inputs are held at their last value (zero-order hold, the convention of a sampled controller and
of the OpenModelica pilots, which hold inputs from table rows). The engine's job is CDL's exact
response to that held input, reported at frames. A divergence is **Tier 2** only when that reading
itself forces it; anything else the engine computes differently is **Tier 1**.

## 2. The divergence table

Sizes: S (a few days), M (a PR of a week or two), L (several PRs), XL (a milestone stream).

### Tier 1: ours to fix

| Id | OBC | CDL says (paraphrased) | Engine does | Where | Resolution | Size |
| --- | --- | --- | --- | --- | --- | --- |
| `BLK-ATOMIC` (#347) | §7.16 | Only the graph from inputs to the outputs that *directly* depend on them must be acyclic. | Fires each block whole; feedback from one output into an input that output does not depend on is refused as `block-algebraic-loop` (12 classes under given parameters, among them P-mode `PIDWithReset`). | `topo.rs` `block_order_kahn`; [coverage](../cdl-coverage.md#atomic-block-firing-refuses-some-cdl-legal-feedback) | Per-output firing groups, only where the block order fails (§3). | M |
| `FT-EXTRA` | §7.16, §7.6 | `MovingAverage` (`u = der(mu)`) and `LimitSlewRate` with `enable = true` (`der(y) = …`) have no direct feedthrough. | Declares `u → y` feedthrough for both, so CDL-legal feedback through them is refused as `algebraic-loop`, and their output reads the frame's own input. | `reals_moving_average.rs`, `reals_filters.rs` (`feeds_through`) | Drop the feedthrough with the held-input scheme of `INPUT-HOLD`. `Ramp`, `Derivative` and the PID family feed through upstream too and are correct. | M |
| `INPUT-HOLD` | §7.6, §7.2 | Same response as the elementary block for the same inputs and state; integrating blocks are continuous-time. | Credits each frame's input to the interval *before* it (`update_state` adds `u(k)·(t(k) − t(k−1))`; `MovingAverage` says so in its header). Under held inputs `IntegratorWithReset` and the PID I-term trail a continuous integrator by one frame of input after the start and after each reset, and differ at uneven steps; `MovingAverage`'s window is shifted one frame. | `dynamics.rs`, `reals_integrator.rs`, `pid.rs`, `reals_moving_average.rs`; [profile](../execution-profile.md#events-on-a-boolean-input) | One held-input convention for every continuous-time class: integrate `u(k)` over `[t(k), t(k+1)]` (store it, apply it at the next frame), exact closed form where one exists (integrators, linear filters); see `CT-STEP` for the rest. State layout changes (AGENTS.md rules 9 and 10). | L |
| `EVT-ITERATE` (`DVG-000003`, `006`, `007`, `009`, `012`) | §7.16, §7.2; `Pre.mo` | Computation at an instant takes no time; `Pre` delays by one *event iteration*, which continues until `u = pre(u)`, so after the instant `y = u`. | `Pre` delays a whole frame; a cone holding a `Pre`, a data cone carrying a converted pulse, or a two-input consumer with a fallen-back input keeps the rising edge; a non-convergent `Pre` loop is accepted and alternates each frame with no diagnostic. The appended `w`/`s` inputs and cone classification approximate the iteration only for stateless cones. | `tick.rs`, `events.rs`; [profile](../execution-profile.md#cdllogicalpre), [boundary](../execution-profile.md#conformance-boundary) | Bounded fixed-point iteration of discrete state at each frame instant (`Pre` settles in the frame; the settled-value rule's fallbacks and hidden inputs retire). Non-convergence within the bound is a typed frame refusal, as a Modelica tool stops. Owner question 2. | XL |
| `EVT-SNAP` (`DVG-000004`, `005`, `013` second cause, `016`) | §7.16; `sample`, `when time >= …` in the block sources | Time events happen at their own instants. | Every model-internal time event inside a frame interval is applied at the frame with the frame's inputs: several sample instants in one frame fire once; an instant at 1.4 s samples `u(2 s)`; a deadline between frames lands at the next frame, and a class that re-arms from its firing (`Stage` at the top stage) re-arms from the frame time, so the lag accumulates. | [Pulses on an event input](../execution-profile.md#pulses-on-an-event-input), [`Integers.Stage`](../execution-profile.md#integersstage) | Under held inputs these instants are computable: process each internal time event in `(t(k−1), t(k)]` in order with the held inputs (and the `EVT-ITERATE` iteration at each), then frame `k`. A per-frame event budget with a typed refusal bounds the work and supersedes #1027. These are owner-accepted limits today (rulings of 2026-11-22 and 2026-12-02); owner question 1. | XL |
| `ENUM-CLOSED` | §7.4.1.5; CXF §8.2 | A document may declare `type E = enumeration(…)` with distinct literals; CXF has `EnumerationType`. | Closed table of 18 rows; any other enumeration is `unknown-enum-type`; export defers every enum-carrying block and its downstream cone (83 of 213 blocks of `cooling_only_controller`). | `oce-model/src/enumerations.rs`; [coverage](../cdl-coverage.md#enumerations-and-constant-packages), [round trip](../cxf-round-trip.md#the-deferral-trap) | §5. | L |
| `GUARD-SUBSET` | §7.7.4, §7.7.1 | A conditional instance's `if` takes a Boolean parameter expression (relations, `and`, `or`, `not`, the Table 7.2 functions). | Accepts only a Boolean parameter, `!parameter`, `and`/`or` of those, and enum `==`/`!=`; anything else is `conditional-guard-unsupported`. | `resolve/specialize.rs` `validate_guard_ast` | Accept every Boolean expression the parameter evaluator grounds; keep the typed refusals for unknown names and non-Boolean results. | S |
| `EXPR-ARRAYS` | §7.4.4, §7.7.2 | Matrix literals `{{…},{…}}`, multi-iterator comprehensions, `fill(1, 3) + {0, 1, 2}` (the section's own example), `cat` along any dimension, `size(A, i)`. | The evaluator refuses 2-D constructors, multi-subscripts, multi-iterator comprehensions, element-wise array arithmetic, `cat` beyond dimension 1, `size(A, 2)`, multi-extent `fill` and slicing. A CXF that preserves expressions (the default under CXF §8.6) fails there. | `oce-expr` crate header | Implement the 2-D subset under the existing fuel and size budgets. | M |
| `ARRAY-STRUCT` (#369) | §7.4.4, §7.8, §7.10; CXF §8.6 | Connectors, instances and parameters may be vectors or matrices; CXF may preserve or flatten them. | Refuses array connectors and instances (`composite/array-connector`, `/array-instance`), array parameters on a composite (`composite/array-parameter`) and vector-port instance derivation. | [CXF composite subset](../cxf-composite-subset.md), Rules 5 and 7 | With the CXF stream: expand preserved arrays at load to the flattened form §8.6 defines. | XL |
| `CROSS-DOC` (#369) | §7.12; CXF §8.5 | A sequence instantiates library composite blocks defined in their own classes. | Loads one self-contained document; 37 of 44 vendored modelica-json translations fail, for this or for `ARRAY-STRUCT`. | [coverage](../cdl-coverage.md#the-engine-does-not-read-modelica) | With the CXF stream: #1137 decides whether raw translator output is a load target. | XL |
| `TRUEHOLD-NS` | §7.6 | The elementary set is the CDL library; users add blocks as composite or extension blocks, never elementary ones. | Registers `CDL.Logical.TrueHoldWithReset` (absent from the Buildings pin and from CXF-Core) with a local `u`/`clr` interface. | `logical_timing.rs`; [registry note](../cdl-coverage.md#the-elementary-block-registry) | Move to the engine-owned namespace (§5). | S |
| `ENUM-CONNECTOR` (extension) | §7.8 | Connectors are Boolean, Integer or Real only. | Types a connector whose `isOfDataType` names an enumeration as an enum connector. No corpus document has one. | `resolve/value_types.rs` | Refuse (owner question 7). | S |
| `PARTIAL-ARRAY` (extension) | §7.4.4 | No spelling for a partial array. | Fills elements a document omits with the class default. | [coverage](../cdl-coverage.md#port-names-are-an-engine-contract) | Refuse after a corpus check (owner question 7). | S |
| `VARPULSE-ROUND` | §7.6 | Same response as `VariablePulse.mo`, which rounds each cycle start `k·period` to six decimals. | Does not round; a start can differ by up to 5e-7 s. | [Pulse lattice](../execution-profile.md#pulse-lattice) | Round as the source does, inside the lattice rule. | S |
| `NEG-CLOCK` | §7.6 | Same response at any clock value. | On a clock running toward zero the tolerance unit shrinks: `TimerAccumulating` can show `passed` true, false, true; `Proof`'s inner timer needs steps of four units in the last place (a lead-session limit, not an owner ruling). | [Dwell expiry](../execution-profile.md#dwell-expiry) | Store a monotone clock scale, as `MovingAverage`'s divisor already does. | S |
| `PARAM-RESEED` (#1135) | §7.7.1, §7.4.2 | Non-structural parameters may change at run time. | `resume` re-seeds every block's state. | `oce-api` lifecycle | Open on #1135 (reset everything, or carry the state of every block whose layout is unchanged); listed for completeness. Carrying state needs the driver-owned time step of slice 9. | M |

### Tier 2: inherent to a sampled host

| Id | OBC | Divergence | Why a sampled host cannot avoid it | Bound or refusal | Resolution | Size |
| --- | --- | --- | --- | --- | --- | --- |
| `INPUT-AT-FRAME` (`DVG-000011`) | §7.16 | An input change between frames is seen at the next frame. | The host supplies inputs only at frames. | At most one frame period late. | Keep; document as the reading of §1. | S |
| `ORDER-AT-INSTANT` (`DVG-000013` first cause) | §7.16 | Host inputs of frame `k` take effect at the instant `t(k)` together with any internal event there; a reference table can change just after the instant. | One input vector per instant; the engine receives identical inputs for the two drivings OpenModelica tells apart. | Exact under the stated convention. | Keep `DVG-000013` open as a convention, not a defect. | S |
| `PULSE-FRAME` | §7.16 | A zero-duration pulse (`Change`, `Edge`, a sample) is reported true for one frame; a duration reader (`Timer`, `TrueDelay`, a `MovingAverage` of a converted pulse) sees one frame of it. | Outputs exist only at frames; a value that holds for no time has no sample. | Exactly one frame. | Keep (owner question 3). | S |
| `SIMULTANEOUS` | §7.16 | Changes of two inputs inside one frame interval are simultaneous (`And(Change(a), b)` fires). | The host samples both at the frame. | Frames shorter than the time between source changes remove it. | Keep. | S |
| `CT-STEP` | §7.6 | Continuous dynamics with no closed form under held input (the PID anti-windup loop in saturation) are stepped once per frame. | The engine computes only at frames and internal instants; no solver. | First-order in the frame step; pinned by goldens. | Keep, with the error statement per class after `INPUT-HOLD`. | M |
| `TIME-DOMAIN` | §7.4.1.1 | Non-finite, regressing or out-of-range times, and a `Stage` whose `t + holdDuration == t`, are refused. | Host-supplied binary64 clock. | Typed refusals (`TimeRegression`, `TimeOutOfRange`, the `Stage` clock rule). | Keep. | none |
| `TIME-TOLERANCE` | §7.4.1.1 | A dwell, pulse edge or sample instant can act up to `1e-9·d + 4 ulp` early, and a first frame just after an instant fires (owner ruling of 2026-12-01). | Frame instants such as `k·0.1 s` are not binary64 numbers. | The documented tolerance; a host clock built by adding the period drifts past it (a host obligation). | Keep; see §4. | none |
| `REPEAT-TIME` | §7.16 | Each call is a new instant, even at an equal time. | The host decides what an instant is. | Documented. Under `EVT-ITERATE` a repeat with unchanged inputs leaves settled discrete state unchanged. | Keep. | none |

### Tier 3: only a continuous-time simulator has it

| Id | Behaviour | Why out of scope |
| --- | --- | --- |
| `DVG-000010` | OpenModelica reinitialises `IntegratorWithReset` and `PIDWithReset` when a negated sample's `sample()` falls after its instant, in continuous time. | A solver's event bookkeeping, not a CDL equation; no instant exists for a sampled host. |
| `ZERO-CROSSING` | A continuous internal signal (an integrator output) crossing a threshold between frames is a state event at the crossing in a simulator; the engine sees it at the next frame. | Locating a crossing needs root finding over a solved trajectory. |

Excluded by an earlier ruling, not by these tiers: **extension blocks** (OBC §7.13), refused with
`extension-block-unsupported` because FMI is out of scope before 1.0 (#510).

Checked and not divergent: `replaceable`, `constrainedby` and `redeclare` refused in CXF (OBC §7.14
requires the translator to remove them); an active output whose only driver a false guard removed
is refused (Modelica's balanced-model rule); String connectors are refused everywhere (§7.8);
`Integer` as `i64` covers the recommended 32-bit range (§7.4.1.2); the Checked mode's non-finite
refusals are a safety policy over values CDL gives no meaning to, and Reference mode computes the
IEEE result.

Counts: **16 Tier 1, 8 Tier 2, 2 Tier 3.**

## 3. Scheduling proposal for #347

**Rule.** BUILD runs today's block-level sort first. When it succeeds, the schedule is the one
built today, bit for bit. Only when it fails does BUILD split the blocks of each non-trivial
strongly connected component of the emit-before graph into **firing groups**: outputs `j` with the
same input set `D(j) = {i : feeds_through(i, j)}`, taken for algebraic blocks too (an input in no
`D(j)`, such as P-mode `PIDWithReset.trigger`, then orders nothing). A Kahn sort over firings with
the key (declaration order, the group's first output index) gives the order. Merging only equal
`D` sets cannot close a cycle the connector-level sort did not already refuse, so after the split
the only load refusal left is the true `algebraic-loop`.

| Concern | Effect |
| --- | --- |
| Execution | A firing gathers the block's inputs and stores only its group's outputs. Inputs whose producers have not fired hold the previous frame's (or seed) values, which no output of the group reads. A mask-aware call (`step_outputs`, defaulting to the whole step) lets a split class compute only its group, so a firing costs its group and the worst case stays within the scalar-port budget. Only the group's inputs are probed in Checked mode, and only its outputs warn. The update pass is unchanged: once per stateful block, after every firing. |
| Event plan | Classification is unchanged. The shadow step runs per firing over the group's outputs, since a Boolean routing class in a cone can be split; the blob decoder derives the same plan from the same order. |
| Atomic refusal | Unchanged: the Checked candidate takes every firing, and a refusal discards it whole. |
| Goldens | Byte-identical for every model accepted today, because its schedule does not change. New evidence: the reproduction fixture loads; each of the 12 classes with feedback; and the split model compared bit for bit with the same model split by hand (the documented remedy). |
| Blob | The schedule section stays a `u32` list. A split block appears once per group, in group order; the decoder derives the groups from the resolved feedthrough map (no byte added) and checks emit-before per firing; a block appears once or exactly its group count. No byte of a current blob moves. The section's meaning widens, so AGENTS.md rule 10 applies through the 0.13.0 version bump the milestone owes anyway, and a 0.12.0 decoder refuses the new blob by version. |
| Facade | `BuildError::BlockAlgebraicLoop` and the `block-algebraic-loop` receipt code become unreachable and are retired (a **Breaking (API)** entry in `oce-graph` and `oce-api`, with migration). `ParamStructural` still refuses an edit that changes a block's feedthrough. |

Rejected: splitting blocks into separate instances at load (it changes block identity, content
ids, state slots, warning indices and export, which would have to merge them again); and firing per
output always (it moves every schedule and blob and adds a call per group to every multi-output
block).

## 4. Time

| Divergence | From `f64`? | Guard today or proposed | Removes it? | Only integer ticks? |
| --- | --- | --- | --- | --- |
| A whole-frame dwell at 0.1 s frames ending a frame late (`DVG-000017`, resolved) | Yes | The dwell tolerance | Yes, for a host that supplies each instant to within a unit in the last place | No |
| Acting up to the tolerance early (`TIME-TOLERANCE`) | Yes | Documented bound | Bounded, not removed | No: ticks are exact only for durations that are multiples of the tick, and CDL durations are `Real` seconds |
| The ambiguity band of the periodic sample index | Yes | Deterministic band, documented | Bounded | No, same reason |
| A host clock built by adding the period drifts | Yes (host side) | Host obligation: supply `t0 + k·p` | Yes | No |
| `NEG-CLOCK` | Yes | Monotone stored clock scale (proposed) | Yes | No |
| `Stage` with `t + holdDuration == t`; frame time magnitude | Yes | Typed refusals | Yes (refused) | No |
| Several instants in one frame (`DVG-000004`); instants between frames (`DVG-000005`, `016`) | No: frame grid against sample grid | #1027 refusal, or `EVT-SNAP` catch-up | Catch-up removes them; #1027 turns `DVG-000004` into a refusal | No |
| `VARPULSE-ROUND` | No: the engine skips the source's rounding | Round as the source | Yes | No |

**Statement for the owner.** No divergence found needs integer ticks, so none is flagged. CDL's
`Real` is the IEC 60559 double (§7.4.1.1), the reference tools represent `time` as a binary64
`Real` and compute their time events in it, and every `f64` effect above is either removed by a
guard that exists or is proposed, or bounded by a documented tolerance. Integer ticks would make
only tick-multiple durations exact and would add a divergence of their own, rounding `Real`-second
parameters to the tick. Recommendation: keep `f64` seconds for 1.0; fold #1027 into the `EVT-SNAP`
decision (owner question 8).

## 5. Enumerations and the extension namespace

**What CDL permits.** A class may declare `type E = enumeration(…)` with distinct literals scoped
in `E` and optional description strings (§7.4.1.5); parameters take it; connectors cannot (§7.8).
CXF §8.2 calls it an Integer enumeration starting at 1 whose elements map to unique strings.
modelica-json writes one `S231:EnumerationType` node and one node per literal typed by the type's
IRI, with `S231:label` and `S231:value`, and **no ordinal**; it lists literals alphabetically
(`HeatingCoil.mo` declares `None, WaterBased, Electric`; the translation lists `Electric, None,
WaterBased`). No CDL expression observes an ordinal: §7.7.1 allows relations on Real and Integer
expressions, and Table 7.2 has no enumeration conversion.

**What the engine refuses.** Any enumeration outside its 18 rows (`unknown-enum-type`). Its
descriptors are `&'static`, and the durable identity in snapshots, blobs, the replay wire and class
signature hashes is `EnumDescriptor::class_path`.

| Layer | Change |
| --- | --- |
| Model | A per-model enumeration table: the 18 built-ins at their fixed ids, then the document's declared types, with owned literals. `ValueType::Enum` keeps its id. |
| CXF import | Read the document's `S231:EnumerationType` nodes and their literal nodes. Identity is the full class path in the type's IRI fragment. Typed refusals: a repeated literal (§7.4.1.5), an empty type, a literal outside its type, a redeclared built-in whose literal set differs, and count and byte bounds (hostile input). Guards compare enumerations with `==` and `!=` only. |
| Blob, snapshot, replay | Carry each declared type a model uses (path and literals); the decoder rebuilds the table. Blob bytes change (AGENTS.md rule 10). |
| Content id | Declared types enter the canonical encoding. If `OCECANON` has room for an optional record, models without them keep their ids; if not, every pinned id moves, which the design note must show the owner before building. |
| Catalog | The static catalog keeps the built-ins as vocabulary; a loaded model's inventory and the `oce check` report list the declared types it uses. |
| Export | Write an `S231:EnumerationType` node and its literal nodes for every enumeration the document uses, built-in or declared, and enum parameters as references to literals. Enum deferral retires (the enumeration part of #1138). |

**The extension namespace.** Proposed prefix: the Modelica-style package `OpenControlEngine`, a
valid class path that cannot be read as `Buildings.Controls.OBC.CDL` and that the project owns.
The registry key is the full path, as the reserved lowering identities keep theirs:
`CDL.Logical.TrueHoldWithReset` becomes `OpenControlEngine.Logical.TrueHoldWithReset`, and the
extension's own golden directory and docs follow. Import resolves it by its IRI fragment like
any class; export writes the path without the `Buildings.Controls.OBC.` prefix, as a plain typed
node, since no FMU exists to name in `S231:ExtensionBlock`. Nothing else moves: the three
`urn:oce:lowering#PassThrough.*` identities are already outside the namespace and not authorable,
and the vocabulary terms `StringInput` and `StringOutput`, coined by the engine and refused at every
use, leave the S231 vocabulary table in the same change. No tracked or Library document
instantiates `TrueHoldWithReset`; the move re-blesses its per-class goldens, the catalog JSON, the
class signature table, the vocabulary data and the CLI fixtures.

## 6. Open questions for the owner

1. **Adopt the held-input reading of §1 and compute internal time events at their own instants
   (`EVT-SNAP`, `INPUT-HOLD`)?** It re-opens the accepted limits `DVG-000004`, `005` and `016`
   (rulings of 2026-11-22 and 2026-12-02), which the ruling of 2026-12-17 requires to be removed
   or justified, and under that reading they are not inherent. *Recommendation: adopt.*
2. **Event iteration at each frame instant (`EVT-ITERATE`): change HostTick v1 in place, or add a
   second profile?** The blob header already carries an execution profile field (`1`).
   AGENTS.md rules 9 and 10 keep formats at revision 1 and separate artefacts by engine version.
   *Recommendation: change in place; non-convergence is a typed frame refusal.*
3. **Keep a zero-duration pulse visible for one frame at the outputs (`PULSE-FRAME`)?** The
   alternative, reporting only the settled value, hides every pulse from the host.
   *Recommendation: keep.*
4. **Re-bless scope.** `INPUT-HOLD` moves the traces of the 14 G36 fixtures with a PID or
   `MovingAverage` and the Library's `MovingAverage` evidence (193 instances); `EVT-ITERATE` moves
   the 3 with a `Pre` and the two `Pre` goldens; `EVT-SNAP` moves those of the 15 with time-event
   classes whose instants fall off the frame grid. *Recommendation: accept, each PR with
   OpenModelica evidence where a pilot exists.*
5. **Extension namespace: `OpenControlEngine.Logical.TrueHoldWithReset`, written as a plain typed
   node?** Nothing instantiates it, so removal is the cheaper alternative. *Recommendation: move
   as ruled, under that path.*
6. **Declared enumeration literal order.** CXF carries no ordinal and modelica-json sorts.
   *Recommendation: identity by name; declared types ordered by literal bytes; a redeclared
   built-in accepted when its literal set matches, keeping source order; report the missing
   ordinal upstream.*
7. **Refuse the two extensions beyond CDL, enum-typed connectors and partial arrays?**
   *Recommendation: refuse both after a corpus check (none found for the first).*
8. **#1027.** *Recommendation: close it as superseded if question 1 is adopted (a per-frame event
   budget with a typed refusal replaces it); otherwise build it as a strict refusal.*

Also for the CXF stream (#1137, #1138), outside this audit: the OBC CXF table names the
relation `connectedTo` while CXF-Core and the engine use `isConnectedTo`; relative enumeration
paths copied by the translator (#762); `extends`/`extendsFrom` keys in translations (OBC §7.15
allows one `extends`); the exporter's `http://example.org#` class base.

## 7. Proposed slicing

In dependency order. Each slice updates the execution profile, CDL coverage and the divergence
register for the entries it closes. The first slice that moves a byte bumps the workspace to
0.13.0 (AGENTS.md rule 10).

| # | Slice | Closes | Depends on | Goldens | Size |
| --- | --- | --- | --- | --- | --- |
| 1 | Per-output firing groups | `BLK-ATOMIC` | none | none move | M |
| 2 | Engine extension namespace | `TRUEHOLD-NS` | none | `TrueHoldWithReset` per-class goldens, catalog, class signatures | S |
| 3 | Full guard expressions | `GUARD-SUBSET` | none | none | S |
| 4 | Refuse enum connectors and partial arrays | `ENUM-CONNECTOR`, `PARTIAL-ARRAY` | owner question 7 | none expected | S |
| 5 | `VariablePulse` rounding; monotone clock scale | `VARPULSE-ROUND`, `NEG-CLOCK` | none | pulse and timer per-class goldens | S |
| 6 | Design note, then build: declared enumerations (model and import; blob, state and replay; export) | `ENUM-CLOSED` | owner question 6 | blobs (layout); content ids only as the note decides | L |
| 7 | Design note: the held-input reading, `INPUT-HOLD`, `EVT-SNAP` and its budget | (design) | owner questions 1 and 4 | none | S |
| 8 | Design note: event iteration at an instant | (design) | owner question 2 | none | S |
| 9 | The frame driver supplies each block's time step; per-class previous-time words retire | (enables 10, 12 and #1135) | 7 | blobs and snapshots (layout) | M |
| 10 | Held-input integration and the feedthrough fixes | `INPUT-HOLD`, `FT-EXTRA` | 9 | 14 G36 fixtures, Library evidence | L |
| 11 | Event iteration at each frame instant | `EVT-ITERATE` | 8 | 3 G36 fixtures, `Pre` goldens | XL |
| 12 | Internal time events between frames, with the event budget | `EVT-SNAP`, #1027 | 9, 11 | the off-grid subset of 15 G36 fixtures | XL |
| 13 | Two-dimensional array expressions | `EXPR-ARRAYS` | none | none | M |
| 14 | Arrays and the cross-document library | `ARRAY-STRUCT`, `CROSS-DOC` | the CXF stream | new fixtures only | XL |
