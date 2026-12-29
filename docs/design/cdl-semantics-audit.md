# Engine divergences from the CDL specification

**Proposal for review, [#1142](https://github.com/jscott3201/open-control-engine/issues/1142);
related [#347](https://github.com/jscott3201/open-control-engine/issues/347).** Inventory at
`development` `492bc2f0` (the 0.12.0 sync). The owner's rulings of 2026-12-17 on #1142 set the
scope: CDL-legal constructs load and run with CDL's synchronous meaning; every documented
divergence is removed or recorded with the reason a sampled host cannot avoid it; time stays `f64`
seconds unless only integer ticks can remove a divergence; a document may declare its own
enumeration; nothing in the CDL namespace is the engine's. Rulings made the same day, during the
review of this note, are written in as decided:

| Ruling (owner, 2026-12-17) | Where |
| --- | --- |
| Continuous blocks: block-wise hold now; open chains of continuous blocks and between-instant crossings are deferred past 1.0. | §1, `INPUT-HOLD`, `CT-CHAIN`, `ZERO-CROSSING` |
| Feedback loops the sequence closes through continuous blocks only are solved jointly, stable at any frame period. The design note is written early; the build is the last 0.13.0 slice, after block-wise hold and event iteration, with synthetic conformance models checked against OpenModelica as evidence, since no corpus document has such a loop. | `CT-LOOP`, §3b, slices 9 and 15 |
| HostTick v1 is replaced in place at the 0.13.0 version bump; the engine-version check refuses earlier blobs and snapshots (AGENTS.md rules 9 and 10). | `EVT-ITERATE`, `EVT-SNAP`, slice 13 |
| An exceeded event budget is a typed refusal that names the gap, with one host call that re-anchors time. | §4 |
| Which blocks are evaluated at an internal instant is decided by the event-scheduling design note, both options costed against the G36 corpus. | `EVT-SNAP`, slice 10 |
| A pulse reads true at frame `k` if it fired at any instant since the previous frame; blocks inside the sequence see the exact instant. | `PULSE-FRAME` |
| The PID integral takes the exact held-input closed form, built once with the input-hold change, with no interim step. | `INPUT-HOLD`, slice 12 |
| Engine-owned classes use the class-path prefix `OpenControlEngine` and the export namespace `urn:oce:ext#`. | §5 |
| Declared enumerations: literals are identified by name; hosts get one-based ordinals in the order the document lists the literals; built-in types keep source order; the missing ordinal is reported upstream. | §5 |
| "The order the document lists" is the order of the literal nodes in the serialized `@graph` array, documented as carried by the document. The export writes literals in table order. Where a document carries an explicit ordinal, the engine reads it in preference, and the upstream report asks for one. | §5 |
| Enum-typed connectors and partial arrays: corpus check, then refuse both. | slice 4 |
| Block-wise hold with the exact PID lands before event iteration (order A), decided on the measured exposure. | §6, slices 12 and 13 |
| The Library redesigns its pulse-averaging event counters first ([open-control-library#260](https://github.com/jscott3201/open-control-library/issues/260)), and that blocks event iteration. | §6, slice 13 |
| Until the loop solve lands, every feedback loop through continuous blocks is refused at load, including integrator loops that load today. | §3b, slice 12 |
| A loop closed only through an enabled `LimitSlewRate` stays refused. This is the note's reading of §7.16, to be checked against OpenModelica in the loop-solve design note. | `FT-EXTRA`, §3b, slice 9 |

This note proposes; it changes no code, golden or published claim.

## 1. Method and limits

| Read | What |
| --- | --- |
| Public specification | The OBC CDL chapter (§7) and CXF chapter (§8) as published at obc.lbl.gov on 2026-12-17, and their source `specification/source/cdl.rst` in `lbl-srg/obc` at `1e7d48c6` (2026-11-19). The two agree on every clause cited here. The source adds a `start` attribute to the four predefined types and says the Standard's committee is reviewing it; this note does not act on it. Section numbers are OBC's. |
| Not read | The text of ANSI/ASHRAE Standard 231-2026. The project has read its table of contents only ([CDL coverage](../cdl-coverage.md#the-standard-this-page-measures-against)); nothing here is a claim about the Standard. Quotations from the OBC text are paraphrased. |
| Elementary blocks | The vendored Buildings sources (pin `a131864`) of `Pre`, `MovingAverage`, `LimitSlewRate`, `Derivative`, `Ramp`, `TimerAccumulating`, `FirstOrderHold` and `G36.Types.HeatingCoil`, and for `TABLE-PERIOD` of the three `TimeTable` sources; the vendored modelica-json translation of `HeatingCoil` and `CXF-Core.jsonld`. |
| Engine docs | [Execution profile](../execution-profile.md) (every rule and all 17 `DVG-` entries of `crates/oce-conformance/tests/fixtures/known_divergence/register.json`), [CDL coverage](../cdl-coverage.md), [CXF composite subset](../cxf-composite-subset.md), [CXF round trip](../cxf-round-trip.md), [host responsibilities](../host-responsibilities.md); the PID note of [#1153](https://github.com/jscott3201/open-control-engine/pull/1153) on its branch. |
| Engine code | `oce-graph`: `topo.rs`, `tick.rs`, `events.rs`, `blob/encode.rs`, `blob/decode.rs`. `oce-blocks`: the `Block` trait, `dynamics.rs`, `math.rs`, `reals_integrator.rs`, `pid.rs`, `reals_moving_average.rs`, `reals_filters.rs`, `reals_ramp.rs`, `logical_timing.rs`, `discrete*.rs`. `oce-model`: `enumerations.rs`, `types.rs`. `oce-cxf`: `resolve/specialize.rs`, `resolve/value_types.rs`, `export.rs`. `oce-validate`: `rules/unify.rs`, and for `TABLE-PERIOD` `rules/params_flattened.rs`. `oce-expr`: the crate header. |
| Corpus | The 47 G36 fixture documents under `crates/oce-cxf/tests/fixtures/g36/`, the 46 vendored modelica-json documents, 173 other tracked CXF documents of this repository, and the 688 documents of `open-control-library` at `d660aa3`: scanned by class name, for loops as §3b describes, and for pulses reaching continuous inputs as §6 describes. |

Not done: a fresh equation-by-equation audit of all 133 elementary classes (the per-class goldens
and OpenModelica pilots own that), any run of code or of OpenModelica other than the runs that
`TABLE-PERIOD` cites (on #1402 and #1421), and any CXF dialect question that is not an execution or load-acceptance divergence (§6 lists those it found, for #1137 and
#1138).

**The reference (owner ruling).** A host frame is a sampling instant, and the host's inputs hold
between frames. Each block treats its own inputs as held between consecutive evaluation instants
at their **settled** values, the values after event iteration at the instant, and computes its
exact response to that held input. Evaluation instants are the frames plus the internal event
instants of `EVT-SNAP`; which blocks those instants evaluate is slice 10's decision.

A continuous block fed by a host input, a constant, or a discrete block whose output holds between
its instants is then exact. Every `Discrete.*` class holds except `FirstOrderHold`, whose output is
linear in time between samples. A block fed by another continuous signal in an open chain, or by a
`FirstOrderHold`, sees that signal held, first order in the step (`CT-CHAIN`). A loop closed through
continuous blocks only is solved as one system (`CT-LOOP`).

A divergence is **Tier 2** only when a sampled host cannot avoid it under this reference. Engine
resource limits are listed separately, and so is a line of the source that contradicts its own
message, where the engine does what the message says; everything else is **Tier 1**.

## 2. The divergence table

Sizes: S (a few days), M (a PR of a week or two), L (several PRs), XL (a milestone stream).

### Tier 1: ours to fix

| Id | OBC | CDL says (paraphrased) | Engine does | Where | Resolution | Size |
| --- | --- | --- | --- | --- | --- | --- |
| `BLK-ATOMIC` (#347) | §7.16 | Only the graph from inputs to the outputs that *directly* depend on them must be acyclic. | Fires each block whole. Feedback from one output into an input that output does not depend on is refused as `block-algebraic-loop` (12 classes under given parameters, among them P-mode `PIDWithReset`). | `topo.rs` `block_order_kahn`; [coverage](../cdl-coverage.md#atomic-block-firing-refuses-some-cdl-legal-feedback) | Per-output firing groups, only in the components where today's block order fails (§3). | M |
| `FT-EXTRA` (closed for `MovingAverage` by #1212) | §7.16, §7.6 | `MovingAverage` never feeds through (`u = der(mu)`; `y = 0` at the start). `LimitSlewRate` feeds through when the parameter `enable` is false (`y = u`). When it is true, its initial equation `y = u` is a direct dependence at the first instant. §7.16 requires the graph of direct dependences to be acyclic and does not limit it to later instants; reading it to cover the first instant is this note's reading (ruling), to be checked against OpenModelica in slice 9. | Declares `u → y` feedthrough for `LimitSlewRate` at every instant. `MovingAverage` declares none since #1212: it emits 0 at the first frame and then the mean of its state, and a loop through it alone is refused as `continuous-loop`. Before, it declared the edge and the loop was an `algebraic-loop`. | `reals_moving_average.rs`, `reals_filters.rs` (`feeds_through`) | `MovingAverage`: drop the edge. Its loops become continuous loops, refused at load until slice 15 solves them (slice 12). `LimitSlewRate`: keep the edge in both modes, so its schedule never depends on `enable`, and a loop closed only through it stays refused as algebraic. Frame 0 runs the one frozen order, with `u`'s producer first. An enabled block emits `y(0) = u(0)` there and reads only its held input at later frames (`INPUT-HOLD`). `Ramp`, `Derivative` and the PID family feed through upstream too and are correct. | M |
| `INPUT-HOLD` (closed for all eight classes: `IntegratorWithReset`, `MovingAverage` and `TimerAccumulating` by #1212, `Derivative`, `LimitSlewRate` and `Ramp` by #1213, `PID` and `PIDWithReset` by #1214) | §7.6; the reference of §1 | Same response as the elementary block for the same inputs and state. Under the reference, an interval's input is the settled value at its start. | The eight classes hold `u(k−1)` over the interval that ends at frame `k`, as the resolution says, with the single-pass value of the frame as the held one until event iteration lands (`EVT-ITERATE`). The rest of this cell describes the engine before that. It credited each frame's input to the interval *before* it, or stepped it implicitly with that input. `IntegratorWithReset`, the PID integral and `MovingAverage`'s integral took an explicit sum of `u(k)·(t(k) − t(k−1))`. `Derivative` and the PID derivative filter took an implicit step on `u(k)`. `LimitSlewRate` and `Ramp` took an implicit one-pole step, then a per-frame clamp. `TimerAccumulating` counted an interval only when `u` was true at both ends, so it dropped the last interval of each true run; upstream `yAcc = pre(y)` keeps it. Under held inputs the integrators trail by one frame of input after the start and after each reset, and `MovingAverage`'s window shifts one frame. | `dynamics.rs`, `reals_integrator.rs`, `pid.rs`, `reals_moving_average.rs`, `reals_filters.rs`, `reals_ramp.rs`, `logical_timing.rs`; [profile](../execution-profile.md#events-on-a-boolean-input) | Store each input's settled value at an evaluation instant. At the next instant, once the step is known, advance over the interval with it, in closed form. A converted pulse has settled to false and adds nothing. Before slice 13 lands, the only value available is the frame's single-pass value. It differs from the settled one wherever a pulse, a sample or a `Pre` output reaches the input: a converted pulse is still true, and a `Pre` output still holds the previous frame's input. It also differs in the fallback cones `EVT-ITERATE` lists. Slice 12 stores it in the interim (ruling, order A; exposure in §6). The integrators, `MovingAverage` and `TimerAccumulating` take a sum, `Derivative` and the derivative filter `exp(−h/T)`, and `LimitSlewRate`, `Ramp` and the limited PID integral per-regime forms with switches inside the frame (below). The state layout changes (AGENTS.md rules 9 and 10). | L |
| `CT-LOOP` | §7.16, §7.6; OBC advises breaking an algebraic loop with a delay or an integrator | A loop closed through an integrator or other continuous block is one continuous system. | Steps each block alone, which is an explicit step of the loop. An integrator fed back through a gain `−a` becomes `x(k+1) = (1 − a·h)·x(k)` and diverges for `a·h > 2`, today and under block-wise hold alike. | `tick.rs` (the update pass) | Solve each such component jointly over each step (§3b). Until that lands, refuse such loops at load (slice 12). | L |
| `EVT-ITERATE` (`DVG-000003`, `006`, `007`, `009`, `012`) | §7.16, §7.2; `Pre.mo` | Computation at an instant takes no time. `Pre` delays by one *event iteration*, and iteration continues until `u = pre(u)`, so after the instant `y = u`. | `Pre` delays a whole frame. A cone holding a `Pre`, a data cone carrying a converted pulse, or a two-input consumer with a fallen-back input keeps the rising edge. A `Pre` loop that never settles is accepted and alternates each frame with no diagnostic. The appended `w`/`s` inputs and the cone classification approximate the iteration for stateless cones only. | `tick.rs`, `events.rs`; [profile](../execution-profile.md#cdllogicalpre), [boundary](../execution-profile.md#conformance-boundary) | Bounded fixed-point iteration of discrete state at each evaluation instant: `Pre` settles within the instant, and the settled-value rule's hidden inputs and fallbacks retire. Non-convergence within the bound is a typed frame refusal. This replaces HostTick v1 in place. | XL |
| `EVT-SNAP` (`DVG-000004`, `005`, `013` second cause, `016`) | §7.16; `sample`, `when time >= …` in the block sources | Time events happen at their own instants. | Every internal time event inside a frame interval is applied at the frame, with the frame's inputs. Several sample instants in one frame fire once. An instant at 1.4 s samples `u(2 s)`. A deadline between frames lands at the next frame, and a class that re-arms from its firing (`Stage` at the top stage) re-arms from the frame time, so the lag accumulates. | [Pulses on an event input](../execution-profile.md#pulses-on-an-event-input), [`Integers.Stage`](../execution-profile.md#integersstage) | Process every internal time event in the **open** interval `(t(k−1), t(k))` in time order, with the inputs held from frame `k−1` and the `EVT-ITERATE` iteration at each, then frame `k`. Instants merge and attach to a frame by the band of §4, a per-frame budget bounds the work (§4), and slice 10 decides which blocks an internal instant evaluates. Supersedes #1027. | XL |
| `ENUM-CLOSED` | §7.4.1.5; CXF §8.2 | A document may declare `type E = enumeration(…)` with distinct literals; CXF has `EnumerationType`. | A closed table of 18 rows; any other enumeration is `unknown-enum-type`. Export defers every enum-carrying block and its downstream cone (83 of 213 blocks of `cooling_only_controller`). | `oce-model/src/enumerations.rs`; [coverage](../cdl-coverage.md#enumerations-and-constant-packages), [round trip](../cxf-round-trip.md#the-deferral-trap) | §5. | L |
| `GUARD-SUBSET` (#1156) | §7.7.4, §7.7.1 | A conditional instance's `if` takes a Boolean parameter expression: for Booleans `and`, `or`, `not` and `fill(..)`; for Reals and Integers the basic arithmetic (printed `+, -, *, -` in the published text; the source lists `/`), the relations and the Table 7.2 functions. | **Closed by GitHub #1182** for every §7.7.1 form: a guard is evaluated by the parameter evaluator over its owner's grounded scope, and anything else is refused with a typed code. Before it, only a Boolean parameter, `!parameter`, `and`/`or` of those and enum `parameter == literal` were decided. `==`/`<>` on a Boolean, String or Real operand, which the evaluator also read, are refused in `oce-expr` for bindings and guards alike since #1186 (owner ruling of 2026-12-17; the corpus check found no document using one), leaving enumeration equality within one type, which the reference library guards with, as the one accepted relation beyond the text (two different enumeration types are refused in `oce-expr` too since #1192). Still open: bare `pi`, `eps`, `small` and `inf` hide a parameter of that name (#1184); String escapes differ from Modelica (#1185); a leaf's guard does not see a member bound to an enclosing parameter (#784); `oce-author` still checks the old subset (#1183). No divergence-register entry, execution-profile passage or golden covers it. | `resolve/guard_expressions.rs` | Done for the §7.7.1 forms; the open items are tracked on their issues. | S |
| `EXPR-ARRAYS` | §7.4.4, §7.7.2 | Matrix literals `{{…},{…}}`, multi-iterator comprehensions, `fill(1, 3) + {0, 1, 2}` (the section's own example), `cat` along any dimension, `size(A, i)`. | The evaluator refuses 2-D constructors, multi-subscripts, multi-iterator comprehensions, element-wise array arithmetic, `cat` beyond dimension 1, `size(A, 2)`, multi-extent `fill` and slicing. A CXF document that preserves expressions (the default under CXF §8.6) fails there. | `oce-expr` crate header | Implement the 2-D subset under the existing fuel and size budgets. | M |
| `ARRAY-STRUCT` (#369) | §7.4.4, §7.8, §7.10; CXF §8.6 | Connectors, instances and parameters may be vectors or matrices; CXF may preserve or flatten them. | Refuses array connectors and instances (`composite/array-connector`, `/array-instance`), array parameters on a composite (`composite/array-parameter`) and vector-port instance derivation. | [CXF composite subset](../cxf-composite-subset.md), Rules 5 and 7 | With the CXF stream: expand preserved arrays at load to the flattened form §8.6 defines. | XL |
| `CROSS-DOC` (#369) | §7.12; CXF §8.5 | A sequence instantiates library composite blocks defined in their own classes. | Loads one self-contained document. 37 of 44 vendored modelica-json translations fail, for this reason or for `ARRAY-STRUCT`. | [coverage](../cdl-coverage.md#the-engine-does-not-read-modelica) | With the CXF stream: #1137 decides whether raw translator output is a load target. | XL |
| `TRUEHOLD-NS` | §7.6 | The elementary set is the CDL library; users add blocks as composite or extension blocks, never as elementary ones. | Registers `CDL.Logical.TrueHoldWithReset` (absent from the Buildings pin and from CXF-Core) with a local `u`/`clr` interface. | `logical_timing.rs`; [registry note](../cdl-coverage.md#the-elementary-block-registry) | Move to `OpenControlEngine.Logical.TrueHoldWithReset` (§5). | S |
| `ENUM-CONNECTOR` (extension) | §7.8 | Connectors are Boolean, Integer or Real only. | Types a connector whose `isOfDataType` names an enumeration as an enum connector. No corpus document has one. | `resolve/value_types.rs` | Corpus check, then refuse (ruling). | S |
| `PARTIAL-ARRAY` (extension) | §7.4.4 | There is no spelling for a partial array. | Fills elements a document omits with the class default. | [coverage](../cdl-coverage.md#port-names-are-an-engine-contract) | Corpus check, then refuse (ruling). | S |
| `VARPULSE-ROUND` (#1179, resolved) | §7.6 | Same response as `VariablePulse.mo`, which rounds each cycle start `k·period` to six decimals. | Rounds each cycle start as the source does (#1179). Before, it did not, and a start could differ by up to 5e-7 s. | [Pulse lattice](../execution-profile.md#pulse-lattice) | Rounded as the source does, inside the lattice rule. | S |
| `NEG-CLOCK` | §7.6 | Same response at any clock value. | On a clock running toward zero the tolerance unit shrinks. `TimerAccumulating` can show `passed` true, false, true. `Proof`'s inner timer needs steps of four units in the last place. Both limits were accepted by the lead session, not by an owner ruling. | [Dwell expiry](../execution-profile.md#dwell-expiry) | Take the tolerance scale from `max(abs(t), abs(t0))`, with `t0` the clock at the first frame, stored, as `MovingAverage` does with its stored start time. This changes the state layout of `TimerAccumulating` and `Proof`. | S |
| `PARAM-RESEED` (#1135) | §7.4.2, §7.7.1 | The two clauses disagree. Under §7.4.2 a parameter changes only by stopping execution, setting a value and restarting. Under §7.7.1 a non-structural parameter may change at run time. | `resume` re-seeds every block's state. That conforms under §7.4.2 and not under §7.7.1. | `oce-api` lifecycle | Open on #1135: reset everything, or carry the state of every block whose layout is unchanged. Carrying state needs slice 11. | M |

**The PID under block-wise hold (ruling: exact form, built once with `INPUT-HOLD`).** With the
error `e` held, the derivative filter decays exactly toward `e`, with time constant `Td/Nd`. The
integral is a closed form in each regime:
- Inside the limits, the controller output `w = P + D + I` is the integral's ramp of slope
  `(k/Ti)·e`, plus the filter's exponential if the derivative term is active.
- At a limit `L`, the integral approaches its fixed point with time constant `Ti·Ni`, so `w` is a
  constant plus one or two exponentials.
- When `Ti·Ni` equals the filter's `Td/Nd`, the two exponentials coincide and the piece takes the
  form `(a + b·t)·exp(−t/τ)`. That resonant case needs its own formula, and the two-exponential
  form needs a cancellation-free variant near it.

Either way, `w` has at most two crossings of a limit inside one regime piece and one extremum, and
the extremum has a closed form.

(Built in #1214 by the [step note](pid-held-input-step.md)'s listing. The hold note proved at most
four switches in a step, so there is no `SWITCH-CAP`.)

Switch handling:
- **PI:** leaving a limit takes a `log` and reaching one a division, and one frame holds at most
  two switches.
- **With a derivative term:** entering and leaving are both transcendental. The engine brackets
  each crossing at the extremum and finds it by bisection with a fixed iteration count. A fixed cap
  on switches per step (`SWITCH-CAP`, with its sub-stepping and recovery) stands until slice 7's
  note proves a bound.

Costs:
- `exp` and `log` from the pinned pure-Rust `libm` (already called in `reals_transcendental.rs` and
  `psychrometrics.rs`);
- new numeric-probe expression sites.

This replaces option (a) of #1153, the backward-Euler step in
`docs/design/pid-anti-windup-discretisation.md`. No corpus instance has a derivative term.

### Tier 1, deferred past 1.0 (owner ruling)

| Id | CDL | Engine under block-wise hold | Residue bound | Later fix |
| --- | --- | --- | --- | --- |
| `CT-CHAIN` | §7.6, §7.2: a chain of continuous blocks is one continuous system. | In an **open** chain, a block fed by another continuous signal sees that signal held at evaluation instants. An open chain is one that forms no loop through continuous blocks; loops are `CT-LOOP`. The upstream signal can be an integrator, filter or PID output, a `FirstOrderHold` (one G36 fixture, `multizone_vav_supply_fan`, feeds one into `PIDWithReset.u_s`), `Sources.Ramp`, `Sources.Sin`, `Sources.CivilTime` (the model clock), or a `Sources.TimeTable` with linear segments. | The held input is off by at most `L·h` over a step `h`, where `L` bounds the upstream signal's rate of change. A downstream block with input-to-output gain `G` is off by at most `G·L·h`. `G` is 1 for `LimitSlewRate` and `Ramp`, `2·abs(k)/T` for `Derivative` (the L1 norm of its impulse response), and for the PID `k/r` on the proportional path and `2·k·Nd/r` on the derivative path. An integrator of gain `k` drifts by at most `k·L·h·τ/2` over a horizon `τ`, and the PID integral likewise with gain `k/(Ti·r)`. The error is first order in `h`. These bounds hold for open chains only. | Integrate each chain jointly, as `CT-LOOP` does for loops. |
| `ZERO-CROSSING` | §7.16: a crossing of a continuous signal is a state event at the crossing. | A comparison on a continuous signal (a `Greater` on an integrator output, a `Hysteresis` on a filter) sees a crossing between instants at the next evaluation instant. | Up to one step `h` late. | Locate crossings per regime in closed form, or by root finding. Stays deferred unless the loop design (§3b) needs crossings inside a component. |

### Tier 2: inherent to a sampled host

| Id | OBC | Divergence | Why a sampled host cannot avoid it | Bound or refusal | Resolution | Size |
| --- | --- | --- | --- | --- | --- | --- |
| `INPUT-AT-FRAME` (`DVG-000011`) | §7.16 | An input change between frames is seen at the next frame. | The host supplies inputs only at frames. | At most one frame period late. | Keep, documented as the reference of §1. | S |
| `ORDER-AT-INSTANT` (`DVG-000013` first cause) | §7.16 | Host inputs of frame `k` take effect at the instant `t(k)` together with any internal event there; a reference table can change just after the instant. | One input vector per instant. The engine receives identical inputs for the two drivings OpenModelica tells apart. | Exact under the stated convention. | Keep `DVG-000013` open as a convention, not a defect. | S |
| `PULSE-FRAME` (ruling) | §7.16 | The host sees a value that lasts no time for one frame (rule below). A level that changes and changes back between two frames, holding for a nonzero time, is a sampled level, and the host sees only frame values. | Outputs exist only at frames, and a value that holds for no time has no sample. | Reported at most one frame late. Several pulses in one interval show as one. | Slices 13 and 14. | S |
| `SIMULTANEOUS` | §7.16 | Changes of two host inputs inside one frame interval are simultaneous (`And(Change(a), b)` fires). | The host samples both at the frame. | Frames shorter than the time between source changes remove it. | Keep. | S |
| `TIME-DOMAIN` | §7.4.1.1 | Non-finite, regressing or out-of-range times are refused, and so is a `Stage` whose `t + holdDuration == t`. | The clock is a host-supplied binary64. | Typed refusals (`TimeRegression`, `TimeOutOfRange`, the `Stage` clock rule). | Keep. | none |
| `TIME-TOLERANCE` | §7.4.1.1 | A dwell, pulse edge or sample instant can act up to `1e-9·d + 4 ulp` early, and a first frame just after an instant fires (owner ruling of 2026-12-01). | Frame instants such as `k·0.1 s` are not binary64 numbers. | The documented tolerance. A host clock built by adding the period drifts past it; supplying exact instants is a host obligation. | Keep; see §4. | none |
| `REPEAT-TIME` | §7.16 | Each call is a new instant, even at an equal time. | The host decides what an instant is. | Documented. Under `EVT-ITERATE`, a repeat with unchanged inputs leaves the settled discrete state unchanged. | Keep. | none |

**Evaluation at an internal instant (ruling: slice 10 decides).** The two options, to be costed
against the G36 corpus:
- **Every block.** Simple and uniform. Every continuous block's step is split at every instant, so
  an unrelated sample trigger changes results elsewhere: in open chains, by changing the held
  staircase; in exact closed forms, in the last bits, since `exp(−a)·exp(−b)` need not round as
  `exp(−a−b)`. Cost grows with blocks times instants.
- **The event's cone only.** The cone is the event's downstream blocks, plus a read of the upstream
  values they need. Results stay local, so adding a block cannot move results elsewhere. An
  upstream continuous block is read at the instant through its closed form, without committing a
  split step. The plan needs cone sets, derived at decode like today's event plan. Cost follows
  the cone.

**Pulse report (ruling, defined generically).**
- **What the host sees.** At frame `k` every output reports its settled value `s(k)` at `t(k)`,
  with one exception. If `s(k)` equals `s(k−1)`, and at an evaluation instant in `(t(k−1), t(k)]`
  the output reached during iteration a value different from `s(k)` and left it again within that
  instant, it reports the latest such value.
- **Levels win.** When `s(k)` differs from `s(k−1)`, the output reports `s(k)`, even if a
  transient preceded the change. So an Integer or Real output can never show a transient in place
  of a new settled level (`1`, then `2` for no time, then `3` reports `3`).
- **Cost.** One transient slot and a flag per output connector that can change more than once in
  an instant (downstream of a pulse, a sample or a `Pre`), classified at load. A snapshot carries
  them with the last report.
- **What it covers.** `Change`, `Edge` and samples (a true pulse), their negations (`Not(Change(x))`
  reports false), and their conversions (`BooleanToReal` of a pulse reports 1.0).
- **Inside the model.** Blocks read the iterates at each exact instant and the settled values
  between instants; the report changes only what the host sees.
- **Outputs.** `get_output` and watches return the reported values.
- **Snapshots.** A snapshot stores the settled state and the last report. Restoring returns the
  same report and never re-fires it: the next frame reports only what happens after the restored
  time.
- **Replay.** The replay record carries the reported values.

### Engine resource bounds

These are limits of a bounded embeddable engine, not CDL semantics and not forced by sampling. Each
one has a typed refusal or a documented error bound.

| Id | Limit | Bound or refusal |
| --- | --- | --- |
| `MA-COALESCE` | `MovingAverage` keeps `clamp(2·⌈δ⌉, 2048, 131072)` checkpoint slots, sized at build, because the frame period is known only at run time. A block built for a declared frame period `p` keeps `min(that count, max(8, ⌈2δ/p⌉ + 1))` ([declared frame period](declared-frame-period.md) §2); a host declares it for its engine. Frames closer than `2r` coalesce, where `r = δ/slots` for the count the block keeps: at most 0.5 s for `δ ≤ 65536 s` with no declared period, and below `p/2` where a period made the count smaller. | `y` moves by at most `r·range/(2δ)`, which is `range/(2·slots)`, for an input spanning `range` over the coalesced gap: at most 0.025 % of `range` with no declared period, and 6.25 % at 8 slots. The first coalesce warns once. |
| `ITERATION-BOUND` | Event iterations per instant (`EVT-ITERATE`). | Typed frame refusal. A `Pre` loop that never settles therefore loads and refuses every frame, as a Modelica tool stops on the same model. No retry helps, and settling cannot be decided at load in general, so the load report lists every `Pre` loop. |
| `EVENT-BUDGET` | Merged internal instants per frame (`EVT-SNAP`). | Typed refusal and re-anchoring (§4). |
| `SWITCH-CAP` | Regime switches per step in a PID with a derivative term, or in a nonlinear loop component. | The step is first halved, up to a fixed depth, with the cap applying per sub-step; the split is the same on every target. Beyond that, a typed frame refusal. The host recovers by shorter frames, or by `reanchor` over the interval and a resubmit (§4). |
| `LOOP-SOLVE` | Iterations of the bounded solve for a nonlinear loop component (§3b). | The same sub-stepping, refusal and recovery as `SWITCH-CAP`. |

### Deliberate differences from a line of the source

Here the engine does what the source's own message says, and not what the line computes.

| Id | Source, as written | Engine does | Why the engine's form | Evidence | Resolution |
| --- | --- | --- | --- | --- | --- |
| `TABLE-PERIOD` ([#1402](https://github.com/jscott3201/open-control-engine/issues/1402)) | `Integers/Sources/TimeTable.mo`, lines 106 to 108, asserts `period-table[1,end] > Constants.small` under the message that the last time stamp must be smaller than the period. **The index:** `table[1,end]` is the last column of the first row, an output value and not a time. **The scale:** the line leaves out `timeScale`, which the time stamps carry (lines 32 to 35). So the source accepts a last time stamp equal to the period or beyond it, and refuses a valid table whose first row ends in a value as large as the period. | Refuses a table unless `period` exceeds its last time stamp times `timeScale`, with `parameter-out-of-range`, at a load and at a parameter change alike. That is the corrected line, `period - timeScale*table[end,1] > small`, with the product rounded to `f64`. The engine and the corrected line both refuse a last time stamp equal to the period; the source as written accepts it. | The message names the last time stamp, and the lookup (lines 67 to 80) compares the scaled time stamps, less a tolerance of 1 µs, with the time inside one period. No output value enters it. The block's documentation says nothing about the last time stamp and the period. The index alone is not enough: 30 h in a period of 86400 s would still pass. | Two runs. The one on #1402, in OpenModelica 1.27.1 with four models of the Integers class: a last time stamp of 100 s in a period of 50 s, and one of 30 h in 86400 s, are accepted; a first row that ends in 100, in a period of 50 s, is refused. The one on [#1421](https://github.com/jscott3201/open-control-engine/pull/1421), in the same version, has the edge cases below. The `TimeTable.mo` of both runs is byte-identical to the vendored one at the pin. `crates/oce-validate/src/rules/params_flattened.rs`; `crates/oce-api/tests/time_table_period.rs` pins the engine's side. | Keep (decision of 2026-12-29). The report to the source's maintainers is pending. |

`TABLE-PERIOD` affects two classes: `CDL.Integers.Sources.TimeTable`, and
`CDL.Logical.Sources.TimeTable`, which holds an instance of the Integers block with the same `table`,
`timeScale` and `period` (`Logical/Sources/TimeTable.mo`, lines 22 to 26) and so gets its assert. An
output of a Logical table is 0 or 1, so there the source refuses a valid table only at a period of
1 s or less; that follows from the text, and neither run has a Logical model.
`CDL.Reals.Sources.TimeTable` is not affected: it has no `period` and no such assert. With
`Periodic` extrapolation, its default, its cycle is the scaled span from the first time stamp to the
last (`Reals/Sources/TimeTable.mo`, lines 8, 27 to 30, 57 and 58).

The edge cases, for the Integers class (tables with a period of 50 s and `timeScale` 1 unless said):
- **A row at or beyond the period, in the source as written.** The lookup takes a row when
  `tS >= x[i]-1E-6` (line 75), with `tS` below the period. By that text, in exact arithmetic, a row
  1 µs or more beyond the period is never output, and a nearer one only in the last microsecond of the
  period. Run: `[0,1; 50,2]` is accepted and gives 1 from time 0 to 170 s; started at 49.9999995 s, it
  gives 2 until 50 s and then 1.
- **The corrected line at the exact boundary** can depend on whether the compiler contracts the product
  and the subtraction into one operation with a single rounding. Run: with `[0,1; 0.027777777777777776,2]`,
  `timeScale` 3600 and a period of 100 s, the product rounds to 100, and a copy of the block with the
  corrected line was accepted on arm64 and refused there with `-ffp-contract=off`. The engine rounds the
  product first and refuses.
- **The corrected line checks the last row only**, and the source has no assert that times do not
  decrease (read). Run: `[0,1; 100,2; 10,3]` is accepted by the source as written and by the corrected
  copy, and 2 is not output from 0 to 120 s. The engine refuses decreasing times by another rule.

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

Counts: **17 Tier 1, 2 Tier 1 deferred past 1.0, 7 Tier 2, 5 resource bounds, 1 deliberate
difference from a line of the source, 1 Tier 3.**

## 3. Scheduling proposal for #347

**Rule.** BUILD runs today's block-level sort first. When it succeeds, the schedule is the one
built today, bit for bit. Only when it fails does BUILD split blocks into **firing groups**: those
of each strongly connected component of the emit-before graph that has more than one block or a
self-loop.

A firing group is the set of outputs `j` that share the input set
`D(j) = {i : feeds_through(i, j)}`. The sets are taken for algebraic blocks too, so an input in no
`D(j)`, such as P-mode `PIDWithReset.trigger`, orders nothing. Groups are numbered by their lowest
output index. A Kahn sort over firings gives the order, keyed by (declaration order, group number).
Merging only equal `D` sets cannot close a cycle that the connector-level sort did not already
refuse, so after the split the only load refusal left is the true `algebraic-loop`.

**Occurrence rule, shared by encoder and decoder.** Walking the schedule, the `j`-th occurrence of
a split block is its lowest-numbered unfired group `g` such that, for every input in `D(g)`, the
producer driving it has fired: the producing block, or the producing group if that block is split.
A host input or a parameter counts as fired. The
encoder's key always pops that group, so every schedule it writes obeys the rule. The decoder
applies the rule, then checks emit-before for every firing.

Example: in a `RealExtractSignal` with `extract = {2, 1}`, `y[1]` reads `u[2]` and `y[2]` reads
`u[1]`. With `y[2]` wired back to `u[2]`, the first occurrence is `y[2]`'s group, because `y[1]`'s
group waits on `u[2]`. That self-loop is refused today.

| Concern | Effect |
| --- | --- |
| Execution | A firing gathers the block's inputs and stores only its group's outputs. Inputs whose producers have not fired still hold the previous value, which no output of the group reads. Only the twelve split-capable classes can be split; each implements a masked step that computes, probes and warns for its group's outputs alone, and no other class needs one. The update pass is unchanged: once per stateful block, after every firing. |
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

## 3b. Loops cut only by continuous blocks (ruling; sketch for slice 9's design note)

**The class.** Take the graph of Real connectors with three kinds of edge:
- every connection;
- every feedthrough pair of a block;
- the state edge `u → y` of each continuous class without feedthrough: `IntegratorWithReset` and
  `MovingAverage` (after `FT-EXTRA`).

An enabled `LimitSlewRate` keeps its feedthrough edge (`FT-EXTRA`). Inside a component that has
another state it is a nonlinear member; a loop closed only through it is algebraic.

A discrete delay contributes no edge: the `Discrete.*` classes (`UnitDelay`, the samplers,
`ZeroOrderHold`, `FirstOrderHold`, the triggered classes), and every Boolean or Integer connector,
which is how `Pre` loops are cut. A strongly connected component that contains a state edge is a
**continuous loop**; one without a state edge is an algebraic loop, refused today.

A loop with a discrete delay on it is a sampled-data loop and stays explicit. Block-wise hold is
exact there when the delayed value is piecewise constant between the delay's instants. That holds
for every `Discrete.*` class except `FirstOrderHold`, whose output is linear in time, so a loop
through it carries the `CT-CHAIN` bound. No corpus document has such a loop; the one G36
`FirstOrderHold` that feeds a continuous block is on no loop.

| Topic | Proposal |
| --- | --- |
| Linearity | A per-class flag in the registry, not a list in this note. A class flagged linear is linear and time-invariant between events and supplies its matrices: gains, sums, routing (a `Switch` whose control holds between instants), `IntegratorWithReset`, `Derivative`. Every other class makes its component nonlinear. |
| Linear component | Its states `x` satisfy `x' = A·x + B·v`, with `v` the held inputs entering the component. One step is the matrix exponential of the augmented matrix `M = [[A, B·v], [0, 0]]·h`, by scaling and squaring with Padé degree 13. The scaling `s` is read from the exponent bits of `‖M‖₁/θ₁₃` (`θ₁₃ ≈ 5.37`), which is deterministic. Only `+ − × ÷` run (no `libm`, no fused multiply-add), in a fixed operation order, so the result is bit-identical on every target. It is deterministic, not exact: the Padé approximant's backward error is at most the unit roundoff (Higham, 2005), and rounding in the evaluation and the `s` squarings adds error that grows with `s`. Slice 9's note states the combined bound. Cost is `O(n³)` per component per step, for `n` states. Unlike the explicit step, the propagator of a stable `A` stays stable at every `h`. |
| Nonlinear component | Piecewise-linear members (a PID's output limiter, `LimitSlewRate`, `Ramp`, a `Limiter`, `Max`/`Min`) allow **per-regime linear pieces**: each piece is a linear component, but crossings must be located inside the component, and only this choice brings forward the part of `ZERO-CROSSING` confined to it. Smooth nonlinear members (`Multiply`, `Divide`, the transcendental classes) have no such pieces and take **a bounded implicit solve** (backward Euler or trapezoidal, with Newton iterations capped): stable at every `h` and second order at best. The note picks per component kind. Both end in `SWITCH-CAP` or `LOOP-SOLVE`. |
| `MovingAverage` in a loop | Linear but time-varying, so the constant-input exponential does not apply. Over a step no longer than `δ`, its delayed integral `mu(t − δ)` is known history and enters as a time-varying forcing (method of steps), read from checkpoints. During warm-up its divisor `time − tStart + 1e-3` varies with time as well. A longer step is split into pieces of at most `δ`. Slice 9's note picks the method, for example the bounded implicit solve. |
| Initial instant | No constraint is left to solve. Each state edge has no feedthrough at any instant (`MovingAverage` emits `y(0) = 0`), and an enabled `LimitSlewRate` keeps its edge, so frame 0 runs the frozen emit order like every other frame. |
| Finding and encoding | Tarjan's algorithm at BUILD over the graph above, with components ordered by their lowest block declaration index. The emit order is unchanged, because state edges cut every component's feedthrough cycles. The states advance jointly over `(t(k), t(k+1)]` at the start of frame `k + 1`, once the step is known (slice 11), in place of block by block; the state words stay per block. The decoder re-derives the components from the feedthrough map and the class kinds, so no blob byte is added. The load report lists each component and whether it is linear. |
| Before slice 15 (ruling) | Every continuous loop is refused at load with a typed code, from slice 12 until slice 15 solves it. That covers `MovingAverage` loops, which `FT-EXTRA` lets past the feedthrough check, and `IntegratorWithReset` loops, which load today with the explicit step. No corpus document has either. Slice 12 lands before slice 9's note exists, so the class definition above is what binds its refusal. |
| With #347 | Components live on the connector graph and firing groups on emit, so the two are independent. A split routing block is linear inside a component. |
| With internal instants | A component advances over each sub-interval between the evaluation instants slice 10's rule gives it, with its external inputs held. A discrete change at an instant (a reset, a `Switch` control, a regime) applies between sub-intervals. |
| Corpus exposure | **None.** No continuous loop in 47 of 47 G36 fixtures, 46 of 46 vendored modelica-json documents, 173 of 173 other tracked CXF documents of this repository, or 688 of 688 Library documents. The PID loops of building control close through the plant, outside the sequence. |

**How the corpus was scanned.** A throwaway script, not committed, built the Real graph above for
every document:
- connections are directed by connector role and containment;
- every input-output pair of an elementary class gets a feedthrough edge (an over-approximation),
  except the state edges and `Discrete.*`;
- a class defined in another document is treated as feedthrough.

Over-approximation can only add components. The scan also gave an enabled `LimitSlewRate` a state
edge, as an earlier draft of this section did; that can only add continuous loops, so the count of
none stands. As a control, the same script with delays and Boolean
connectors kept as edges finds the known loops: `UnitDelay` trim-and-respond loops and `Pre` loops
in 6 G36 fixtures, and loops in 37 Library documents. It also finds the refusal fixtures of this
repository, including the #347 reproduction.

## 4. Time

| Divergence | From `f64`? | Guard today or proposed | Removes it? | Only integer ticks? |
| --- | --- | --- | --- | --- |
| A whole-frame dwell at 0.1 s frames ending a frame late (`DVG-000017`, resolved) | Yes | The dwell tolerance | Yes, for a host that supplies each instant to within a unit in the last place | No |
| Acting up to the tolerance early (`TIME-TOLERANCE`) | Yes | Documented bound | Bounded, not removed | No: ticks are exact only for durations that are multiples of the tick, and CDL durations are `Real` seconds |
| The ambiguity band of the periodic sample index | Yes | Deterministic band, documented | Bounded | No, for the same reason |
| Near-coincident internal instants under catch-up (`0.1 + 0.2` against `0.3`) | Yes | Merge band (below) | Yes: one deterministic instant | No |
| A host clock built by adding the period drifts | Yes (host side) | Host obligation: supply `t0 + k·p` | Yes | No |
| `NEG-CLOCK` | Yes | Stored clock scale (proposed) | Yes | No |
| `Stage` with `t + holdDuration == t`; frame time magnitude | Yes | Typed refusals | Yes (refused) | No |
| Several instants in one frame (`DVG-000004`); instants between frames (`DVG-000005`, `016`) | No: frame grid against sample grid | `EVT-SNAP` catch-up | Yes | No |
| `VARPULSE-ROUND` (#1179, resolved) | No: the engine skipped the source's rounding | Rounded as the source does | Yes | No |

**Merge band.** Each pending instant `t_j` carries a band `b_j` in seconds: the tolerance its own
source already applies at a frame, evaluated at `t_j`.

| Source | `b_j` | Today's rule |
| --- | --- | --- |
| Sample lattice, period `P`, anchor `a` | `min(1e-9·P + 4·ulp(max(abs(t_j), abs(a))), P/4)` | The [sample index rule](periodic-sample-index.md), whose unit is taken at the boundary and the anchor |
| Pulse lattice, period `P`, anchor `a`, true for `W` of each period | `min(1e-9·P + 4·ulp(max(abs(t_j), abs(a))), W/4, (P − W)/4)` | The [pulse lattice](../execution-profile.md#pulse-lattice), stated there in cells of one period |
| Dwell of duration `d` expiring at `t_j` | `min(1e-9·d + 4·ulp(t_j), d/4)` | [Dwell expiry](../execution-profile.md#dwell-expiry), with the target `t_j` |
| Anything else, such as a table breakpoint | `4·ulp(t_j)` | none |

Starting from the earliest pending instant `t_0`, every `t_j` with `t_j − t_0 ≤ b_j` joins one
instant at time `t_0`, so no source moves by more than its own band. An instant with
`abs(t(k) − t_j) ≤ b_j`, on either side of the frame, belongs to frame `k`. It is evaluated at
`t(k)` with the frame's inputs and consumed there, so frame `k + 1` does not see it again. That is
what the per-source rules do today: a frame a rounding short of an edge counts as on it, and a
first frame just after a sample instant fires.

**Event budget and re-anchoring (ruling).** Catch-up processes at most `B` merged instants per
frame. `B` is a load option with an engine default, recorded in the state manifest; slice 10 sets
the default from the corpus. A frame whose interval holds more is refused atomically, with nothing
committed, by a typed error that names the gap, for example
`EventBudgetExceeded { from: t(k−1), to: t(k), instants, budget }` (names illustrative).
Repeating the frame cannot succeed, so the facade adds one recovery call:

| `reanchor(t_a)` (name illustrative) | Contract |
| --- | --- |
| Pattern | On `EventBudgetExceeded` for the frame at `t(k)`: call `reanchor(t(k))`, then resubmit that frame unchanged. It is evaluated as an instant at `t(k)` with a zero step. |
| Accepts | A finite `t_a` at or after the last accepted frame time `t_last`, between frames, whether or not a refusal preceded it. Anything else meets the existing time refusals. |
| Does | Evaluates nothing and changes no block state word. It adds `t_a − t_last` to the driver's skipped total `g`, a run-level word that snapshots carry, and records `(t_last, t_a)` as not simulated. No block integrates or accumulates across that interval, and no instant inside it fires. |
| Gap rule | Blocks that measure elapsed time read `t − g`: timers, delays, holds, `Stage`'s dwell, `VariablePulse`'s cycle, and `MovingAverage`, whose window then spans `δ` of simulated time across the gap. These pause. Schedules CDL defines on absolute `time` read `t` and resume at their first instant after `t_a`: the sample lattice, `Sources.*`, `CalendarTime`. `g` is a sum of `f64` differences, so each re-anchor can add one rounding to `t − g`; slice 10's note bounds that against the dwell tolerance. Slice 10's note confirms the rule. |
| Reports | A receipt carrying `t_last`, `t_a` and, per block, the instants skipped. A replay recording carries the call, so replay reproduces it. |
| Never | Approximates the gap silently. A later frame whose own interval fits the budget needs no call. |

**Statement for the owner.** No divergence found needs integer ticks, so none is flagged. CDL's
`Real` is the IEC 60559 double (§7.4.1.1), and the reference tools represent `time` as a binary64
`Real` and compute their time events in it. Every `f64` effect above is either removed by a guard
that exists or is proposed, or bounded by a documented tolerance. Integer ticks would make only
tick-multiple durations exact, and they would add a divergence of their own by rounding
`Real`-second parameters to the tick. Time stays `f64` seconds. #1027 is superseded by the budget
refusal and closes when slice 14 lands.

## 5. Enumerations and the extension namespace

**What CDL permits.** A class may declare `type E = enumeration(…)` with distinct literals scoped
in `E` and optional description strings (§7.4.1.5). Parameters take it; connectors cannot (§7.8).
CXF §8.2 calls it an Integer enumeration starting at 1 whose elements map to unique strings.

modelica-json writes one `S231:EnumerationType` node and one node per literal, typed by the type's
IRI; `S231:label` and `S231:value` both carry the literal's name. It writes **no ordinal**, and it
lists literals alphabetically: `HeatingCoil.mo` declares `None, WaterBased, Electric`, and the
translation lists `Electric, None, WaterBased`. No CDL expression observes an ordinal: §7.7.1
allows relations on Real and Integer expressions, and Table 7.2 has no enumeration conversion.

**What the engine does today.**
- It refuses any enumeration outside its 18 rows (`unknown-enum-type`).
- Hosts see `Value::Enum` with a one-based ordinal in Buildings source order.
- Its descriptors are `&'static`.
- The durable identity in snapshots, blobs, the replay wire and class signature hashes is
  `EnumDescriptor::class_path`.

**Ordinals (ruling).** Literals are identified by name everywhere. A declared type's host ordinals
are one-based in the order the document lists its literals, documented as carried by the document
and not guaranteed to match the Modelica source. Built-in types keep source order, and the missing
ordinal is reported upstream.

**Document order (ruling).** A JSON-LD graph is unordered, so "the order the document lists" is
defined on what the document actually carries: the order of the literal nodes in the serialized
`@graph` array. The engine reads that array directly, and the documentation says the order is
carried by the document, so a tool that re-serializes the graph may change it. The export writes
literals in table order, so the engine's own documents round-trip. Where a document carries an
explicit ordinal for its literals, the engine reads it in preference. CXF defines no such key yet,
and the upstream report asks for one.

| Layer | Change |
| --- | --- |
| Model | A per-model enumeration table: the 18 built-ins at their fixed ids, then the document's declared types, with owned literals in document order. `ValueType::Enum` keeps its id. |
| CXF import | Read the document's `S231:EnumerationType` nodes and their literal nodes; identity is the full class path in the type's IRI fragment. An explicit ordinal, once CXF defines one, wins over array order. Typed refusals: a repeated literal (§7.4.1.5), an empty type, a literal outside its type, explicit ordinals that are not exactly `1` to `n`, a redeclared built-in whose literal set differs (a matching one keeps source order), and count and byte bounds (hostile input). Guards compare enumerations with `==` and `!=` only. |
| Blob, snapshot, replay | Carry each declared type a model uses (path and literals in order); the decoder rebuilds the table. Blob bytes change (AGENTS.md rule 10). |
| Content id | Built-in ordinals do not change, so no pinned id moves on their account. A declared type enters the canonical encoding with its literals in order, so its ordinals follow from encoded content: reordering the literals changes what hosts see and changes the id. If `OCECANON` has room for an optional record, models without declared types keep their ids; if not, every pinned id moves, and the design note must show that to the owner before building. |
| Frame wire | Once slice 4 refuses enum connectors, no enumeration value crosses the frame boundary. A parameter edit carries the ordinal under the rule above. |
| Catalog | The static catalog keeps the built-ins as vocabulary; a loaded model's inventory and the `oce check` report list the declared types it uses. |
| Export | Write an `S231:EnumerationType` node and its literal nodes, in table order, for every enumeration the document uses, and write enum parameters as references to literals. Enum deferral retires (the enumeration part of #1138). |

**The extension namespace (ruling).** Engine-owned classes take the class-path prefix
`OpenControlEngine` and the export namespace `urn:oce:ext#`, beside the existing
`urn:oce:lowering#`. `CDL.Logical.TrueHoldWithReset` becomes
`OpenControlEngine.Logical.TrueHoldWithReset`, and the extension's golden directory and docs follow.
Export writes `urn:oce:ext#OpenControlEngine.Logical.TrueHoldWithReset` as a plain typed node;
there is no FMU to name in `S231:ExtensionBlock`. Import resolves it by its IRI fragment, like any
class.

Nothing else moves:
- The three `urn:oce:lowering#PassThrough.*` identities are already outside the namespace and
  cannot be authored.
- The vocabulary terms `StringInput` and `StringOutput` were coined by the engine and are refused
  at every use; they leave the S231 vocabulary table in the same change.

No tracked or Library document instantiates `TrueHoldWithReset`. The move re-blesses its
per-class goldens, the catalog JSON, the class signature table, the vocabulary data and the CLI
fixtures.

## 6. Owner questions: all ruled

No owner question remains open. The two this note raised were ruled on 2026-12-17:

1. **Document order of enumeration literals.** Accepted as §5 states.
2. **Block-wise hold before event iteration.** Slice 12 (block-wise hold and the exact PID) lands
   before slice 13 (event iteration), order A below. The first answer rested on this note's claim
   that the interim value differs from the settled one only in the fallback cones, which review
   showed false, so the owner decided again on the measured exposure. Before slice 13, a block can
   store only the frame's single-pass value. Wherever a pulse, a sample or a `Pre` output reaches a
   continuous input, that value is not the settled one: a converted pulse is held true over the
   next step instead of false, and a `Pre` output holds the previous frame's input.

### The exposure behind ruling 2

**Exposure.** A pulse, a sample or a `Pre` output reaching a continuous input:

| Corpus | Documents | Exposed |
| --- | --- | --- |
| G36 fixtures | 47 | 0 (1 under the conservative variant, below) |
| Vendored modelica-json | 46 | 0 |
| Other tracked CXF documents | 173 | 3: `library_rules/AHU-0004` and two of its mutants |
| Library at `d660aa3` | 688 | 60: 11 routines and 49 of their mutants |

Every hit is a `Logical.Change`, `Integers.Change` or `Edge` pulse, converted to Real and averaged
by `MovingAverage`: the crossing and cycle counters of `AHU-0004`, `CHW-0009`, `FCU-0001`,
`HP-0002`, `HW-0001`, `HW-0011`, `PMP-0004`, `RTU-0001`, `TOWER-0003`, `VAV-0005` and `VFD-0004`.
No `Pre` output and no sample reaches a continuous input in any corpus. The conservative variant
adds one G36 fixture, `multizone_vav_supply_fan`, where a `SampleTrigger` reaches
`PIDWithReset.u_s` only through a `Latch` and a `FirstOrderHold`. Both store a level, which
differs from the settled one only if the `Latch`'s cone falls back (`EVT-ITERATE`), and slice 13
changes that in either order.

**The Library's event counters (ruling: they block event iteration).** Those 11 routines count
events by averaging a pulse one frame wide and scaling by the window over the frame period; their
cards say the count is right only at the period they assume. Under CDL a pulse lasts no time, so
its moving average is zero and the counters never trip. Accepting that as new goldens would bless
fault rules that can never alarm, so slice 13 does not re-bless them. The Library replaces those
counters first
([open-control-library#260](https://github.com/jscott3201/open-control-library/issues/260)), and
slice 13 depends on that. The engine's three `AHU-0004` fixtures are then replaced from the
migrated Library, not re-blessed.

**Since then (2026-12-24, [#1235](https://github.com/jscott3201/open-control-engine/issues/1235)).**
The engine's copy is the one of Library v0.3.1, where `AHU-0004` counts with a sampled counter and
averages no pulse.

| | A: slice 12, then 13 (ruled) | B: slice 13, then 12 |
| --- | --- | --- |
| Value held before slice 13 | The single-pass frame value | None: slice 12 starts on settled values |
| G36 goldens slice 12 re-blesses | The 14 fixtures with a continuous class | The same 14 |
| G36 goldens slice 13 re-blesses | The 3 with goldens among the 4 `Pre` documents | The same 3 |
| G36 fixtures re-blessed by both slices | 2: `cooling_only_controller` and `multizone_vav_relief_fan_group`, which hold a continuous class and a `Pre` | The same 2 |
| Exposed documents | Slice 12 moves each counted pulse one frame later (below). Slice 13 waits for #260 and re-blesses none of them. | Slice 13 would set the counters to zero; with #260 it too waits for the Library. |
| The PID defect of #1153 | Fixed when slice 12 lands | Live until slice 13 (XL) lands; slice 12 then depends on 8, 11 and 13 |

The owner chose order A: its extra cost touches no G36 golden, and order B would keep a live PID
defect, at upstream defaults and frames of 1 s or slower, for the length of an XL slice.

**What slice 12 does with the `AHU-0004` vectors.** Each counted pulse enters the trailing window
one frame later. A model of the documented arithmetic (a throwaway script, not an engine run) gives:
- `eight_per_hour_trips` and `burst_ages_out_of_window` trip at 9900 s instead of 9600 s, and the
  burst's alarm clears one frame later, all inside each expectation's window;
- `sustained_thrash` still trips at 3900 s, and every other scenario stays clear;
- both mutants are still caught.

So the vectors must pass unchanged. Slice 12 owes running them, and the Library's vectors for the
other 10 routines, on the engine. A failure stops the slice and goes to #260; it is not re-blessed.
Three scenario descriptions cite times that move (the two above, and `startup_pulse_is_inert`, whose
frame-0 pulse now counts 12 for one frame, below the delay); updating them is the Library's.
(Since Library v0.3.1 the rule holds no `MovingAverage`, so its vectors no longer test slice 12.)
**Since then (2026-12-24, [#1212](https://github.com/jscott3201/open-control-engine/issues/1212)):**
the older copy of `AHU-0004` passed unchanged, but the Library's vectors do not all pass. 26 of 1922
scenarios change, in `HW-0011`, `VFD-0004`, `VAV-0005` and `SYS-0006`. The engine stays as designed
and the Library adapts before its pin moves; the causes are in
[§10 of the block-wise hold note](block-wise-hold.md#10-validation).

**How the exposure was scanned.** A second throwaway script, not committed, read each document's
connections directed as in §3b:
- It starts from the outputs of `Logical.Change`, `Integers.Change`, `Edge`, `FallingEdge`,
  `SampleTrigger` and `Pre`.
- It follows connections of every type, and every input-to-output pair of each class the engine
  catalog marks stateless.
- It stops at stateful blocks, which store a level.
- Targets are the inputs a continuous class holds over a step: `IntegratorWithReset.u`, the PIDs'
  `u_s` and `u_m`, `MovingAverage.u`, `LimitSlewRate.u`, `Ramp.u`, `Derivative`'s `u`, `k` and
  `T`, and `TimerAccumulating.u`.

It over-counts where a class pair does not depend in fact, where a pulse is masked (an `And` with a
false level), and where a conditional instance a guard removes is counted. It under-counts where a
stateful block passes a single-pass difference on (a fallback cone); the conservative variant,
which also follows stateful blocks, covers that. It also misses a pulse made inside a class defined
in another document.

### For the CXF stream, outside this audit

Found on the way, for #1137 and #1138:
- The OBC CXF table names the relation `connectedTo`, while CXF-Core and the engine use
  `isConnectedTo`.
- The translator copies relative enumeration paths (#762).
- Translations carry `extends`/`extendsFrom` keys; OBC §7.15 allows one `extends`.
- The exporter uses `http://example.org#` as its class base.

## 7. Proposed slicing

The table is in dependency order. Each slice updates the execution profile, CDL coverage and the
divergence register for the entries it closes. The first slice that moves a byte bumps the
workspace to 0.13.0 (AGENTS.md rule 10). By the owner's ruling the loop-solve build (slice 15) is
the last 0.13.0 slice; its design note (slice 9) is written early. Slices 16 and 17 depend on
nothing in between and come after 0.13.0; no milestone is assigned to them yet.

| # | Slice | Closes | Depends on | Goldens and formats | Size |
| --- | --- | --- | --- | --- | --- |
| 1 | Per-output firing groups | `BLK-ATOMIC` | none | none move | M |
| 2 | Engine extension namespace | `TRUEHOLD-NS` | none | `TrueHoldWithReset` per-class goldens, catalog, class signatures | S |
| 3 | Full guard expressions (done, GitHub #1182) | `GUARD-SUBSET` | none | none | S |
| 4 | Corpus check, then refuse enum connectors and partial arrays | `ENUM-CONNECTOR`, `PARTIAL-ARRAY` | none | none expected | S |
| 5 | `VariablePulse` rounding (#1179, done); stored clock scale | `VARPULSE-ROUND`, `NEG-CLOCK` | none | pulse and timer per-class goldens; state layout of `TimerAccumulating` and `Proof` | S |
| 6 | Declared enumerations: design note, then model and import; blob, state and replay; export | `ENUM-CLOSED` | none (question 1 ruled) | blobs (layout); content ids only as the note decides | L |
| 7 | Design note: block-wise hold, with each class's closed form, the PID switch bound or cap, the interim stored value, and `FT-EXTRA` | (design) | none (question 2 ruled) | none | S |
| 8 | Design note: event iteration at an instant, and the pulse report | (design) | none | none | S |
| 9 | Design note: solving continuous loops (§3b), linear and nonlinear | (design) | 7; shares one decision with 10, so the two notes are reviewed together | none | S |
| 10 | Design note: internal time events. Deliverables: which blocks an internal instant evaluates (the event's cone or every block), both options costed against the G36 corpus, which also fixes the sub-intervals a loop component advances over (slice 9); the merge band; the budget default; the re-anchor gap rule | (design) | 7, 8 | none | S |
| 11 | The frame driver supplies each block's time step and the skipped total `g`; the per-class previous-time words retire | (enables 12 to 15 and #1135) | 7 | blobs and snapshots (layout) | M |
| 12 | Block-wise hold with the exact PID, and the feedthrough fix; every continuous loop refused at load until slice 15 (§3b) | `INPUT-HOLD`, `FT-EXTRA` | 11 | the 14 G36 fixtures with a continuous class, the continuous classes' per-class goldens, and the Library's evidence for its 13 routines with one; the 3 `AHU-0004` fixtures' vectors must pass unchanged (§6) | L |
| 13 | Event iteration at each instant, with the pulse report; rewrite the execution-profile passages that require a same-time profile to carry its own identity and refuse HostTick v1 snapshots | `EVT-ITERATE` | 8, 11, and [open-control-library#260](https://github.com/jscott3201/open-control-library/issues/260): the Library's pulse-averaging counters replaced (builds on 1 if it has landed) | the 3 G36 fixtures with goldens among the 4 documents that hold a `Pre`; the `Pre` goldens; snapshot layout. The 3 `AHU-0004` fixtures are replaced from the migrated Library, not re-blessed | XL |
| 14 | Internal time events between frames: merge band, event budget, re-anchor call | `EVT-SNAP`, #1027 | 10, 12, 13 | the off-grid subset of the 15 G36 fixtures with time-event classes | XL |
| 15 | Joint solve of continuous loops, lifting slice 12's load refusal; the last 0.13.0 slice | `CT-LOOP` | 9, 12, 13, 14 | synthetic conformance models checked against OpenModelica, since no corpus document has such a loop | L |
| 16 | Two-dimensional array expressions | `EXPR-ARRAYS` | none | none | M |
| 17 | Arrays and the cross-document library | `ARRAY-STRUCT`, `CROSS-DOC` | #1137 | new fixtures only | XL |

For the slice design notes, from review (not findings):
- Slice 9: `Derivative` is linear only while its `k` and `T` come from outside the component; the
  ceiling in the scaling step; NaN payloads; and the check of the `LimitSlewRate` reading against
  OpenModelica.
- Slice 10: the merge band in seconds is not bit-identical to today's arithmetic in cells; pick one
  form and test that it agrees with each per-source rule.
- Slice 12: search programmatic test models for integrator feedback loops before adding the
  refusal, which needs a **Breaking** changelog entry.

Deferred past 1.0 by the ruling, after slices 12, 14 and 15: `CT-CHAIN`, and `ZERO-CROSSING`
unless slice 9 brings part of it forward.
