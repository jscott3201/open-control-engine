# Engine divergences from the CDL specification

**Proposal for review, [#1142](https://github.com/jscott3201/open-control-engine/issues/1142);
related [#347](https://github.com/jscott3201/open-control-engine/issues/347).** Inventory at
`development` `492bc2f0` (the 0.12.0 sync). The owner's rulings of 2026-12-17 on #1142 set the
scope: CDL-legal constructs load and run with CDL's synchronous meaning; every documented
divergence is removed or recorded with the reason a sampled host cannot avoid it; time stays `f64`
seconds unless only integer ticks can remove a divergence; a document may declare its own
enumeration; nothing in the CDL namespace is the engine's. Three rulings made the same day, after
the first review of this note, are written in as decided:

| Ruling (owner, 2026-12-17) | Effect in this note |
| --- | --- |
| Continuous blocks: **block-wise hold now, composite later** | The reference of §1. `INPUT-HOLD` builds it. The composite cases are deferred past 1.0 (`CT-CHAIN`, `ZERO-CROSSING`). |
| **Replace HostTick v1 in place** at the 0.13.0 version bump | `EVT-ITERATE` and `EVT-SNAP` change the one profile. The engine-version check refuses earlier blobs and snapshots (AGENTS.md rules 9 and 10). The execution-profile contract that a same-time profile carries its own identity is superseded; slice 11 rewrites it. |
| Event budget exceeded: **refuse, with a defined recovery** | A typed refusal that names the gap, and one host call that re-anchors time (§4). |

This note proposes; it changes no code, golden or published claim.

## 1. Method and limits

| Read | What |
| --- | --- |
| Public specification | The OBC CDL chapter (§7) and CXF chapter (§8) as published at obc.lbl.gov on 2026-12-17, and their source `specification/source/cdl.rst` in `lbl-srg/obc` at `1e7d48c6` (2026-11-19). The two agree on every clause cited here. The source adds a `start` attribute to the four predefined types and says the Standard's committee is reviewing it; this note does not act on it. Section numbers are OBC's. |
| Not read | The text of ANSI/ASHRAE Standard 231-2026. The project has read its table of contents only ([CDL coverage](../cdl-coverage.md#the-standard-this-page-measures-against)); nothing here is a claim about the Standard. Quotations from the OBC text are paraphrased. |
| Elementary blocks | The vendored Buildings sources (pin `a131864`) of `Pre`, `MovingAverage`, `LimitSlewRate`, `Derivative`, `Ramp`, `TimerAccumulating` and `G36.Types.HeatingCoil`; the vendored modelica-json translation of `HeatingCoil` and `CXF-Core.jsonld`. |
| Engine docs | [Execution profile](../execution-profile.md) (every rule and all 17 `DVG-` entries of `crates/oce-conformance/tests/fixtures/known_divergence/register.json`), [CDL coverage](../cdl-coverage.md), [CXF composite subset](../cxf-composite-subset.md), [CXF round trip](../cxf-round-trip.md), [host responsibilities](../host-responsibilities.md); the PID note of [#1153](https://github.com/jscott3201/open-control-engine/pull/1153) on its branch. |
| Engine code | `oce-graph`: `topo.rs`, `tick.rs`, `events.rs`, `blob/encode.rs`, `blob/decode.rs`. `oce-blocks`: the `Block` trait, `dynamics.rs`, `math.rs`, `reals_integrator.rs`, `pid.rs`, `reals_moving_average.rs`, `reals_filters.rs`, `reals_ramp.rs`, `logical_timing.rs`, `discrete*.rs`. `oce-model`: `enumerations.rs`, `types.rs`. `oce-cxf`: `resolve/specialize.rs`, `resolve/value_types.rs`, `export.rs`. `oce-validate`: `rules/unify.rs`. `oce-expr`: the crate header. |
| Corpus | The 47 G36 fixture documents under `crates/oce-cxf/tests/fixtures/g36/` and the 688 documents of `open-control-library` at `d660aa3`, scanned by class name. |

Not done: a fresh equation-by-equation audit of all 133 elementary classes (the per-class goldens
and OpenModelica pilots own that), any run of code or of OpenModelica, and any CXF dialect question
that is not an execution or load-acceptance divergence (§6 lists those it found, for #1137 and
#1138).

**The reference (owner ruling).** A host frame is a sampling instant, and the host's inputs hold
between frames. Each block treats its own inputs as held between consecutive evaluation instants
(the frames, and the internal event instants of `EVT-SNAP`) at their **settled** values, the values
after event iteration at the instant. Each block computes its exact response to that held input. A
continuous block fed by a host input, a constant or a discrete block is then exact. One fed by
another continuous signal sees that signal held; the result is first order in the step
(`CT-CHAIN`, with its bound). A divergence is **Tier 2** only when a sampled host cannot avoid it
under this reference. Anything else is **Tier 1**, and the Tier 1 rows marked deferred wait until
after 1.0 by the ruling.

## 2. The divergence table

Sizes: S (a few days), M (a PR of a week or two), L (several PRs), XL (a milestone stream).

### Tier 1: ours to fix

| Id | OBC | CDL says (paraphrased) | Engine does | Where | Resolution | Size |
| --- | --- | --- | --- | --- | --- | --- |
| `BLK-ATOMIC` (#347) | §7.16 | Only the graph from inputs to the outputs that *directly* depend on them must be acyclic. | Fires each block whole. Feedback from one output into an input that output does not depend on is refused as `block-algebraic-loop` (12 classes under given parameters, among them P-mode `PIDWithReset`). | `topo.rs` `block_order_kahn`; [coverage](../cdl-coverage.md#atomic-block-firing-refuses-some-cdl-legal-feedback) | Per-output firing groups, only in the components where today's block order fails (§3). | M |
| `FT-EXTRA` | §7.16, §7.6 | `MovingAverage` never feeds through (`u = der(mu)`; `y = 0` at the start). `LimitSlewRate` feeds through when the parameter `enable` is false (`y = u`). When it is true, only the initial equation `y = u` feeds through. | Declares `u → y` feedthrough for both at every instant. CDL-legal feedback through `MovingAverage` is refused as `algebraic-loop`, and both outputs read the frame's own input. | `reals_moving_average.rs`, `reals_filters.rs` (`feeds_through`) | `MovingAverage`: no feedthrough. `LimitSlewRate`: feedthrough follows `enable`, and an edit of `enable` is structural, as `ParamStructural` already treats a feedthrough change. When enabled, the edge stays as an initial-instant constraint: the order satisfies `y(0) = u(0)`, and a loop through it stays refused as an algebraic loop at initialisation (§7.16 read at the initial instant). Later frames read only the held input (`INPUT-HOLD`). `Ramp`, `Derivative` and the PID family feed through upstream too and are correct. | M |
| `INPUT-HOLD` | §7.6; the reference of §1 | Same response as the elementary block for the same inputs and state. Under the reference, an interval's input is the settled value at its start. | Credits each frame's input to the interval *before* it, or steps it implicitly with that input. `IntegratorWithReset` and the PID integral take an explicit sum of `u(k)·(t(k) − t(k−1))`, and so does `MovingAverage`'s integral. `Derivative` and the PID derivative filter take an implicit step on `u(k)`. `LimitSlewRate` and `Ramp` take an implicit one-pole step, then a per-frame clamp. `TimerAccumulating` counts an interval only when `u` is true at both ends, so it drops the last interval of each true run; upstream `yAcc = pre(y)` keeps it. Under held inputs the integrators trail by one frame of input after the start and after each reset, and `MovingAverage`'s window shifts one frame. | `dynamics.rs`, `reals_integrator.rs`, `pid.rs`, `reals_moving_average.rs`, `reals_filters.rs`, `reals_ramp.rs`, `logical_timing.rs`; [profile](../execution-profile.md#events-on-a-boolean-input) | Store each input's settled value at an evaluation instant, after event iteration (a converted pulse has settled to false, so it adds nothing). Advance over the next interval with that value, in closed form. The integrators, `MovingAverage` and `TimerAccumulating` take a sum. `Derivative` and the derivative filter take `exp(−h/T)`. `LimitSlewRate`, `Ramp` and the limited PID integral take per-regime forms with a regime switch inside the frame (below). The state layout changes (AGENTS.md rules 9 and 10). | L |
| `EVT-ITERATE` (`DVG-000003`, `006`, `007`, `009`, `012`) | §7.16, §7.2; `Pre.mo` | Computation at an instant takes no time. `Pre` delays by one *event iteration*, and iteration continues until `u = pre(u)`, so after the instant `y = u`. | `Pre` delays a whole frame. A cone holding a `Pre`, a data cone carrying a converted pulse, or a two-input consumer with a fallen-back input keeps the rising edge. A `Pre` loop that never settles is accepted and alternates each frame with no diagnostic. The appended `w`/`s` inputs and the cone classification approximate the iteration for stateless cones only. | `tick.rs`, `events.rs`; [profile](../execution-profile.md#cdllogicalpre), [boundary](../execution-profile.md#conformance-boundary) | Bounded fixed-point iteration of discrete state at each evaluation instant: `Pre` settles within the instant, and the settled-value rule's hidden inputs and fallbacks retire. Non-convergence within the bound is a typed frame refusal. This replaces HostTick v1 in place (ruling). | XL |
| `EVT-SNAP` (`DVG-000004`, `005`, `013` second cause, `016`) | §7.16; `sample`, `when time >= …` in the block sources | Time events happen at their own instants. | Every internal time event inside a frame interval is applied at the frame, with the frame's inputs. Several sample instants in one frame fire once. An instant at 1.4 s samples `u(2 s)`. A deadline between frames lands at the next frame, and a class that re-arms from its firing (`Stage` at the top stage) re-arms from the frame time, so the lag accumulates. | [Pulses on an event input](../execution-profile.md#pulses-on-an-event-input), [`Integers.Stage`](../execution-profile.md#integersstage) | Process every internal time event in the **open** interval `(t(k−1), t(k))` in time order, with the inputs held from frame `k−1` and the `EVT-ITERATE` iteration at each, then frame `k`. An internal instant within the sample-index tolerance of `t(k)` is frame `k`'s own instant and uses frame `k`'s inputs (`ORDER-AT-INSTANT`). Near-coincident instants merge, and a per-frame budget bounds the work, with a typed refusal and a re-anchoring recovery (§4). Supersedes #1027. | XL |
| `ENUM-CLOSED` | §7.4.1.5; CXF §8.2 | A document may declare `type E = enumeration(…)` with distinct literals; CXF has `EnumerationType`. | A closed table of 18 rows; any other enumeration is `unknown-enum-type`. Export defers every enum-carrying block and its downstream cone (83 of 213 blocks of `cooling_only_controller`). | `oce-model/src/enumerations.rs`; [coverage](../cdl-coverage.md#enumerations-and-constant-packages), [round trip](../cxf-round-trip.md#the-deferral-trap) | §5. | L |
| `GUARD-SUBSET` | §7.7.4, §7.7.1 | A conditional instance's `if` takes a Boolean parameter expression (relations, `and`, `or`, `not`, the Table 7.2 functions). | Accepts only a Boolean parameter, `!parameter`, `and`/`or` of those, and enum `==`/`!=`; anything else is `conditional-guard-unsupported`. | `resolve/specialize.rs` `validate_guard_ast` | Accept every Boolean expression the parameter evaluator can evaluate from parameters; keep the typed refusals for unknown names and non-Boolean results. | S |
| `EXPR-ARRAYS` | §7.4.4, §7.7.2 | Matrix literals `{{…},{…}}`, multi-iterator comprehensions, `fill(1, 3) + {0, 1, 2}` (the section's own example), `cat` along any dimension, `size(A, i)`. | The evaluator refuses 2-D constructors, multi-subscripts, multi-iterator comprehensions, element-wise array arithmetic, `cat` beyond dimension 1, `size(A, 2)`, multi-extent `fill` and slicing. A CXF document that preserves expressions (the default under CXF §8.6) fails there. | `oce-expr` crate header | Implement the 2-D subset under the existing fuel and size budgets. | M |
| `ARRAY-STRUCT` (#369) | §7.4.4, §7.8, §7.10; CXF §8.6 | Connectors, instances and parameters may be vectors or matrices; CXF may preserve or flatten them. | Refuses array connectors and instances (`composite/array-connector`, `/array-instance`), array parameters on a composite (`composite/array-parameter`) and vector-port instance derivation. | [CXF composite subset](../cxf-composite-subset.md), Rules 5 and 7 | With the CXF stream: expand preserved arrays at load to the flattened form §8.6 defines. | XL |
| `CROSS-DOC` (#369) | §7.12; CXF §8.5 | A sequence instantiates library composite blocks defined in their own classes. | Loads one self-contained document. 37 of 44 vendored modelica-json translations fail, for this reason or for `ARRAY-STRUCT`. | [coverage](../cdl-coverage.md#the-engine-does-not-read-modelica) | With the CXF stream: #1137 decides whether raw translator output is a load target. | XL |
| `TRUEHOLD-NS` | §7.6 | The elementary set is the CDL library; users add blocks as composite or extension blocks, never as elementary ones. | Registers `CDL.Logical.TrueHoldWithReset` (absent from the Buildings pin and from CXF-Core) with a local `u`/`clr` interface. | `logical_timing.rs`; [registry note](../cdl-coverage.md#the-elementary-block-registry) | Move to the engine-owned namespace (§5). | S |
| `ENUM-CONNECTOR` (extension) | §7.8 | Connectors are Boolean, Integer or Real only. | Types a connector whose `isOfDataType` names an enumeration as an enum connector. No corpus document has one. | `resolve/value_types.rs` | Refuse (owner question 5). | S |
| `PARTIAL-ARRAY` (extension) | §7.4.4 | There is no spelling for a partial array. | Fills elements a document omits with the class default. | [coverage](../cdl-coverage.md#port-names-are-an-engine-contract) | Refuse after a corpus check (owner question 5). | S |
| `VARPULSE-ROUND` | §7.6 | Same response as `VariablePulse.mo`, which rounds each cycle start `k·period` to six decimals. | Does not round; a start can differ by up to 5e-7 s. | [Pulse lattice](../execution-profile.md#pulse-lattice) | Round as the source does, inside the lattice rule. | S |
| `NEG-CLOCK` | §7.6 | Same response at any clock value. | On a clock running toward zero the tolerance unit shrinks. `TimerAccumulating` can show `passed` true, false, true. `Proof`'s inner timer needs steps of four units in the last place. Both limits were accepted by the lead session, not by an owner ruling. | [Dwell expiry](../execution-profile.md#dwell-expiry) | Take the tolerance scale from `max(abs(t), abs(t0))`, with `t0` the clock at the first frame, stored, as `MovingAverage` does with its stored start time. | S |
| `PARAM-RESEED` (#1135) | §7.4.2, §7.7.1 | The two clauses disagree. Under §7.4.2 a parameter changes only by stopping execution, setting a value and restarting. Under §7.7.1 a non-structural parameter may change at run time. | `resume` re-seeds every block's state. That conforms under §7.4.2 and not under §7.7.1. | `oce-api` lifecycle | Open on #1135: reset everything, or carry the state of every block whose layout is unchanged. Carrying state needs slice 9. | M |

**The PID integral under block-wise hold.** With the error `e` and `P = k·e` held, the limited
PI integral is linear with constant forcing in each regime. Inside the limits it is a ramp of slope
`(k/Ti)·e`. At a limit `L` it approaches `L − P + k·Ni·e` exponentially, with time constant
`Ti·Ni`. Leaving a limit takes a `log`; reaching one takes a division. One frame holds at most two
switches: out of one limit and across the band to the other.

Block-wise hold therefore requires this exact form. It does not accept the backward-Euler step
that [#1153](https://github.com/jscott3201/open-control-engine/pull/1153) proposes as option (a)
in `docs/design/pid-anti-windup-discretisation.md`. That step is stable and keeps the continuous
fixed point, but it converges only at first order and is not the response to the held input.

The cost of the exact form:
- `exp` and `log` from the pinned pure-Rust `libm`, which the engine already calls in
  `reals_transcendental.rs` and `psychrometrics.rs`;
- the in-frame regime switches;
- new numeric-probe expression sites.

With a derivative term active while limited, the crossing is the root of a sum of two
exponentials and has no closed form. A bisection with a fixed iteration count finds it
deterministically. No corpus instance has a derivative term (the exposure table of #1153). Owner
question 2 is the order of the two changes.

### Tier 1, deferred past 1.0 (owner ruling)

| Id | CDL | Engine under block-wise hold | Residue bound | Later fix |
| --- | --- | --- | --- | --- |
| `CT-CHAIN` | §7.6, §7.2: a chain of continuous blocks is one continuous system. | A continuous block fed by another continuous signal sees it held at evaluation instants. Such signals are an integrator, filter or PID output, or a `Sources.Ramp` or `Sources.Sin`. | Over a step `h` the held input is off by at most `L·h`, where `L` bounds the upstream signal's rate of change. A downstream block with input-to-output gain `G` is off by at most `G·L·h`. `G` is 1 for `LimitSlewRate` and `Ramp`, `2k/T` for `Derivative` (the L1 norm of its impulse response), and `k/r` for the PID's proportional path. An integrator of gain `k` drifts by at most `k·L·h·τ/2` over a horizon `τ`. The error is first order in `h` and vanishes as the frame period shrinks. | Integrate each continuous chain as one system per regime, or with a solver. |
| `ZERO-CROSSING` | §7.16: a crossing of a continuous signal is a state event at the crossing. | A comparison on a continuous signal (a `Greater` on an integrator output, a `Hysteresis` on a filter) sees a crossing between instants at the next evaluation instant. | Up to one step `h` late. | Locate crossings per regime in closed form, or by root finding. |

### Tier 2: inherent to a sampled host

| Id | OBC | Divergence | Why a sampled host cannot avoid it | Bound or refusal | Resolution | Size |
| --- | --- | --- | --- | --- | --- | --- |
| `INPUT-AT-FRAME` (`DVG-000011`) | §7.16 | An input change between frames is seen at the next frame. | The host supplies inputs only at frames. | At most one frame period late. | Keep, documented as the reference of §1. | S |
| `ORDER-AT-INSTANT` (`DVG-000013` first cause) | §7.16 | Host inputs of frame `k` take effect at the instant `t(k)` together with any internal event there; a reference table can change just after the instant. | One input vector per instant. The engine receives identical inputs for the two drivings OpenModelica tells apart. | Exact under the stated convention. | Keep `DVG-000013` open as a convention, not a defect. | S |
| `PULSE-FRAME` | §7.16 | The host sees a zero-duration pulse (`Change`, `Edge`, a sample) for one frame. It is reported true at frame `k` when it fired at any instant in `(t(k−1), t(k)]`, off-grid instants of `EVT-SNAP` included (owner question 1). Inside the model it holds for zero time: continuous blocks and duration readers see the settled value. | Outputs exist only at frames, and a value that holds for no time has no sample. | Reported at most one frame after it fires. Several pulses in one interval show as one. | Adopt with slices 11 and 12. | S |
| `SIMULTANEOUS` | §7.16 | Changes of two host inputs inside one frame interval are simultaneous (`And(Change(a), b)` fires). | The host samples both at the frame. | Frames shorter than the time between source changes remove it. | Keep. | S |
| `MA-COALESCE` | §7.6 | `MovingAverage` keeps `clamp(2·⌈δ⌉, 2048, 131072)` checkpoint slots. Frames closer than `2r` coalesce, where `r = δ/slots` (at most 0.5 s for `δ ≤ 65536 s`), so `delay(mu, δ)` interpolates across a coarser gap. | The state arena is sized at build. The frame period, and with it the exact checkpoint count `δ/h`, is known only at run time. | `y` moves by at most `r·range/(2δ)` for an input spanning `range` over the coalesced gap. The first coalesce warns once. | Keep; state it in the execution profile. | S |
| `TIME-DOMAIN` | §7.4.1.1 | Non-finite, regressing or out-of-range times are refused, and so is a `Stage` whose `t + holdDuration == t`. | The clock is a host-supplied binary64. | Typed refusals (`TimeRegression`, `TimeOutOfRange`, the `Stage` clock rule). | Keep. | none |
| `TIME-TOLERANCE` | §7.4.1.1 | A dwell, pulse edge or sample instant can act up to `1e-9·d + 4 ulp` early, and a first frame just after an instant fires (owner ruling of 2026-12-01). | Frame instants such as `k·0.1 s` are not binary64 numbers. | The documented tolerance. A host clock built by adding the period drifts past it; supplying exact instants is a host obligation. | Keep; see §4. | none |
| `REPEAT-TIME` | §7.16 | Each call is a new instant, even at an equal time. | The host decides what an instant is. | Documented. Under `EVT-ITERATE`, a repeat with unchanged inputs leaves the settled discrete state unchanged. | Keep. | none |

### Tier 3: only a continuous-time simulator has it

| Id | Behaviour | Why out of scope |
| --- | --- | --- |
| `DVG-000010` | OpenModelica reinitialises `IntegratorWithReset` and `PIDWithReset` when a negated sample's `sample()` falls after its instant, in continuous time. | This is a solver's event bookkeeping, not a CDL equation; a sampled host has no instant for it. |

Excluded by an earlier ruling, not by these tiers: **extension blocks** (OBC §7.13), refused with
`extension-block-unsupported` because FMI is out of scope before 1.0 (#510).

Checked and not divergent:
- `replaceable`, `constrainedby` and `redeclare` are refused in CXF; OBC §7.14 requires the
  translator to remove them.
- An active output whose only driver a false guard removed is refused (Modelica's balanced-model
  rule).
- String connectors are refused everywhere (§7.8).
- `Integer` as `i64` covers the recommended 32-bit range (§7.4.1.2).
- §7.10 attribute unification across a connection (`quantity`, `unit`, `min`, `max`) is
  implemented in `oce-validate` (`unit-quantity-mismatch`, `bound-mismatch`).
- The Checked mode's non-finite refusals are a safety policy over values CDL gives no meaning to;
  Reference mode computes the IEEE result.

Counts: **16 Tier 1 for 0.13.0 and 1.0, 2 Tier 1 deferred past 1.0, 8 Tier 2, 1 Tier 3.**

## 3. Scheduling proposal for #347

**Rule.** BUILD runs today's block-level sort first. When it succeeds, the schedule is the one
built today, bit for bit. Only when it fails does BUILD split blocks into **firing groups**. It
splits the blocks of each strongly connected component of the emit-before graph that has more than
one block or a self-loop. A firing group is the set of outputs `j` that share the input set
`D(j) = {i : feeds_through(i, j)}`. The sets are taken for algebraic blocks too, so an input in no
`D(j)`, such as P-mode `PIDWithReset.trigger`, orders nothing. Groups are numbered by their lowest
output index. A Kahn sort over firings gives the order, keyed by (declaration order, group number).
Merging only equal `D` sets cannot close a cycle that the connector-level sort did not already
refuse. So after the split, the only load refusal left is the true `algebraic-loop`.

**Occurrence rule, shared by encoder and decoder.** Walking the schedule, the `j`-th occurrence of
a split block is its lowest-numbered unfired group whose inputs' producers have all fired. The
encoder's key always pops that group, so every schedule it writes obeys the rule. The decoder
applies the rule, then checks emit-before for every firing.

Example: in a `RealExtractSignal` with `extract = {2, 1}`, `y[1]` reads `u[2]` and `y[2]` reads
`u[1]`. With `y[2]` wired back to `u[2]`, the first occurrence is `y[2]`'s group, because `y[1]`'s
group waits on `u[2]`. That self-loop is refused today.

| Concern | Effect |
| --- | --- |
| Execution | A firing gathers the block's inputs and stores only its group's outputs. Inputs whose producers have not fired still hold the previous value, which no output of the group reads. Only the twelve split-capable classes can be split, and each implements a masked step that computes, probes and warns for its group's outputs alone. Other classes need no masked step. A firing therefore costs its group, and Checked mode probes only the group's inputs `D(g)`. The update pass is unchanged: once per stateful block, after every firing. |
| Event plan | Classification is unchanged. The shadow step runs per firing over the group's outputs, since a Boolean routing class in a cone can be split. The blob decoder derives the same plan from the same order. |
| Atomic refusal | Unchanged: the Checked candidate takes every firing, and a refusal discards it whole. |
| Goldens | Byte-identical for every model accepted today, because its schedule does not change. New evidence: the reproduction fixture loads; each of the 12 classes runs with feedback; and the split model is compared bit for bit with the same model split by hand (the documented remedy). |
| Blob | The schedule section stays a `u32` list, and a split block appears once per group. Both sides re-derive the groups from the resolved feedthrough map, so no byte is added, and both apply the occurrence rule. The decoder refuses with a typed `BlobError` unless every firing passes emit-before and each block occurs once or exactly its group count. No schedule byte of a model accepted today moves. The header's engine-version bytes move at the 0.13.0 bump, as for every blob (AGENTS.md rule 10), and a 0.12 decoder refuses the new blob by version. |
| Facade | `BuildError::BlockAlgebraicLoop` and the `block-algebraic-loop` receipt code become unreachable and are retired, a **Breaking (API)** change in `oce-graph` and `oce-api` that needs migration notes. `ParamStructural` still refuses an edit that changes a block's feedthrough. |

Rejected alternatives:
- Splitting blocks into separate instances at load. It changes block identity, content ids, state
  slots, warning indices and export, which would then have to merge them again.
- Always firing per output. It moves every schedule and blob, and adds a call per group to every
  multi-output block.

## 4. Time

| Divergence | From `f64`? | Guard today or proposed | Removes it? | Only integer ticks? |
| --- | --- | --- | --- | --- |
| A whole-frame dwell at 0.1 s frames ending a frame late (`DVG-000017`, resolved) | Yes | The dwell tolerance | Yes, for a host that supplies each instant to within a unit in the last place | No |
| Acting up to the tolerance early (`TIME-TOLERANCE`) | Yes | Documented bound | Bounded, not removed | No: ticks are exact only for durations that are multiples of the tick, and CDL durations are `Real` seconds |
| The ambiguity band of the periodic sample index | Yes | Deterministic band, documented | Bounded | No, for the same reason |
| Near-coincident internal instants under catch-up (`0.1 + 0.2` against `0.3`) | Yes | Merge rule (proposed): starting from the earliest pending instant, every instant within the sample-index tolerance of it (relative `1e-9` plus four units in the last place) joins one instant at the earliest time; the same band decides that an instant belongs to frame `k` (`EVT-SNAP`) | Yes: one deterministic instant | No |
| A host clock built by adding the period drifts | Yes (host side) | Host obligation: supply `t0 + k·p` | Yes | No |
| `NEG-CLOCK` | Yes | Stored clock scale (proposed) | Yes | No |
| `Stage` with `t + holdDuration == t`; frame time magnitude | Yes | Typed refusals | Yes (refused) | No |
| Several instants in one frame (`DVG-000004`); instants between frames (`DVG-000005`, `016`) | No: frame grid against sample grid | `EVT-SNAP` catch-up | Yes | No |
| `VARPULSE-ROUND` | No: the engine skips the source's rounding | Round as the source does | Yes | No |

**Event budget and re-anchoring (ruling).** Catch-up processes at most `B` merged instants per
frame. `B` is a load option with an engine default, recorded in the state manifest; slice 7 sets
the default from the corpus' densest sample rate at 60 s frames. A frame whose interval holds more
is refused atomically, with nothing committed, by a typed error that names the gap, for example
`EventBudgetExceeded { from: t(k−1), to: t(k), instants, budget }` (names illustrative).
Repeating the frame cannot succeed, so the facade adds one recovery call:

| `reanchor(t_a)` (name illustrative) | Contract |
| --- | --- |
| Accepts | A finite `t_a` at or after the last accepted frame time `t_last`, between frames, whether or not a refusal preceded it. Anything else meets the existing time refusals. |
| Does | Evaluates nothing and changes no block state word. It records `(t_last, t_a]` as not simulated and moves the frame driver's previous time to `t_a`; slice 9 gives the driver that time. No block integrates or accumulates across the gap, and no instant inside it fires. |
| Gap rule | One rule, fixed by slice 7, covers what was pending inside the gap. The starting proposal: elapsed timers (holds, delays, `Stage` dwell) pause across it, and schedules CDL defines on absolute `time` (the sample lattice, `Sources.*`, `CalendarTime`) resume at their first instant after `t_a`. |
| Reports | A receipt carrying `t_last`, `t_a` and, per block, the instants skipped and the deadlines moved. A replay recording carries the call, so replay reproduces it. |
| Never | Approximates the gap silently. A later frame whose own interval fits the budget needs no call. |

**Statement for the owner.** No divergence found needs integer ticks, so none is flagged. CDL's
`Real` is the IEC 60559 double (§7.4.1.1), and the reference tools represent `time` as a binary64
`Real` and compute their time events in it. Every `f64` effect above is either removed by a guard
that exists or is proposed, or bounded by a documented tolerance. Integer ticks would make only
tick-multiple durations exact, and they would add a divergence of their own by rounding
`Real`-second parameters to the tick. Time stays `f64` seconds. #1027 is superseded by the budget
refusal of slice 12 and closes when that slice lands.

## 5. Enumerations and the extension namespace

**What CDL permits.** A class may declare `type E = enumeration(…)` with distinct literals scoped
in `E` and optional description strings (§7.4.1.5). Parameters take it; connectors cannot (§7.8).
CXF §8.2 calls it an Integer enumeration starting at 1 whose elements map to unique strings.

modelica-json writes one `S231:EnumerationType` node and one node per literal, typed by the type's
IRI; `S231:label` and `S231:value` both carry the literal's name. It writes **no ordinal**, and it
lists literals alphabetically: `HeatingCoil.mo` declares `None, WaterBased, Electric`, and the
translation lists `Electric, None, WaterBased`. A JSON-LD graph is unordered anyway, so document
order carries no meaning. No CDL expression observes an ordinal: §7.7.1 allows relations on Real
and Integer expressions, and Table 7.2 has no enumeration conversion.

**What the engine does.**
- It refuses any enumeration outside its 18 rows (`unknown-enum-type`).
- Hosts see `Value::Enum` with a one-based ordinal in Buildings source order.
- Its descriptors are `&'static`.
- The durable identity in snapshots, blobs, the replay wire and class signature hashes is
  `EnumDescriptor::class_path`.

| Layer | Change |
| --- | --- |
| Model | A per-model enumeration table: the 18 built-ins at their fixed ids, then the document's declared types, with owned literals. `ValueType::Enum` keeps its id. A declared type's ordinals follow owner question 4. |
| CXF import | Read the document's `S231:EnumerationType` nodes and their literal nodes; identity is the full class path in the type's IRI fragment. Typed refusals: a repeated literal (§7.4.1.5), an empty type, a literal outside its type, a redeclared built-in whose literal set differs, and count and byte bounds (hostile input). Guards compare enumerations with `==` and `!=` only. |
| Blob, snapshot, replay | Carry each declared type a model uses (path and literals); the decoder rebuilds the table. Blob bytes change (AGENTS.md rule 10). |
| Content id | Declared types enter the canonical encoding. If `OCECANON` has room for an optional record, models without them keep their ids. If not, every pinned id moves, and the design note must show that to the owner before building. |
| Catalog | The static catalog keeps the built-ins as vocabulary; a loaded model's inventory and the `oce check` report list the declared types it uses. |
| Export | Write an `S231:EnumerationType` node and its literal nodes for every enumeration the document uses, built-in or declared, and write enum parameters as references to literals. Enum deferral retires (the enumeration part of #1138). |

**The extension namespace.** Proposed names (owner question 3):
- **Class-path prefix:** the Modelica-style package `OpenControlEngine`. It is a valid class path
  that cannot be read as `Buildings.Controls.OBC.CDL`, and the project owns it.
- **Export namespace:** `urn:oce:ext#`, beside the existing `urn:oce:lowering#`.

`CDL.Logical.TrueHoldWithReset` becomes `OpenControlEngine.Logical.TrueHoldWithReset`, and the
extension's golden directory and docs follow. Export writes
`urn:oce:ext#OpenControlEngine.Logical.TrueHoldWithReset` as a plain typed node; there is no FMU
to name in `S231:ExtensionBlock`. Import resolves it by its IRI fragment, like any class.

Nothing else moves:
- The three `urn:oce:lowering#PassThrough.*` identities are already outside the namespace and
  cannot be authored.
- The vocabulary terms `StringInput` and `StringOutput` were coined by the engine and are refused
  at every use; they leave the S231 vocabulary table in the same change.

No tracked or Library document instantiates `TrueHoldWithReset`. The move re-blesses its
per-class goldens, the catalog JSON, the class signature table, the vocabulary data and the CLI
fixtures.

## 6. Open questions for the owner

Everything else in this note follows from the rulings above.

1. **Host-visible pulses.** Report a pulse output true at frame `k` when it fired at any instant
   in `(t(k−1), t(k)]`, so an off-grid pulse of `EVT-SNAP` reaches the host one frame late
   instead of never? *Recommendation: yes. Only what the host sees changes; inside the model a
   pulse holds for zero time.*
2. **PID anti-windup order.** Land #1153's backward-Euler step now as an interim stability fix and
   replace it with the exact form in slice 10, or wait and build the exact form once?
   *Recommendation: land it now. The defect is live from upstream defaults at frames of 1 s or
   slower, and a flipping heating-coil command is pinned as a golden. Slice 10 re-blesses the same
   limited frames a second time.*
3. **Names.** Class-path prefix `OpenControlEngine` and export namespace `urn:oce:ext#` for
   engine-owned classes? *Recommendation: yes.*
4. **Ordinals of a declared enumeration.** CXF carries no ordinal, modelica-json sorts the
   literals, and a JSON-LD graph is unordered. *Recommendation:*
   - identity by literal name on every wire the engine defines;
   - for hosts, one-based ordinals in the byte order of the literal names, documented as assigned
     by the engine and not Modelica's `Integer()`;
   - a redeclared built-in keeps its Buildings source order when its literal set matches;
   - report the missing ordinal upstream.
5. **Refuse the two extensions beyond CDL**, enum-typed connectors and partial arrays?
   *Recommendation: refuse both after a corpus check (none found for the first).*

Also for the CXF stream (#1137, #1138), outside this audit:
- The OBC CXF table names the relation `connectedTo`, while CXF-Core and the engine use
  `isConnectedTo`.
- The translator copies relative enumeration paths (#762).
- Translations carry `extends`/`extendsFrom` keys; OBC §7.15 allows one `extends`.
- The exporter uses `http://example.org#` as its class base.

## 7. Proposed slicing

The table is in dependency order. Each slice updates the execution profile, CDL coverage and the
divergence register for the entries it closes. The first slice that moves a byte bumps the
workspace to 0.13.0 (AGENTS.md rule 10).

| # | Slice | Closes | Depends on | Goldens | Size |
| --- | --- | --- | --- | --- | --- |
| 1 | Per-output firing groups | `BLK-ATOMIC` | none | none move | M |
| 2 | Engine extension namespace | `TRUEHOLD-NS` | question 3 | `TrueHoldWithReset` per-class goldens, catalog, class signatures | S |
| 3 | Full guard expressions | `GUARD-SUBSET` | none | none | S |
| 4 | Refuse enum connectors and partial arrays | `ENUM-CONNECTOR`, `PARTIAL-ARRAY` | question 5 | none expected | S |
| 5 | `VariablePulse` rounding; stored clock scale | `VARPULSE-ROUND`, `NEG-CLOCK` | none | pulse and timer per-class goldens | S |
| 6 | Declared enumerations: design note, then model and import; blob, state and replay; export | `ENUM-CLOSED` | question 4 | blobs (layout); content ids only as the note decides | L |
| 7 | Design note: block-wise hold and its per-class closed forms (PID included), the catch-up merge rule, the event budget and the re-anchor call | (design) | questions 1 and 2 | none | S |
| 8 | Design note: event iteration at an instant | (design) | none | none | S |
| 9 | The frame driver supplies each block's time step; the per-class previous-time words retire | (enables 10 to 12 and #1135) | 7 | blobs and snapshots (layout) | M |
| 10 | Block-wise hold and the feedthrough fixes | `INPUT-HOLD`, `FT-EXTRA` | 9 | the 14 G36 fixtures with a PID or `MovingAverage`, and the Library's `MovingAverage` evidence | L |
| 11 | Event iteration at each instant, with the host pulse report; rewrite the execution-profile passages on profile identity and HostTick v1 snapshots | `EVT-ITERATE` | 8, 9 (and builds on 1 if it has landed) | the 3 G36 fixtures with goldens among the 4 documents that hold a `Pre`; the `Pre` goldens | XL |
| 12 | Internal time events between frames: merge rule, event budget, re-anchor call | `EVT-SNAP`, #1027 | 9, 10, 11 | the off-grid subset of the 15 G36 fixtures with time-event classes | XL |
| 13 | Two-dimensional array expressions | `EXPR-ARRAYS` | none | none | M |
| 14 | Arrays and the cross-document library | `ARRAY-STRUCT`, `CROSS-DOC` | #1137 | new fixtures only | XL |

Deferred past 1.0 by the ruling, after slices 10 and 12: `CT-CHAIN` and `ZERO-CROSSING`.
