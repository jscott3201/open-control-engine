# Execution profile

The [generated authority summary](authority-claims.md) distinguishes compiled state revisions from
the review-only profile name and semantics; it does not define a new profile identity.

Open Control Engine has one execution profile, labelled **HostTick v1** (`HostTick-v1` in the
compatibility descriptor). It is fixed, not selected through an API option. Every frame is
evaluated as this page describes: a fixed sequence of four passes over the schedule (advance, emit,
update, commit), and no event iteration at an instant. The event-iteration build (issue #1166, design note
`docs/design/event-iteration.md`) will settle every event at the frame's instant before the frame
returns. The step that switches the driver to it (issue #1200) also renames the profile
**EventSettled-v1** in place, at revision 1, so no release carries that label with single-pass
semantics (decision recorded on issue #1166). Across releases the engine version tells the two
meanings apart: a compiled-schedule blob or state snapshot written by another version is refused
with `EngineVersionMismatch`. A second profile beside this one would need its own compatibility and
snapshot contract.

The [complete-frame contract](complete-frame-contract.md) implements read-only preparation and
one native atomic transition with an immutable output/diagnostic result around this same profile,
not a second evaluator or profile selector. Preparation does not execute; consuming `execute_frame`
and its slot-indexed twin `execute_slots` (issue #444), which runs the same core driver, are the
only public state-advancing execution surfaces of the `oce-api` facade. Legacy execution profiles
were removed.

The host facade defaults to `ExecutionMode::Checked`: it evaluates the same HostTick v1
equations in a reserved candidate and refuses the frame on the first live non-finite value,
discarding the candidate and its warnings. For conformance and oracle comparison, construct
`Engine::with_execution_mode(ExecutionMode::Reference)` before loading. Blob execution
selects the mode by type: `Executable::from_blob` and `Executable::from_decoded` run the
reference equations, including in production firmware; `CheckedExecutable` opts in to checks.

## One frame driver, two callers

HostTick v1 is implemented once, in the core: `oce_graph::frame` (design note
[decision 11](design/compiled-schedule-blob.md#decisions), GitHub #401). Its `FrameDriver` checks
the time (finite, `|t| ≤ MAX_FRAME_TIME_MAGNITUDE`, not before the previous accepted time, a finite
step, representable by every stateful block), then one value per input slot and, slot by slot,
the exact type, the `NonFiniteInputPolicy` and the declared domain, then sequence capacity; every
refusal precedes any mutation. It then stages each value into every fan-out target, evaluates the
frozen schedule once, sets the previous time and advances the sequence. It is slot-indexed and
name-free, selects no diagnostic policy (the caller passes the sink) and performs no storage IO,
restart or projection.

The driver computes the frame's time step once, as the frame time less the previous accepted
time and `0.0` at the initial frame (`oce_graph::frame::frame_step`), and hands it to every block
on every evaluation (`Ctx::step()`), with the skipped total (`Ctx::skipped()`) and the initial flag
(`Ctx::is_initial()`). The previous accepted time and the skipped total are run-level state of
whoever owns the frame clock. A checkpoint and a [state snapshot](state-compatibility.md) carry
both. A compiled-schedule blob holds no run state, so it carries neither, and restoring an
`Executable`'s raw state words leaves its own previous time as it is. No re-anchor call exists
yet, so the total is always `+0.0`, no class reads it, and a restore refuses any other.

No class computes a step or stores a previous time
([#1164](https://github.com/jscott3201/open-control-engine/issues/1164)). The classes that
accumulate over the step read it from the driver: `Logical.TimerAccumulating`, `TrueDelay`,
`TrueFalseHold`, `TrueHoldWithReset`, `VariablePulse` and `Proof`, and the Reals classes
`IntegratorWithReset`, `Derivative`, `LimitSlewRate`, `Ramp`, `MovingAverage`, `PID` and
`PIDWithReset`. `Logical.Timer` and `Integers.Stage` measure from an instant they store and read
the frame time instead. All of them that tell a first frame from a later one use the driver's
initial flag. A block called without a driver has no step: in a debug build `Ctx::step()` asserts
that the context was given one.

Two callers share it:

| Caller | Build | Adds |
| --- | --- | --- |
| `oce_api::Engine::prepare_frame` / `execute_frame` | `std` | Name resolution and the unknown, duplicate and missing-key refusals, the prepared plan and its incarnation token, load and pending-edit preconditions, the durable-restore window, replay records, `String` warnings and the owned `CompletedFrame` |
| `oce_api::Engine::frame_slots` / `execute_slots` | `std` | The same facade, by slot: a `FrameSlots` map resolved once and bound to the incarnation token, the same preconditions and restore window, `FrameExtraInputs` for an over-long vector, reused warning records and a borrowed `SlotFrame` ([slot-indexed execution](complete-frame-contract.md#current-slot-indexed-execution-api)) |
| `oce_graph::blob::Executable::execute_frame` | `no_std + alloc` | Inputs and outputs by slot from the [compiled-schedule blob](compiled-schedule-blob.md#executing-a-blob)'s I/O table, and the state as raw words |

`crates/oce-api/src/tests/blob_dual_path_tests.rs` runs every G36 fixture's frames, and the same
bad frames, through the facade's named and slot entries, the core driver on the host's own
executable and the blob entry,
and requires identical outputs, refusals and run state after every frame;
`crates/oce-api/tests/frame_driver_ownership.rs` checks that no facade source holds a second copy
of the rules. Host loops select cadence and capture traces from completed receipts or explicitly
labelled latest-state inspections.

## HostTick v1

Each successful `Engine::execute_frame(prepared)` call is one state transition:

1. Preparation snapshots every required typed boundary input and finite nondecreasing model time
   in seconds. Execution rechecks readiness, incarnation, time and sequence capacity before staging.
2. If time has moved since the last accepted frame, every stateful block that holds its inputs
   advances its state over the interval that ends at this frame, from the inputs it stored at the
   last one. No input of this frame is read. The first frame and a repeated time skip this step.
   See [Inputs held between frames](#inputs-held-between-frames).
3. The engine evaluates the frozen schedule once. Algebraic blocks compute from current inputs;
   stateful blocks compute from their state and any feedthrough inputs their contracts use.
4. After all emissions, every stateful block updates once from current-call inputs. Then every
   block that holds its inputs commits: it stores this frame's values for the next interval.
5. The engine refreshes latest-state inspection and returns immutable `CompletedFrame` boundary
   outputs and warnings, correlated by an engine-lifetime accepted-frame sequence.

Step 3 fires each block atomically, so one emission produces all of a block's outputs. The
schedule is therefore an order of whole blocks. A model whose feedback leaves one output of a block
and comes back into an input that output does not depend on is CDL-legal, yet it has no such order.
The engine refuses it at load with `block-algebraic-loop`. It never runs such a model in a wrong
order. See
[Atomic block firing refuses some CDL-legal feedback](cdl-coverage.md#atomic-block-firing-refuses-some-cdl-legal-feedback)
for which classes can trigger it and the remedies.

Steps 2 and 4 step each stateful block on its own. A feedback loop
closed through the state of a continuous block, an integrator fed back through a gain for example,
is one continuous system, and stepping its blocks one at a time is an explicit step of that
system: an integrator fed back through a gain `-a` becomes `x(k+1) = (1 - a·h)·x(k)`, which
diverges when `a·h > 2`. So the engine refuses such a loop at load with `continuous-loop` until it
solves these loops jointly. The same loop through a `CDL.Discrete` block, a `UnitDelay` or a
sampler, is a sampled loop and loads. See
[Loops closed through a continuous block are refused](cdl-coverage.md#loops-closed-through-a-continuous-block-are-refused).

Repeating a timestamp does not repeat an observation of the same transition. Every successful call
advances state again. Time-dependent blocks see zero elapsed time, but call-based state still
changes. The engine performs no hidden same-time evaluation, event queue processing, rollback, or
fixed-point search. A class listed here may store, in its one update, the values its own equations
settle to at the instant, by a fixed number of evaluations proven in its design note, reading only
its frame inputs and its own state; the schedule is still evaluated once. Classes:
`Integers.Stage` ([below](#integersstage)). The settled-value rule for pulses is not on that list:
it settles which value of an event input a block compares, not how often a block evaluates.

Ordinary refusal preserves the full execution image, including connector values, clocks, words,
restore readiness and sequence. Previously retained completed diagnostics are unchanged. There
is no sparse staging prefix, stored determinant or post-write error path.

## Inputs held between frames

A continuous class carries its state over the time between frames, where the engine has no value of
its input. These classes take the input of a frame to hold until the next one, and solve their
equations exactly for it (design note `docs/design/block-wise-hold.md`): `Reals.IntegratorWithReset`,
`Reals.MovingAverage` and `Logical.TimerAccumulating`
([#1212](https://github.com/jscott3201/open-control-engine/issues/1212)), `Reals.Derivative`,
`Reals.LimitSlewRate` and `Reals.Ramp`
([#1213](https://github.com/jscott3201/open-control-engine/issues/1213)), and `Reals.PID` and
`Reals.PIDWithReset` ([#1214](https://github.com/jscott3201/open-control-engine/issues/1214)).
Each stores what it holds in state words. No continuous class follows another convention.

| Boundary | HostTick v1 behavior |
| --- | --- |
| Interval | `(t(k-1), t(k)]` integrates `u(k-1)`, the input of the last accepted frame, and the result shows at frame `k`. Frame `k`'s own input shows nothing yet at `k`. One interval equals the same interval cut into parts by frames that repeat the input, up to rounding. |
| First frame | No interval ends. The block emits its start value and stores the input. `MovingAverage` emits 0, `LimitSlewRate` and `Ramp` emit `u`, and `Derivative` starts its filter where `y` is `y_start` (at `u` where `k` is zero). A PID starts its integral at `xi_start` and its filter where the derivative term is `yd_start`. |
| Repeated time | No interval ends, so the integral, the accumulated time, the averaging window, the filter state and the limited output keep every bit. The new input replaces the held one: the last value given at an instant is the one that acts from it on. |
| Reset | The interval up to the event is discarded for the reset value, and the next interval starts from it with the input of the event's frame. A rising `active` of `Ramp` is such an event: the frame emits its own `u`, and the limited value starts there. |
| `Derivative` | The filter state follows the held `u` with the held `T`, exactly: after a time `h` the part `exp(-h/T)` of the distance is left. The output `(k/T)*(u - x)` also reads the frame's own `k`, `T` and `u`, so a step of `D` shows as `(k/T)*D` at its frame and decays after it. |
| `LimitSlewRate`, `Ramp` while `active` | The output moves at the limiting rate while it is farther from the held `u` than `Td` times that rate, and approaches `u` exponentially from there. The change from one to the other falls at its own instant inside the interval. A frame's own `u` acts from the next frame on; the feedthrough of `u` that a loop is judged by stays declared. |
| `PID`, `PIDWithReset` | The held value is the error, `(u_s - u_m)/r`, with its sign turned where `reverseActing` is false. The output is `P + D + I` at the limits: `P` reads the frame's own error at once, `D` the frame's own error against the filter state at the frame, and `I` the errors before it. So a step of the error shows in `P` and `D` at its frame, and in `I` from the next frame on. Between the limits `I` moves at `(k/Ti)` times the held error. At a limit the anti-windup term of the source acts: `I` approaches the value at which the output passes the limit by `k*Ni*e`, and after a time `h` the part `exp(-h/(Ti*Ni))` of the distance is left. An output that leaves a limit, crosses the range or reaches the other limit does so at its own instant inside the interval, at most four times. So `I` stays bounded behind a limit at any frame period, longer than `Ti*Ni` or not. |
| `MovingAverage` | `u` does not feed through to `y`, as in the source (`u = der(mu)`). A loop through it alone is a `continuous-loop`. |
| `TimerAccumulating` | An interval counts when `u` was true at its start, so the interval that ends where `u` falls counts. At that frame `passed` becomes true only if the accumulated time crossed `t` before the frame, by more than the [dwell tolerance](#dwell-expiry). Where the crossing and the fall coincide it stays false, as the source documents, until `u` next rises. A pulse one frame wide adds one frame period, so `passed` can become true from pulses alone. |
| NaN or infinite input, reference execution | The frame that supplies it shows nothing, except where the frame's own `u` passes through: in `Derivative` at every frame, in `LimitSlewRate` and `Ramp` at the first frame, in `Ramp` where `active` rises or is false, and in a `LimitSlewRate` with `enable` false. The next interval of positive length makes the state NaN or infinite; an infinite `u` moves `LimitSlewRate` and `Ramp` at their finite rate instead. A repeated time that replaces the input before that keeps the state clean. The exception is a state that starts from the frame's own inputs: that of these three classes and the filter state of a PID at the first frame, and that of `Ramp` where `active` rises. It is NaN or infinite at once, and a repeated time keeps it. Only a reset clears a NaN, and `Ramp` has one in the next rising `active`. A PID shows a NaN or infinite error at its own frame, through `P` and `D`, except that the limits cut an infinite output off; from the next interval on its integral is NaN. `PIDWithReset` clears the integral at a reset, which is a way back in PI mode. In PID mode the filter state is NaN or infinite too, and a reset does not reach it. `MovingAverage`, `Derivative` and `LimitSlewRate` have no reset: one NaN into an enabled `LimitSlewRate` gives NaN to the end of the run, as its source equation does. |
| NaN or infinite input, checked execution | The frame that supplies it is refused, and what was held stays held. |
| Overflow, checked execution | A finite held input can overflow the state of an integrating class over a long interval. The frame that ends the interval is refused where the block emits. So is every later frame, whatever its inputs, because the refused one replaced nothing; only a reset at the frame discards the interval. A frame at the last accepted time replaces the held input, which helps only where that input comes from host inputs alone. After the first frame the state of `Derivative`, `LimitSlewRate` and `Ramp` stays between its last value and the held input, but the output of `Derivative` can overflow while its state is near a huge earlier `u`. A PID with a derivative term has the same filter state and the same refusal, and its integral can overflow where `Ni` is far above 1. An error so large that `P` or `D` overflows is refused at its own frame, and nothing of it is kept. The ways out are in [When a held input overflows](host-responsibilities.md#when-a-held-input-overflows). |

Each class holds its own input, so a chain of them is not solved as one system. Where the input of
one class is the moving output of another, the value it holds is that output at the last frame, and
the result depends on the frame period by about what that output moves in one frame. With inputs that
hold still between frames, and no such chain, the output at a given time does not depend on the
frame period, up to rounding.

**Checked against OpenModelica** (issue #1215). With inputs held between frames, the first six
classes equal OpenModelica 1.27.1 at every frame of a pilot each. The difference shrinks with the
tolerance of the tool's solver: at 1e-12 it is below 1e-10
([evidence](verification-evidence.md#inputs-held-between-frames-against-openmodelica)). `PID` and
`PIDWithReset` equal it in four pilots, at frame periods from 0.25 s to 900 s and with up to four
switches in one frame: within 5.2e-10 at 1e-12. They equal an exact reference to rounding (issue
#1216, [evidence](verification-evidence.md#the-pid-classes-against-openmodelica-and-the-reference)).

## `CDL.Logical.Pre`

The upstream Buildings [`Pre` block](../third_party/modelica-buildings-cdl/Buildings/Controls/OBC/CDL/Logical/Pre.mo)
defines `y = pre(u)` as a delay of one Modelica event iteration without advancing time. Event
iteration continues until `u == pre(u)`. HostTick v1 deliberately uses a different projection:

| Boundary | HostTick v1 behavior |
| --- | --- |
| State allocation | One Boolean memory word is seeded from `pre_u_start`. |
| Before the first tick | The output connector has its Boolean connector seed, `false`; allocating state does not execute the block. |
| First successful tick | `Pre` emits `pre_u_start`, then latches current `u`. |
| Later successful ticks | `Pre` emits the `u` latched by the preceding call, then latches current `u`. |
| Repeated `t_now` | Each call advances the memory once, even though model time is unchanged. |
| Feedthrough graph | `Pre` reports no direct feedthrough and cuts a scheduling cycle. |

Schedule acceptance is based on direct-feedthrough shape, not event convergence. A Boolean loop such
as `Pre -> Not -> Pre` is accepted and alternates once per tick call. That network has no same-time
Boolean fixed point, but the engine neither rejects it nor emits a non-convergence diagnostic.

## Events on a Boolean input

A block whose CDL source has `when trigger then ...` (or `reinit`) on a Boolean input applies the
event at the frame of the event (issue #768; design note
[Reset timing at the event](design/reset-timing.md)):

| Boundary | HostTick v1 behavior |
| --- | --- |
| Event instant | Frame `k > 0` is the event instant of every Boolean event condition true at frame `k` and false at frame `k - 1`. |
| Event frame's outputs | The values after the event, computed from frame `k`'s inputs: the frame emits from the reinitialised or re-assigned state. |
| Integrators | The interval `[t(k-1), t(k)]` lies before the event, so the reset frame stores the reset value alone. `IntegratorWithReset` discards the advance over it and integrates frame `k`'s input from the reset value on ([above](#inputs-held-between-frames)); `PIDWithReset` discards it for the integral, takes `P + D` with the filter state advanced to the event, and integrates frame `k`'s error from there on. |
| Frame 0 | Initialisation: no `when` fires unless its condition holds `initial()`. An event input true at frame 0 becomes its `pre` value for frame 1, so the first event is its next false-to-true transition. This holds for every level, and for every input with no pulse or sample upstream; an input fed by a pulse or a sample follows the initial-frame rule of [Pulses on an event input](#pulses-on-an-event-input), under which a level still never fires at frame 0 (issue #800, decision 3 as revised). |
| Feedthrough graph | An input the event reads at emission feeds through to the output, so the block waits for its producer, and feedback from the output into it is an `algebraic-loop`. |

The blocks this concerns are `Reals.PIDWithReset` (PI and PID modes: `trigger` feeds through; the
reset back-solves the integrator to `y_reset - (P + D)` from the frame's terms, and the frame emits
through the normal path, `P + D + (y_reset - (P + D))`, which can differ from `y_reset` by an ulp),
`Reals.IntegratorWithReset` (`trigger` and `y_reset_in` feed through; `u` does not, but a loop
closed through `u` with no `CDL.Discrete` block on it is a refused `continuous-loop`),
`Integers.OnCounter` (`trigger` and `reset` feed through), and `Discrete.TriggeredSampler` and
`Discrete.TriggeredMax` (no event at frame 0; both already fed through). `PIDWithReset` in the P
and PD modes has no integrator, ignores `trigger` and does not feed it through. `Logical.Change`, `Edge` and
`FallingEdge` keep their initialisation value at frame 0, true when `u` differs from
`pre_u_start`; a downstream `when` ignores that pulse either way. Every other class with a `when`
in its source already matched this rule.

**Checked against OpenModelica** (issues #670 and #787). OpenModelica 1.27.1 ran each of the five
classes from a pilot model at 1 s frames with held inputs, once with the trigger true from the
initial instant and once with it rising at frame 1: at every frame of the ten scenarios its output
equals the engine's, exactly (`crates/oce-conformance/tests/open_modelica_event_triggers.rs`; the
integrators with their integral held, `u = 0` and `Ti = 1e20` s). It fires no `when` at the initial
instant and shows each event at its own frame, and an event at frame 0 or an event shown one frame
late differs from it in every class. With a nonzero input held between frames,
`IntegratorWithReset` equals OpenModelica at every frame, on 1 s frames and on finer ones: exactly
at the start and at each reset, and elsewhere to 1e-8, the solver's own error
(`open_modelica_integrator_ramp.rs`, issue #1212). Upstream's `CoolingCoilValve` on the 78
synthetic Building 33 frames resets its integrator at all nine changes of the enable, the engine at
eight; at each engine reset they agree to 1e-12
(`crates/leverage/oce-verify/tests/commissioning/building_33_openmodelica_frames.rs`). The ninth is
the limit below.

Modelica settles feedback into an event input by event iteration, which the engine does not run.
The engine refuses such a model with `algebraic-loop`, and the record of the event input names the
remedy: a `Logical.Pre` on the path into a Boolean event input, or a `Discrete.UnitDelay` on the
path into `IntegratorWithReset.y_reset_in` (a delay of exactly one frame only when its
`samplePeriod` equals the host frame period and frames land on its sample grid; CDL has no other
Real one-frame delay). The delay makes the model load and moves that input's events one frame
later. It does not reproduce the engine before issue #768, which applied each event one frame late
itself. The exact property, pinned by `crates/oce-api/tests/event_input_feedback.rs`: with every
event input of the block delayed and none true at frame 0, `OnCounter` matches the previous
engine count for count; the two integrating blocks match it in the frame of each reset (and, under
steady inputs, in every output up to that frame) but still differ in the reset value, which is
taken from the inputs of the frame the delayed event fires at, and by the integration step across
the event, which the reset frame does not keep. An event input true at frame 0 is the exception:
the previous engine ignored it, and behind a `Pre` (`pre_u_start = false`) it is an event at
frame 1.

Because `PIDWithReset.trigger` feeds through only with an integrator, its `controllerType` decides
the block's schedule shape, and `resume` does not reschedule: `Engine::set_param` refuses, with
`ParamStructural`, a value that (with the block's other pending edits) changes the scheduled
instance's feedthrough, the inputs it reads when it fires or an input's event role.
`Engine::set_params` refuses such values too, with the cause `Structural`. That refuses
a switch between {P, PD} and {PI, PID}, and between P and PD; PI and PID stay interchangeable.
P↔PD is refused even on a model without feedback into `trigger`, where it would be harmless: P
reads `trigger` when it fires and PD never does, so the two schedules differ, and one rule judged
on the block alone keeps a halted edit consistent with what a fresh load of the edited model
would schedule.

`TriggeredSampler` seeds its previous-trigger word `true` in `init_state`, so no false-to-true
transition can be seen at frame 0, whatever `trigger` is there; the frame-0 update stores frame
0's `trigger`. The word stays a canonical Boolean in every state, and `state_len` is unchanged.

## Pulses on an event input

A pulse that Modelica holds true for part of one instant (`Logical.Change`, `Integers.Change`,
`Edge`, `FallingEdge`, `Logical.Sources.SampleTrigger`, and logic over them) is true for a whole
frame here, and a frame can follow another where it was true. The settled-value rule below decides
when an event input fires on such a signal. Background: the design note
[Event inputs fed by one-frame pulses](design/pulse-event-inputs.md).

| Boundary | HostTick v1 behavior |
| --- | --- |
| Cone | The stateless Boolean logic upstream of an event input (`And`, `Or`, `Not`, `Nand`, `Nor`, `Xor`, `MultiAnd`, `MultiOr`, `Logical.Switch`, the Boolean routing classes), classified at load, from the wiring, down to its leaves: a *sample* (a `SampleTrigger` output), a *primitive pulse* (a `Change`, `Integers.Change`, `Edge` or `FallingEdge` that nothing upstream of it, through any chain of blocks, connects to a pulse, a sample or a `Pre`), a *fallback leaf* (a `Pre`, any other edge block, or any other block such a chain reaches) and a *level* (everything else). |
| Three values | `v`, the frame value; `w`, the cone with every pulse and sample false; `s`, the cone with every pulse false and every sample at its frame value. They are what the event iteration at the frame's instant takes, before, during and settled, with a sample true until the instant is over. That is OpenModelica 1.25.1's reading of a sample. In the Modelica specification (section 3.7.5, since 3.5) and in OpenModelica from 1.27.0 a sample is true in the first iteration only. |
| Event | At a frame after the first, the input fires iff `(v(k) and not w(k-1)) or (not v(k) and s(k))`; the block stores `w(k)` where it stored the previous trigger. A direct pulse or sample fires on every frame it is true, `Not` of a pulse fires at the pulse's frame, and `Not` of a sample never fires. OpenModelica 1.25.1 did not fire it either: it let a sample fall without an event. From 1.27.0 the tool fires it once per instant, as the specification has it, and the engine will with event iteration ([#1166](https://github.com/jscott3201/open-control-engine/issues/1166)). Where no pulse or sample is upstream, `w = s = v` and the rule is the rising edge above, bit for bit. |
| Fallback | A cone with a fallback leaf keeps the rising edge: a `Pre` settles in Modelica's second event iteration and a frame later here, and an edge block of a pulse can change more than once in one instant. The `Pre` remedy for feedback into an event input is such a cone. A block with two event inputs (`OnCounter`, `Latch`, `Toggle`) keeps the rising edge on both when either input's cone falls back, frame 0 included. So does every event input of a block whose *data* inputs (`TriggeredSampler.u`, `TriggeredMax.u`, `TriggeredMovingMean.u`, `IntegratorWithReset.u` and `.y_reset_in`, `PIDWithReset.u_s` and `.u_m`, `TimerAccumulating.u`) a pulse, a sample or a `Pre` reaches through any chain of blocks: data cones are not traced, and such an input can read another value in Modelica's second iteration (a converted pulse, already false) or another block's second-iteration event. |
| Frame 0 | A fourth value, `i`: the cone at initialisation, every pulse at its frame value (the initialisation pulse of a `Change` whose input starts different from `pre_u_start`) and every sample false. At the initial frame the input goes `i -> w -> s` and fires on `(w and not i) or (s and not w)`, at most once: a sample instant at the start fires, and so does a negated initialisation pulse (`Not(Change(x))` with `x(0) = true`); a pulse, a level and a fallback cone never do (issue #768's "no event at frame 0 for a trigger already true" holds for every level). The body of the step reads that step's values (`OnCounter`'s `reset`). `TriggeredMovingMean` samples once for `initial()` and once more when the input fires there. `Latch` and `Toggle` run their initial equations on `i`, then their `when` on each step. This is decision 3 as revised by the owner on 2026-11-22 after two pinned-class probes (`InitNegatedPilot`, `InitMixturesPilot`). |

The consumers are `OnCounter.trigger` and `.reset`, `TriggeredSampler`, `TriggeredMax` and
`TriggeredMovingMean` `.trigger`, `IntegratorWithReset.trigger`, `PIDWithReset.trigger` (PI and
PID), `Latch.u` and `.clr`, `Toggle.u` and `.clr`, and `TimerAccumulating.reset`. A block with two
of them runs its `when` once per step that fires, with that step's values: `OnCounter` takes
`reset`'s value in the iteration that fired, so a trigger in the first iteration and a reset rising
in the second count once and then reset; `Latch` (`when {clr, u} then y = not clr and u`) and
`Toggle` (its `when`/`elsewhen` chain) clear in the first step and set in the second when `clr`
is a pulse and `u` rises after it, as Modelica does. Both blocks store `clr`'s `w` beside `u`'s
(issue #810: bit 1 of the event word, state word 1, with `u`'s in bit 0; `state_len` is still 2),
so `when clr` fires on `clr`'s rise from its value before the frame. The Buildings sources say so:
`Latch.mo` is `when {clr, u} then y = not clr and u`, documented as "The output remains `true`
until the clear input `clr` rises from `false` to `true`", and `Toggle.mo` ends its chain with
`elsewhen clr then y = false`; a `when` fires when its condition becomes true, not while it is
true. A `clr` that was already true before the frame therefore clears nothing: with
`u = SampleTrigger(2 s)` and `clr = Not(SampleTrigger(2 s))` the latch set at an instant stays
set while `clr` is true between instants, as OpenModelica 1.25.1 keeps it (`DVG-000008`,
resolved; 1.27.1 clears it when the sample falls, `DVG-000018`).
Where `clr` is a level this is the clear-dominant latch as before, output for output: the
output is false after any frame `clr` was true at, so reading a held `clr` as no rise changes
nothing. An event word with bit 1 clear, as a 0.6.0 development build before this change
wrote it, reads a `clr` that was true before the snapshot as rising at the first frame after the
restore, as that build read it at every frame; a snapshot of engine 0.6.0 itself is refused by
its version since the workspace moved to 0.7.0 (issue #835).

`SampleTrigger`'s instants are the lattice `mod(shift, period) + k · period` for every integer
`k`, of any sign, so a run that starts at negative time fires the instants before `t = 0` as the
pinned `SampleTrigger.mo` does (issue #835; the
[design note](design/sample-trigger-negative-start.md)). The block and the four sampled
`Discrete` classes use the [periodic sample index](design/periodic-sample-index.md):
the window is `min(1e-9 + 4*ulp(max(|boundary|,|anchor|))/period, 1/4)` cells, subject
to the documented arithmetic band. Its first frame emits `true` only when the
start is one of its instants within this window (Modelica
rounds its first instant to 1e-6 s) and anchors the index, whatever the start time; a later
frame emits `true` when its index is past the stored one. A frame that spans several instants
fires once; the first time that happens it warns, once per instance. The first frame never
warns.

**A first frame just after an instant fires** (owner ruling of 2026-12-01 on issue #835). The
tolerance is tested on both sides of an instant, so a run whose first frame is just
after a lattice point can fire at that frame. The pinned source does not: its first instant is at or after the
start. This holds for every lattice point, of any `k`, and was already so for the instants at
or after zero (a start at `t = 1e-10` with `period = 1` fired before issue #835 and fires now).
What issue #835 adds are the starts just after a lattice point below zero. Two are pinned:
`period = 86400`, `shift = -5e-5` started at `t = 0` (the lattice point 5e-5 s before zero is
inside the window), and `shift = -1e-17` at `period = 1`, whose floored modulo gives a phase
equal to the period, so the lattice point `k = -1` is zero itself. Both fire at frame 0 here
and did not before (`crates/oce-blocks/src/logical_tests.rs`,
`a_first_frame_just_after_an_instant_fires`). No comparison against OpenModelica covers the
window: at the pilots' solver tolerance of 1e-6 it cannot be resolved.

The block holds two state words: the last reached index, an `i64` of any sign, and a flag word
(bit 0 `started`, set by the first frame; bit 1 `warned`, the span warning's latch, which
changes no output). A fresh region is `[0, 0]`, and the block keys its first frame on the
`started` bit, not on the frame's `initial` mark. A snapshot carries both words, so a restored
run does not warn again, and a `resume` (which re-seeds state) re-arms the warning and anchors
the index anew. A restored region must hold exactly the index of the snapshot's model time and
no flag bit beyond the two, with `started` set.

**What a host must keep.** To observe every sample separately, supply a resolvable clock and
advance by at most one **reached index** per interval. A step equal to `period` alone is not
a guarantee for arbitrary frames at a tolerance edge. Keep at most one change of a `Change`'s
input per frame interval, which frame sampling gives anyway. Everything inside a frame interval is shown at the frame's
time with the frame's values: an instant between frames is sampled with the frame's inputs, not
the instant's (a `TriggeredSampler` behind `SampleTrigger(1.4 s)` at 1 s frames samples `u` at
2 s for the instant at 1.4 s).

The plan costs nothing where no event input has a pulse or sample upstream. Elsewhere load adds
one linear pass over the wiring (and the blob decoder repeats it: no blob byte carries it), and
each frame evaluates every logic block of an active cone twice more, once per block however many
consumers share it, into buffers sized at load.

## `Integers.Stage`

`Stage.mo`'s `when` condition, `time >= pre(tNext) and (checkUpper or not checkLower)`, reads three
variables the same `when` assigns: `tNext` and, through the two checks, both thresholds. A Modelica
tool evaluates the equations again at the instant until nothing changes, so after a firing the
checks are taken against the new thresholds and the condition against the new `tNext`. The block
stores those settled values in its one update (issue #874; design note
[`Stage` stores its settled state](design/stage-settled-state.md)):

| Boundary | HostTick v1 behavior |
| --- | --- |
| First frame | Initialisation, as the source's: `y = pre_y_start`, `tNext = t + holdDuration`, both thresholds 0, `pre(checkUpper) = false`, `pre(checkLower) = true`. Nothing fires; the frame's checks and condition are stored. |
| A frame that does not fire | One evaluation: each check from its stored value and threshold, then the condition. They are stored as computed; a second evaluation would change nothing (the design note's lemma, for `h >= 0`). |
| A frame that fires | The condition is true and the stored one false. `y`, `tNext = t + holdDuration` and the two thresholds are assigned once, and the frame emits that `y`. The two checks and the condition are then computed once more, against the new thresholds and `tNext`, and those are stored. Two evaluations are the fixed point: a third changes nothing, and the `when` fires at most once at an instant. There is no loop and no bound to reach. |
| Repeated `t_now` | A new transition. With the same `u` all seven state words stay bit-identical; with another `u` the checks follow it, and nothing fires before `tNext`. |
| State | Seven words: `y`, `tNext`, the two thresholds, the two checks, the condition. The previous time is the engine's own previous accepted time, which a restore supplies; the block stores none (issue #1231). After every frame `word 6 == (reached(previous time, word 1) and (word 4 or not word 5))`, where `reached` is the [expiry rule](#dwell-expiry) for this hold, and a restore refuses a region that breaks it: so a 0.7.0 development snapshot taken before issue #883's build at a frame inside the tolerance before `tNext`, with the checks open and word 6 false, is refused. Capture and restore also require `tNext` at most one hold after the previous time and a stage/threshold triple assigned by the block or its initial triple. With a positive hold, word 6 must be false: a true condition where the hold moves `tNext` is inconsistent, and where it rounds away the [continuation policy](design/restored-clock.md) refuses even genuine latches of either sign, including recoverable ones. Either signed-zero hold retains the settled rule. A past deadline with word 6 false can still pass because the last firing time and input are absent. `state_contract_revision` is unchanged; a snapshot of engine 0.6.0, which stored the first evaluation, is refused by its version, and a region of the eight-word layout by its length. |
| Expiry | The [expiry rule](#dwell-expiry) of the dwell-time classes (issue #883): `t >= tNext`, or `tNext - t` within the tolerance for this `holdDuration`. `holdDuration = 0` takes no tolerance. |
| Non-finite `u` | NaN makes every comparison false: both checks fall, and a firing selects stage 0 with the lower threshold kept. Pinned, not claimed equal to any tool (issues #363 and #653). |

`holdDuration = 0` keeps upstream's latches: at the top stage `n`, at 0 after a negative sample,
and from the start when `u` begins above `h` or below `-h`, the condition stays true and `y` never
changes again, in the engine and in OpenModelica alike. At `n = 1` both thresholds are 0 at either
stage, so the first change is the last. A model with such a `Stage` loads with the warning
`stage-zero-hold`, one for each instance, its subject the instance (issue #879): CDL admits the
value, so the load is not refused, and the warning changes nothing the block does. The authoring
layer reports it as a warning finding, advice that refuses nothing (its decision 14 as amended):
`oce check`, `oce validate` and `oce emit` show it and exit `0` when nothing else is wrong, and
`oce id` prints the id. It reads the hold as grounded at load, so `0.0`, `-0.0`, an Integer `0` and
a binding that evaluates to 0 warn, and any positive hold does not; a hold that does not ground is
refused with its own code and no warning.

**HostTick clock domain (#1057).** Before any writes, Reference and Checked reject
the entire frame if any scheduled Stage has `holdDuration > 0` and binary64
`t + holdDuration == t`. This includes both signs, startup, quiet frames and
repeated timestamps, even when the equations would not fire. This deliberate
restriction prevents a lost hold from latching the stage. It is independent of
the expiry tolerance. At a one-second hold, `2^53` sticks, `2^53 + 2` advances
and `2^53 + 4` sticks (ties to even). Passing endpoints alone cannot certify a
simulation interval. Overflow to infinity is distinct: Checked refuses a numeric
fault; Reference keeps an unreachable deadline. See the
[clock decision](design/stage-clock-policy.md) and [host
recovery](host-responsibilities.md#persist-engine-state-outside-the-engine).

Each warning takes its 315-byte message and its subject from the validator's 8 MiB diagnostic list,
so `floor(8,388,608 / (315 + subject bytes))` of them fit: 21,788 at 70-byte subjects. One more is
refused as `resource-limit-exceeded`, naming the first warning the list could not hold. Through a
CXF document, whose instances take three nodes each (the block and the two ports its class
requires) of the 65,536 a document may hold, 70 bytes is the shortest subject that reaches the
list's bound, and a document of 21,788 such instances, whose warnings fit, is refused instead by
the 4 MiB bound on the model's canonical encoding. Both are typed refusals: `oce-validate`'s
`stage_hold_tests.rs` pins the count with a hand-built model and `oce-api`'s `stage_zero_hold.rs`
through a document.

**A hold that is not a multiple of the frame period** (owner rulings of 2026-12-02 on issue #874
and of 2026-12-04 on issue #883). The engine fires only at a frame, the first at or after `tNext`
less the expiry tolerance. A tool fires at the expiry, between frames, on the sample it holds, and
at the top stage it fires again every `holdDuration`. The accepted limit:

> The engine never changes stage sooner than `holdDuration`, less the expiry tolerance, after its
> own last change (the tolerance is at most `1e-9 * holdDuration` plus four units in the last
> place of the larger of the frame time and `tNext`, beside the rounding of `tNext` itself;
> `docs/design/dwell-expiry-tolerance.md`). Against a Modelica tool, a hold that is not a multiple
> of the frame period gives a different firing sequence; no bound on how far apart the two are is
> claimed, and the measured maxima (lead 1.5 s, trail 4.5 s, 8 differing frames at a 2.5 s hold on
> 1 s frames) are observations. A hold that is a multiple of the frame period is the documented
> way to follow the tool, at any frame period whose instants the host supplies to within a unit
> in the last place.

One phrase differs from the text the owner adopted, which said "of the frame time": the unit is
that of the larger of the frame time and `tNext`, the design note's correction after the ruling.
On the committed runs the earliest firing is one unit in the last place (3.6e-15 s) before its
`tNext`. The limit is registered as `DVG-000016`, open
([conformance boundary](#conformance-boundary)). A hold that is a whole number of frames ends at the frame it names, even at a
frame period `f64` cannot represent exactly, such as 0.1 s (`DVG-000017`, resolved).

## Dwell expiry

Eight classes wait a duration: `Integers.Stage` (`holdDuration`), `Logical.Timer` and
`Logical.TimerAccumulating` (the threshold `t`), `Logical.TrueDelay` (`delayTime`),
`Logical.TrueFalseHold` (both hold durations), `Logical.TrueHoldWithReset` (`duration`),
`Logical.Proof` (its four delays and its inner timer) and `Logical.VariablePulse` (the minimum hold
`minTruFalHol`). Each decides that the duration `d` has run by comparing a value with a target: the
frame time with a stored expiry (`Stage`), or an elapsed or summed time with `d` (the others). All
eight make that comparison by one rule (issue #883; owner rulings of 2026-12-04; design note
[One tolerant expiry rule for the dwell-time classes](design/dwell-expiry-tolerance.md)). At frame
time `t` the dwell has expired when

```text
value >= target   or   target - value <= min(1e-9 * d + 4 * ulp(max(|t|, |target|)), d / 4)
```

where `ulp(x)` is the distance from `|x|` to the next larger `f64`.

| Boundary | HostTick v1 behavior |
| --- | --- |
| Why | A frame clock whose period is not a power of two (0.1 s, 0.3 s, 1/3 s) cannot hold its instants exactly, so the frame a whole-frame duration names is often a rounding short of the computed expiry. Compared exactly, the class answered one frame late there: on 28% of the 2.6 million expiries measured on such clocks for four of the classes before the build (the design note's section 1). A Modelica tool finds the expiry as a time event and is not late. |
| The term `1e-9 * d` | Covers a clock whose rate is off by up to one part in 1e9, and the rounding a summed timer adds over a dwell. |
| The four units | Cover the rounding of the frame instants themselves, at any magnitude of the clock: the unit is that of the larger of the frame time and the target. |
| The cap `d / 4` | A dwell armed at `t` with a target `t + d` that rounding moved is at least `d / 2` from it, so it is never inside its own tolerance. |
| No tolerance | `d` zero, negative, NaN or infinite; a NaN or infinite value, target or gap. The comparison is then the exact `value >= target`. `Stage` with `holdDuration = 0` latches exactly as `Stage.mo` does. |
| Never late, on which clocks | A host that supplies each frame instant to within a unit in the last place (the nearest `f64` to the real instant, or `t0 + k * p`): in the same measurement under the rule, at 0.1, 0.2, 0.3 and 1/3 s frames from 0, 1e6 and 1.7e9 s, no expiry of 2.99 million was late but those of the next row, and none was early. `oce-blocks`' `dwell_frame_clock_tests.rs` holds each of the eight classes to the exact clock's trace on these clocks. |
| What it does not cover | A host that adds the period (`t += p`) at a large start time runs a clock whose rate is off by more than 1e-9: at 1.7e9 s and 0.1 s frames a 600-frame dwell still ends a frame late (2,982 of the measured expiries, all of that kind). Use a clock of the kind in the row above. |
| Early by | At most the tolerance: a duration authored to end up to the tolerance after a frame ends at that frame. For a 60 s dwell at UNIX epoch time that is 1e-6 s. |
| A negative clock | The unit shrinks as a negative clock runs toward zero, so the answer for one dwell is not monotone across a power of two. `Stage` stores its condition and is unaffected. `Proof`'s inner timer is recomputed each frame and needs frame steps of at least four units in the last place of the frame time ([host responsibilities](host-responsibilities.md)). `TimerAccumulating` compares one accumulated time at two sites: if `passed` was set within the tolerance short of `t`, `u` fell before the accumulated time reached `t` itself, and the clock passed a power of two toward zero before `u` rose again, that edge can clear `passed` until the threshold comparison sets it again (true, false, true), a documented limit. A clock at or above 0 cannot do any of this. |
| Reached before the frame | `TimerAccumulating` also asks, at the frame where `u` falls, whether the threshold was crossed before the frame. It was when `value > target` by more than the same tolerance; within it, on either side, the crossing belongs to the frame. |
| Outputs that are times | `Timer.y` and `TimerAccumulating.y` are emitted as computed. A model that compares one with a constant through a `Greater` block compares exactly. |
| Outside the dwell rule | Parameter tests such as `t <= 0` stay exact. `Reals.MovingAverage` uses its [first-window divisor](#first-window-divisor). `VariablePulse`'s cycle window and `Sources.Pulse` use the [pulse lattice](#pulse-lattice). |
| State | No layout changes. `TrueHoldWithReset` keeps its strict `timer < duration` beside the rule, so a restored NaN timer word still releases the hold. |

## First-window divisor

`Reals.MovingAverage` divides by `t - t_start + 1e-3` during warm-up. It switches to `delta`
when `(t - t_start) / delta + tol >= 1`, with
`tol = min(1e-9 + 4 * ulp(max(|t|, |t_start|)) / delta, 1/4)` (issue #909).
This admits a frame at most `tol * delta` seconds early, never more than a quarter window.
The clock scale `max(|t|, |t_start|)` never decreases as `t` moves forward from the saved
start, so the switch stays one-way, including after restore on a negative clock.
If `t`, `t_start` or the effective `delta` is non-finite, the switch uses `t >= t_start + delta`;
for example, `delta = +inf` stays in warm-up on a finite clock.
The rule does not cover an accumulating clock (`t += dt`): each addition rounds the same way, so
once the frame count times that per-add error exceeds `tol * delta` the switch comes a frame
late. In review, from `1.7e9` and `2^30` s at 0.1, 0.3, 1/3 and 0.01 s frames, windows of a few
seconds or longer switched one frame late and none early. This is the dwell rule's limit too.
The delay still looks up `t - delta` without tolerance.

## Pulse lattice

`Logical.Sources.Pulse` (and the `Reals` and `Integers` pulses built on it) and
`Logical.VariablePulse`'s cycle window are pulse trains on a lattice: cells one `period` long
that start at `anchor + k * period` for every integer `k`, each true for its first `width` of a
period (`u` for `VariablePulse`), rising edge inclusive and falling edge exclusive. The anchor is
`round(mod(shift, period), 6)` for `Sources.Pulse` and the cycle anchor `t0` for `VariablePulse`.
A frame at time `t` decides which cell it lies in and how far into it by one rule (issue #910;
owner ruling of 2026-12-06; [design note, section 4.2.1](design/dwell-expiry-tolerance.md#421-the-pulse-lattice-issue-910)):

```text
tol = min(1e-9 + 4 * ulp(max(|t|, |anchor|)) / period, width / 4, (1 - width) / 4)
x   = (t - anchor) / period + tol
true when x - floor(x) < width
```

`VariablePulse.mo` rounds each cycle start to six decimals,
`t_sta = t0 + round(integer((time - t0) / period) * period, 6)`, and ends the cycle at
`t_end = t_sta + u * period`; the on-time `u * period` is not rounded. The engine rounds the same
start, inside the same rule (issue #1179): the frame picks its cell `k = floor(x)` as above and
compares its position with the start moved by the rounding, a cap of a quarter cell standing in
for the width terms at `u >= 1`:

```text
shift = (round(k * period, 6) - k * period) / period
true when 0 <= (x - k) - shift < u
```

Where every `k * period` is a multiple of 1e-6 s in `f64` (a period of 0.25 or 4 s) the shift is 0
and the rule is the one above, bit for bit.

| Boundary | HostTick v1 behavior |
| --- | --- |
| Why | At a frame period that is not a power of two the frame that should open or close a pulse is often a rounding short of the edge, and the classes read it a frame late. |
| The terms | `1e-9` is the relative term in the periodic family's index tolerance; four units of the clock cover the rounding of the instants and of the quotient at any magnitude (one unit is 2.4e-7 s at 1.7e9 s). |
| The cap | A quarter of the narrower of the true and false stretches, so a frame exactly on a start is true and one exactly on a fall false however narrow either stretch, down to a few units of the quotient `(t - anchor) / period`. |
| On which clocks | A host that supplies each frame instant to within a unit in the last place (the nearest `f64`, `t0 + k * dt` or `k * dt`): at 0.1, 0.2, 0.3 and 1/3 s frames from starts between -1.7e9 and 1.7e9 s, a float-exact port of the rule (not the engine) read none of 957 million frames wrong; the engine's own tests drive both classes over about 3 million such frames, and two goldens pin frames at 1767225600 s that the `1e-9` term alone reads wrong. A clock made by adding the period drifts past the tolerance (at 0.1 s frames from 0, after about 1535 s); that is the host's ([host responsibilities](host-responsibilities.md)). |
| Early by | At most `1e-9 * period + 4 * ulp(max(|t|, |anchor|))`: a frame that close before an edge counts as on it. 9.5e-7 s at 1.7e9 s for a period of a second or less. |
| Against the source | `Sources.Pulse`'s `sample(t0, period)` instants are not rounded one by one, and neither is its lattice. `VariablePulse`'s cycle starts are rounded as the source rounds them (issue #1179), so a cycle can open up to 5e-7 s after or before `t0 + k * period` where `k * period` is not a multiple of 1e-6 s. With a period of 1/3 s and `t0 = 0` the cycle at 2/3 s opens at 0.666667 s: a frame on 2/3 s is false and the frame after it true. A frame up to the tolerance before a moved edge still counts as on it, so where the tolerance's cost in seconds, `1e-9 * period + 4 * ulp(max(|t|, |t0|))`, exceeds the move, the frame on `t0 + k * period` before a start moved later reads true where the source reads it false: the tolerance's documented cost (Early by), not a wrong answer. For the third of a microsecond that a period in thirds of a second moves, that holds from about 2^29 s of `max(|t|, |t0|)` (four units pass 5e-7 s, the largest move, from 2^30 s) and, from time 0, at a period above about 333 s: at a period of 2000/3 s the frame on 2000/3 s reads true at `u = 0.5` and at `u = 1`, where the source's start is 666.666667 s; the same holds at 86400/7 s. Below the cost, at a period of 200/3 s from time 0 or from an anchor at 2^28 s, the frame reads false as in the source. The mirror holds at a falling edge: where the cost exceeds the move, a frame up to the tolerance before an end the rounding moved later reads false where the source reads it true. At 2000/3 s and `u = 0.5` from time 0 the frame at 1000 s, before the end at 1000.0000003 s, reads false; at 200/3 s the frame at 100 s reads true as in the source. |
| Endpoints | `Sources.Pulse` is true at width 1 on a finite clock with a valid period. A non-finite time or a period that is not finite or not positive reads false; invalid parameters degrade as before. For `VariablePulse`, a non-finite time or anchor, an invalid adjusted period, or a non-finite cycle index `(t - t0) / period` makes the cycle false for every duty ratio. A minimum hold above about 8.9e307 s overflows the adjusted period, and a load refuses it (issue #1428). Otherwise the cycle is false at `u <= 0` (including `-inf`) and NaN. At `u >= 1` (including `+inf`, issue #921) it is true from each cycle's rounded start: where the rounding moves a start later, the frames between `t0 + k * period` and that start are false, and at `u = 1` so are those from the end of a cycle whose start moved earlier to the next cycle (issue #1179). A cycle start whose rounding overflows (`k * period` above about 1.8e302 s) is infinite in the source and reads false. The minimum hold still applies to changes of output; no state layout changes. |
| Sampled blocks | The periodic family (`SampleTrigger`, the sampled `Discrete` classes) uses its [sample index rule](design/periodic-sample-index.md), evaluating the clock unit at the boundary and anchor rather than the frame (issue #919). |

## Host observation

`get_output` and `watch` are latest-state, non-receipt inspections. Load, restore and parameter
resume can replace their state without a frame. They may read internal connector points that are
not boundary outputs. There are no intermediate event-iteration rows or raw output-arena accessor.

`CompletedFrame` retains accepted inputs and executable root boundary outputs in lexical identity
order, plus the Warning diagnostics emitted by that native transition. It is independent of the mutable latest
view. Its engine-lifetime sequence increases only on accepted frames, never on refusal,
and survives reload/resume/restore without rewinding. The private context fence
is not serialized and is not host deployment authority. See the frame contract for preflight precedence.

The separate [canonical replay record](replay-record.md) captures this receipt without reevaluation.
Exact replay compares raw values and diagnostic fields, not tolerances. Hosts authenticate order,
build/executable context and optional state sidecars, then drive the same prepare/execute surface.
No sequence container, embedded snapshot, profile selector or second evaluator is introduced.

Do not drive event iteration by repeatedly executing frames with the same timestamp unless repeated
frame transitions are the intended behavior. Those calls also update every other stateful
block, not only `Pre`.

## Snapshots

A state snapshot stores both sides of the call boundary: connector values contain the currently
visible `Pre` output, and the block's Boolean state word contains the value to emit on the next
successful call. Capture and restore do not evaluate the model. After restore, a call at the restored
timestamp is a new frame transition.

HostTick v1 is part of execution-state ABI revision 1 even though the profile name is not a
separate wire field. The engine version in the snapshot header stands for it: a snapshot restores
only on the version that wrote it, and any other is refused with `EngineVersionMismatch`. When the
event-iteration driver switch (issue #1200) changes the profile's semantics and renames it
EventSettled-v1 in place, the version keeps a snapshot of one meaning from being restored as the
other.

The program identity in a snapshot covers the exact executable IO acceptance domain. The format and ABI revisions
both stay 1 until 1.0.0; see the [state compatibility contract](state-compatibility.md).
Build/deployment authentication is a mandatory host-envelope precondition before byte decoding;
OCE carries no build token. A snapshot names the engine version that wrote it and restores only on
that version, which is not a build identity. State compatibility does not authenticate a build or
authorize actuation.

## Conformance boundary

**Pulses on an event input follow the settled-value rule above**, checked against OpenModelica
1.27.1 running the pinned Buildings classes
(`crates/oce-conformance/tests/open_modelica_pulse_events.rs`, thirteen pilot runs): every consumer class
behind `Change` of a signal that changes on consecutive frames, `Not(Change)`, `Or(Change, level)`,
`SampleTrigger` at 0.5, 1, 1.4 and 2 s from an instant at the start and from an off-grid start,
`SampleTrigger` at four periods and four phases from starts before `t = 0`, on an instant and off
the grid (issue #835), G36 `TrimAndRespond`'s hold latch (`Latch` with `u` a sample and `clr`
`And(Not(hold), sample)`), `Latch` and `Toggle` whose `clr` is `Change` of the same or another
signal or `Not(Edge)`, every consumer at frame 0 behind a negated initialisation pulse
(`Not(Change(x))`, `Not(Edge(x))`) on and off the grid, mixed cones
at frame 0 (`Or`, `And`, `Xor` of an initialisation pulse and a sample, a three-leaf mixture, a
level), and `Latch` and `Toggle` reading the initialisation pulse, equal OpenModelica
at every frame (bit for bit; a timer within 1e-6 s and a mean within 1e-12, OpenModelica's printed
precision). A consumer that sees a sample *fall* (behind `Not(SampleTrigger)` or a mixed cone with
one) does not, since the comparison moved to 1.27.1: `DVG-000018` below. Building 33's re-enable
one frame after a disable resets as OpenModelica does (`building_33_openmodelica_reenable.rs`).
The two divergences registered before the rule, `DVG-000001` and `DVG-000002`, are resolved, and
so are `DVG-000008` (issue #810, below), `DVG-000014` (issue #835, below), `DVG-000015` (issue
#874, below) and `DVG-000017` (issue #883, after the list). Eleven remain open, registered
(`crates/oce-conformance/tests/fixtures/known_divergence/register.json`) and documented here, of
three kinds. Accepted limits: eight of this rule, as the owner ruled (decision 2), and
`DVG-000016`, `Integers.Stage`'s at a hold off the frame grid (after the list). Open and not
accepted: `DVG-000013`. Interim, until event iteration: `DVG-000018`, which supersedes
`DVG-000010`. In each of the eight the engine gives what it gave before this rule or differs from
OpenModelica at fewer frames, but for `DVG-000006`'s frame 1:

- `DVG-000018`, **open**, interim until event iteration ([#1166](https://github.com/jscott3201/open-control-engine/issues/1166)): the fall of a sample. The
  specification has a sample true in the first event iteration of its instant only (section 3.7.5),
  and so has OpenModelica from 1.27.0 on, so a consumer behind `Not(SampleTrigger)` fires once per
  instant. The engine keeps the sample true through the instant and lets it fall without an event,
  as 1.25.1 did. 31 columns of seven runs: `OnCounter` counts 1 to 10 where the engine stays at 0,
  `TriggeredSampler`, `TriggeredMax`, `TriggeredMovingMean`, the two reinitialised classes and
  `TimerAccumulating.reset` act at every instant, and a `Latch` or `Toggle` with a negated sample in
  `clr` is cleared there. By the owner's ruling the engine is to follow the specification; it does
  not yet, and event iteration builds it. That is expected to close 30 of the 31. The
  `TimerAccumulating` off the sample grid has a second cause, frame snapping as in `DVG-000011`.
- `DVG-000003`, `DVG-000006`: a cone with a `Pre` keeps the rising edge. `OnCounter` behind
  `Or(Change(u), Pre(b))` counts one event where OpenModelica counts three; behind
  `Pre(SampleTrigger)`, one where OpenModelica counts one per instant.
- `DVG-000004`: several instants of a `SampleTrigger` in one frame fire once (0.5 s at 1 s frames:
  10 counts against 19), with the once-only warning above.
- `DVG-000005`, `DVG-000011`: an event between frames is shown at the next frame with that
  frame's values (`SampleTrigger(1.4 s)` at 1 s frames samples `u(2 s)` for the instant at
  1.4 s; a `TimerAccumulating` reset by a change at 3 s on frames at 0.25 + k s restarts at 3.25 s).
- `DVG-000007`: a fallback cone at frame 0 (`Or(Not(Change(x1)), Pre(false))`) never fires there;
  OpenModelica's initialisation pulse does.
- `DVG-000008`, **resolved** (issue #810): `Latch` and `Toggle` whose `clr` holds a negated
  sample. They stored no previous `clr` and cleared at the frame after each instant. Since then
  `Latch`/`Toggle(u = SampleTrigger(2 s), clr = Not(SampleTrigger(2 s)))` and
  `Latch`/`Toggle(u = Not(SampleTrigger(2 s, shift 0.5)), clr = Xor(SampleTrigger(2 s, shift 0.5), a))`
  with `a` = F,T,T,F,F,T,F,T,T,F changing inside the sample's event equal OpenModelica 1.25.1 at
  every frame (`LatchClearPilot`, `ClearRisePilot`); the second gave T,T,F,F,F,F,F,F before. The
  register keeps the earlier engine tables and that version's tables. In 1.27.1 the sample's fall
  makes `clr` rise inside the instant, and the four columns are `DVG-000018`'s.
- `DVG-000013`, **open** (owner ruling, 2026-11-28: merged with this entry open; not accepted), for
  `MixedFallbackPilot`'s `Toggle(u = SampleTrigger(1.5 s), clr = Nor(SampleTrigger(2 s),
  SampleTrigger(3 s)))`. Its instants at 1.5, 4.5 and 7.5 s are between frames, where OpenModelica
  finds `clr` true and blocks the toggle; the engine shows them at the next frame, as in
  `DVG-000005`. The fall of a sample acts here as well. OpenModelica 1.27.1 holds 0 throughout,
  because `clr` rises when the samples fall, and the engine differs at frames 0, 1, 3, 4, 5 and 8.
  With the fall inside the instant every snapped instant ends cleared too, so event iteration is
  expected to make this column equal although the snapping stays.

  The entry's other cause was **the order at the instant**, and it no longer occurs from
  OpenModelica 1.27.0 on. Under the host tick, a host level read at frame `k` is in effect in the
  same event iteration as frame `k`'s sample. OpenModelica 1.25.1 changed a held table in a time
  event of its own just after the sample's, so a sample read the old level (`ClearRisePilot`'s
  table-driven pair). The tool now takes the change inside the sample's event. The specification
  leaves the order open (section 8.5), and the tool's is the engine's convention. That pair still
  differs by the sample's fall, in `DVG-000018`.
- `DVG-000012`: a `Pre` on one event input of a two-input consumer: the block keeps the rising
  edge on both, and the `Pre` shows its value a frame after OpenModelica's `pre` settles.
- `DVG-000009`: a data input carrying a converted pulse (`BooleanToReal(Change(a))` into
  `TriggeredSampler.u`, `IntegratorWithReset.y_reset_in` or `PIDWithReset.u_m`, the trigger
  `Not(Change(a))`) puts the block on the rising edge, a frame after OpenModelica's second
  iteration, which reads the pulse already false.
- `DVG-000010`, **superseded** by `DVG-000018`: OpenModelica 1.25.1 reinitialised
  `IntegratorWithReset` and `PIDWithReset` when a negated sample's `sample()` fell after its
  instant, in continuous time, though no when-only class behind the same signal fired there; the
  engine fires none of them. From 1.27.0 on all of them fire alike. The register keeps the 1.25.1
  tables.
- `DVG-000014`, **resolved** by issue #835: `SampleTrigger` fired no instant before `t = 0`.
  `SampleTriggerNegativeStartPilot` and `SampleTriggerNegativeStartShiftedPilot` start on an
  instant of every trigger, at -6 s and -5.5 s, and `SampleTriggerNegativeStartOffGridPilot` at
  -4.25 s, an instant of none. All 32 columns of the three runs (16 `OnCounter` counts and 16
  `TriggeredSampler` outputs) now equal OpenModelica at every frame, with no registered row.
  The tables of the engine before the change are kept
  (`<stem>.clamped_index.engine.csv`): every count was behind OpenModelica's by the instants
  before zero (period 1 s from -6 s: 0, 0, 0, 0, 0, 0, 1, 2, 3, 4 against 1 to 10), and each
  sampler held `y_start` until the first instant at or after zero.
- `DVG-000015`, **resolved** by issue #874: `Integers.Stage` evaluated its `when` once per frame
  and stored that evaluation's checks and condition, where OpenModelica running the pinned
  `Stage.mo` iterates the event to a fixed point; once an event had fired, a `holdDuration` up to
  the frame period behaved like 0. The block now stores its settled state
  ([above](#integersstage)), and 29 of the 30 runs of
  `crates/oce-conformance/tests/open_modelica_stage.rs`, every NaN-free one, equal OpenModelica at
  every frame. The entry's four are among them: `n = 2` with `u` alternating across 0.5 at a 1 s
  hold (the frame period; the engine stopped at the top stage, it now follows `u`) and at hold 0,
  `n = 4` on a sampled ramp at hold 0 (the engine stopped at stage 2, it now reaches the top
  stage), and `n = 2` at a 2 s hold with a sample in the hysteresis band right after an event.
  The register keeps the engine table from before the change
  (`stage.single_evaluation.engine.csv`). The run with a NaN sample still differs at hold 0,
  frames 2 to 19, pinned by the same test and outside the entry (issues #363 and #653).

**`Integers.Stage` with a hold off the frame grid: `DVG-000016`, open, an accepted and documented
limit** (GitHub #893). `crates/oce-conformance/tests/open_modelica_stage_off_grid.rs` runs `Stage`
in OpenModelica at holds of 0.3, 0.5, 1.5 and 2.5 s on 1 s frames and of one, three and ten
frames on 0.1 s frames (34 runs over two pilots), and `open_modelica_stage_hold_claim.rs` asserts
that the engine equals the pinned equations settled at each frame on every run and clock. The six
runs at half a frame, the two that start below `-h` (holds of 0 and 2 s) and the three at ten
0.1 s frames equal OpenModelica on the table's clock, and so do the six at one and three 0.1 s
frames since issue #883's build (below). The other 17 differ: all on 1 s frames, each at a hold
off the frame grid, by the accepted limit ([`Integers.Stage`](#integersstage)). They are
`DVG-000016`'s scope: their rows name the entry at their exact frames, and the entry's
disposition quotes the limit.

**`Integers.Stage` at 0.1 s frames: `DVG-000017`, resolved** (issue #883; registered open and
not accepted by GitHub #894 under the owner's ruling of 2026-12-02). Under the exact comparison
`t >= tNext` six runs, `cycle`, `alternate` and `top_stage` at holds of one and three frames,
differed from OpenModelica at 25, 81, 20, 56, 1 and 1 of 200 frames on the table's clock: at a
firing the block sets `tNext = t + holdDuration` in `f64`, which at some frames lands one ulp past
the frame the hold names (`0.2 + 0.1 = 0.30000000000000004`), and the block then fired at a later
frame and the rest of the sequence shifted. The block now decides the expiry by the
[rule above](#dwell-expiry), and all nine runs of the 0.1 s pilot equal OpenModelica at every
frame on the table's clock, on `k * 0.1` and on 0.1 added `k` times
(`at_tenth_second_frames_the_engine_equals_openmodelica_on_every_clock`). The register keeps the
engine table from before the change (`stage_tenth_frame.exact_expiry.engine.csv`), which
`the_resolved_entry_keeps_the_table_of_the_exact_expiry` holds to those frames, and
`open_modelica_stage_hold_claim.rs` holds the pinned equations under the exact comparison to it
on every run and clock.

Not compared, and not matched by any event rule: a pulse read for its duration (`TrueDelay`,
`Timer`, `TimerAccumulating`, `TrueFalseHold`, `TrueHoldWithReset`, a `MovingAverage` or an
`IntegratorWithReset` of a converted pulse) lasts a frame here and no time in Modelica; and events
at different times inside one frame are treated as simultaneous, so `And(Change(a), b)` with `b`
rising after `a` changes inside the frame fires here and not in Modelica. No host cadence removes
that, only frames short enough that no two sources change inside one.

Open Control Engine supports the `CDL.Logical.Pre` interface and the HostTick v1 behavior above. It
does **not** claim exact Modelica or OpenModelica same-time event-iteration equivalence for `Pre`, or
for a network whose result depends on that iteration. `Pre` is therefore excluded from expected-green
OpenModelica differential claims under this profile.

The boundary is pinned through the public facade in
`crates/oce-api/src/tests/pre_execution_profile_tests.rs`. The tests cover initialization, repeated
equal-time calls, all host output views, a non-convergent Boolean feedback loop, and snapshot/restore
continuation.

The Tier-A references for `Generic.TimeSuppression`, `CoolingOnly.Controller`, and
`ReliefFanGroup` likewise check HostTick v1. Their 20 signal records are independent of
`oce-blocks`, but they do not claim Modelica `Pre` event-iteration equivalence. Two standalone
Tier-A goldens under `tools/golden-gen/goldens/CDL/Logical/Pre/` pin the block alone under the same
profile: a default `pre_u_start=false` trace whose input is already true on the first tick, and a
`pre_u_start=true` trace whose input is false on the first tick, each followed by holds and
single-tick toggles. `crates/oce-conformance/tests/per_block_logical.rs` compares the engine with
both exactly. They carry `execution_profile: "HostTick v1"` and are not Modelica event-iteration
oracles either.
