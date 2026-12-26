# The held-input PID step: reference

The reference for [the design note](../../docs/design/pid-held-input-step.md) of issue #1207.
Standard-library Python 3, no build, no dependency. Nothing in the engine reads the scripts; its
tests read two files that they wrote (below).

| File | What it is |
| --- | --- |
| `listing.py` | The note's listing (§3) transcribed line for line. Each line sits under a comment naming its step. The note governs: a difference is a defect here. |
| `oracle.py` | An independent oracle: exact rationals for every constant, decimal exponentials, the textbook closed forms in the original variables, one regime piece after another. It shares no code and no reformulation with `listing.py`. |
| `fuzz.py` | The named regression cases, then stratified random cases with fixed seeds. Every case is compared with the oracle, run again with every maths-library result moved one unit in the last place, and checked for the zero-step and split identities. |
| `frames.py` | What `PID` shows in continuous time for a staircase error, from `oracle.py`: the output and both states on a grid, for cases inside the limits, at each limit, leaving one, and through up to four switches. It knows no frame period (issue #1214). |
| `pilots.py` | What the four OpenModelica pilots of the two classes have to show, from `frames.py` and `oracle.py`: a table a run, with both controllers' outputs, integrator states and switch counts at every frame (issue #1216). |

```sh
python3 tools/pid-held-input-step/fuzz.py                 # 500 cases per stratum, under a minute
python3 tools/pid-held-input-step/fuzz.py --cases 5000    # the run the note's table records
python3 tools/pid-held-input-step/fuzz.py --fixtures out.jsonl
```

The exit status is 0 only when nothing failed. `--fixtures` writes one JSON object per case: the
inputs as the sixteen hex digits of their bit patterns (`to_bits`), the oracle's two states as
decimal strings with 41 significant digits, and
the case's status (`ok`, `unrepresentable` where the exact integrator state is beyond the double
range, `term beyond range` where the note's rule R returns NaN; for the last the states are
`null`).

The tests of the engine's step read one such file,
`crates/oce-blocks/tests/fixtures/held_input/pid_step.jsonl`. It was written with `--cases 100 --jobs 1`, which gives the same lines in the same order every
time; more jobs write the cases of a stratum in the order they finish.

The tests of the two classes run them over the staircases of `frames.py` at several frame periods:

```sh
python3 tools/pid-held-input-step/frames.py > crates/oce-blocks/tests/fixtures/held_input/pid_frames.jsonl
```

The tests that compare the two classes with OpenModelica read the tables of `pilots.py`.
`tools/openmodelica-event-reference/events/regenerate.sh ... pid-step` writes them before it runs the
container; on their own, in about 5 s:

```sh
python3 tools/pid-held-input-step/pilots.py crates/oce-conformance/tests/fixtures/open_modelica/reals_pid
```

`crates/oce-conformance/tests/fixtures/strict_bits/derive_held_inputs.py` takes the exact answers of
its PID scenarios from `oracle.py` too.

`math.exp`, `math.expm1` and `math.log` are the platform's functions, not the engine's pinned
maths module. The bits `listing.py` produces are the platform's; the note says what carries over
to a kernel and what does not.

The path is outside the documentation paths of `scripts/ci/classify-changes.sh`, so a change
here runs the determinism lane, and `scripts/ci/proof-row.sh` names the engine row
(`bash .agents/gate.sh`).
