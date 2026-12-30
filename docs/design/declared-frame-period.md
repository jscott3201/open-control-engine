# A declared frame period for moving windows

**Design note for [#1277](https://github.com/jscott3201/open-control-engine/issues/1277).** A host
may tell the engine how often it runs frames. `CDL.Reals.MovingAverage` then sizes its history for
that period and not for a one-second host. With no declared period, nothing changes. This note
changes no code, golden or published claim.

It starts from the first design answer of 2026-12-24 on the issue and says where the code asks for
something else. A second answer of that day approved it ("Decided"). Code was read at `development`
`8291f152`; the library's rules at open-control-library `f2190f46`. Nothing was built or run. The
slot arithmetic was checked with a small throwaway Python copy of the ring; its cases are in §2.

**Built after [#1212](https://github.com/jscott3201/open-control-engine/issues/1212)**, which moves
`MovingAverage` to held inputs ([hold note](block-wise-hold.md) §2, §7). These statements depend on
it: the block has 6 words beside the ring (5 today); every checkpoint after the first is stored, and
the warning raised, in the advance pass, which skips the first frame and a zero step; and a history
that kept every frame gives the exact delayed value. They were checked on its branch at `fbcc2ab7`,
where the sizing and the merge test are today's, and again after it merged, when the blocks part of
this note was built ([#1312](https://github.com/jscott3201/open-control-engine/issues/1312)). If
either changes, §2 has to be checked again.

## 1. Where the period is declared

The execution mode is an argument of the engine's constructor, not of a load. The period goes to
the same place, so every load, parameter rebuild and seed of that engine uses it.

```rust
// oce-blocks, re-exported by oce-api
pub struct FramePeriod(f64);                       // Copy, PartialEq, Eq: never NaN
impl FramePeriod {
    pub fn from_seconds(seconds: f64) -> Result<Self, FramePeriodError>;
    pub fn seconds(self) -> f64;
}

// oce-api
#[non_exhaustive]
#[derive(Default)]
pub struct EngineOptions {
    pub execution_mode: ExecutionMode,
    pub frame_period: Option<FramePeriod>,         // None: not declared
}
impl Engine {
    pub fn with_options(options: EngineOptions) -> Self;
    pub fn declared_frame_period(&self) -> Option<FramePeriod>;
}
```

- **Refusals.** `from_seconds` refuses zero, negative, infinite and NaN values with a typed error.
  There is no upper or lower limit: a very short period gives today's ring, a very long one the
  floor of §2.
- **Seed and children.** `into_run_seed` carries the period and `fresh_engine` builds with it. A
  child cannot choose another one.
- **Not declared.** `Engine::new` and `with_execution_mode` stay and declare nothing. Outputs,
  goldens, state layout, blob bytes and warning text are then exactly today's.
- **Inside.** One function builds a block from its parameters and the optional period. The load,
  the resume and the seed (`instantiate_blocks`) and the blob decoder all call it, so they cannot
  differ. It calls the class's `make`, then a new `Block` method with an empty default that only
  `MovingAverage` overrides. The class signature hash is taken from a default instance with no
  period, so it does not move.

A smaller ring also counts less against the state and snapshot limits, so a model with many long
windows can load with a declared period and be refused without one.

## 2. The slot rule

Write `δ` for the window, `p` for the period, and `T` for today's count,
`clamp(2·⌈δ⌉, 2048, 131072)`. The rule is

```text
n = min(T, max(8, ⌈2δ/p⌉ + 1))        r = δ/n        capacity = n + 4
```

The quotient is computed as `2.0 * δ / p`. If it is at least `T`, or infinite, `n = T`. The `+ 1` is
new (see "Differences"). The four spare entries are today's `SLACK_SLOTS` and must stay.

**When two checkpoints merge.** At frame `k`, `store` (`reals_moving_average.rs:112`) overwrites the
newest checkpoint when the one before it is less than `2r` old. That one is never newer than frame
`k−2`. So a merge needs `t(k) − t(k−2) < 2r`. When `n < T`, `2r ≤ p − p/(2δ/p + 1)`, which is below
`p`. **The claim holds: two checkpoints merge only when two consecutive gaps together are shorter
than one period.** The margin `p/(2δ/p + 1)` absorbs the rounding of the stamps and of the quotient
while one ulp of the clock is smaller than it.
[Time is host-supplied](../host-responsibilities.md#time-is-host-supplied) tells a host for which
clocks and periods that holds.

**How many entries a window needs.** The worst allowed case is every pair of gaps adding up to
exactly `p`, one gap almost zero. The part `(t − δ, t]` then holds up to `2⌈δ/p⌉` checkpoints. One
more is needed at or before `t − δ`, for the partial interval at the window's edge. The need is
`2⌈δ/p⌉ + 1`, which can be one more than `n`; that is why the spare entries matter. This is exact in
rational arithmetic. In binary64 the runs of this note and its review saw one or two entries more,
and at least two of the capacity still spare. A host that runs faster never fills the ring: merging
keeps at most `n + 3` entries.

| Frames, with `n < T` | Two gaps add up to | Result |
| --- | --- | --- |
| Planned stamps | `2p` | exact |
| Stamps up to a quarter, or 0.45, of a period off | at least `1.5p`, or `1.1p` | exact |
| Twice as fast as declared | `p` | exact |
| One extra frame between two planned ones that are stamped a whole period apart | `p` | exact; two extra frames less than a period apart can merge |
| Three times as fast | `2p/3` | merges from the third frame on and warns once, if the window holds more than 8 real frames. Fewer than 8 stays exact because of the floor; at 8 the rounding of a stamp decides |
| One frame late, by up to a whole period | at least `p` | exact |
| A backlog: three or more frames inside one period | less than `p` | can merge; a block's first merge warns (§6) |
| One long gap | more than `p` | exact; older checkpoints are dropped |
| Window shorter than the period (`δ = 45`, `p = 60`) | any above | `n = 8`; planned frames need 2 entries |

The table holds while a block advances once in a frame. When time events between two frames get
instants of their own ([#1167](https://github.com/jscott3201/open-control-engine/issues/1167)), the
gaps are those between instants, and a host that keeps its period exactly can merge. That work has
to size or feed the ring for it.

**Where today's count applies** (`⌈2δ/p⌉ + 1 > T`), the declaration changes nothing for that block.
A host at its declared period then merges when `p < δ/T`, as it does today. A week's window at
`p = 60 s` gets 20,161 slots and is exact (322,688 B, against 2,097,264 B today). At `p = 1 s` it
keeps today's 131,072 slots, `2r` is 9.2 s, and it merges.

**A smaller ring makes a merge coarser.** The documented bound on the output's error,
`r·range/(2δ)`, is `range/(2n)`: at most 0.025 % of the input's range today, 6 % at 8 slots. The
warning is early, about one window before the first output a merge can change, but each block gives
it once (§6).

**What the script checked.** In binary64 Python, not the engine: every row of the table against an
unbounded history, for windows of 900, 1,800 and 7,200 s and for short ones; 5,968 random histories
at the allowed limit, with clocks up to `1.8e9` s (no merge); dense random frames (never a full
ring); and 117,941 pairs of one-decimal `δ` and `p`, of which 3,017 round down to a whole quotient.

| Rule (step at `f2190f46`) | Windows, s | State words of its windows, today → declared |
| --- | --- | ---: |
| AHU-0022 (150 s) | 900, 900, 7200, 7200 | 65,848 → 496 |
| HW-0011 (60 s) | six of 1800 | 43,284 → 816 |
| SYS-0006 (60 s) | two of 3600 | 28,828 → 512 |
| VFD-0004 (60 s) | six of 900 | 24,660 → 456 |
| VAV-0005 (60 s) | three of 1800 | 21,642 → 408 |

The words are arithmetic, with the 6 words of #1212. AHU-0022 is about to change its step and gain a
window (jscott3201/open-control-library#327). The issue's throwaway prototype measured the
whole child engine: AHU-0022 fell from 1,069,280 B to 12,836 B, with the sharing of #1262 included.

*(Added 2026-12-25, issue #1314.)* AHU-0022 has changed: at library `v0.4.0` its step is 30 s and
its windows are 120, 900, 900 and 900 s, which take 16,440 words without a period and 440 with it.
The other four rows still hold at `v0.4.0`.

## 3. The compiled blob

- **Field.** An optional sixth section after I/O: id 6, payload 8 bytes, the bits of the period in
  seconds. The header stays 52 bytes and its flags stay zero. The framing pass reads the section
  before any block is built, because the state length and the initial-state CRC depend on it.
- **Bytes.** A blob with no declared period has no section 6 and is byte-identical to today's. One
  with a period is 16 bytes longer. A payload that is not a legal period, or not 8 bytes, is
  `Malformed`. The format stays at revision 1 and changes in place. #1212 already moves the
  workspace to 0.14.0; if a release is tagged first, this change bumps the version (rule 10).
- **The format's document.** `docs/compiled-schedule-blob.md` says "The format has no optional or
  skippable sections." This change replaces that sentence: section 6 is the one optional section,
  and a decoder still refuses a section it does not know.
- **Loading.** `Executable::from_blob` and `CheckedExecutable::from_blob` take the recorded period.
  `Decoded` carries it, `Decoded::source()` passes it on to the encoder, and both `from_decoded`
  entries keep it. Without that a program with no window would lose it silently, because nothing
  else in its blob depends on it. The executables, `inspect_blob` and `oce-diff` show it.
- **Asking for another.** A second entry, `from_blob_declared(bytes, Option<FramePeriod>)`, refuses
  with `BlobError::FramePeriodMismatch { recorded, requested }`. Both executables get it. It
  compares after the structural pass, so that a malformed blob still reports `Malformed` first, and
  before any block is built. Each side can be "not declared". With it, firmware checks that its
  timer and its program agree.
- **Content id.** It does not change. It covers the class identity hash, which leaves the state
  length out, and it leaves out what the host configures ([content id](content-id.md)). So two
  blobs with one content id can have different bytes. A host that caches blobs by content id adds
  the period to the key.

## 4. The snapshot and the checkpoint

The layout and the checkpoint's program record belong to the
[snapshot note](engine-state-snapshot.md) (#1278, #1261), which reserves the place for the period.
This feature fills it:

1. One plain field for the period: the eight reserved bytes hold its bits. All zero bits mean "not
   declared", because zero is not a legal period. `from_bytes` refuses any other illegal value.
2. The field is compared bit for bit after the target platform and the ABI revision, and before the
   program identity. The identity covers each block's state length, so without this order the
   refusal would not name the cause.
3. The error is `EngineStateError::FramePeriodMismatch { snapshot, target }`, both optional. Its
   text prints both periods, or "not declared".
4. `EngineCheckpoint` holds the period in its program record. `to_snapshot` reads only the
   checkpoint, so it writes the period from there. `restore_checkpoint` compares it before the
   identity and refuses with the same error.
5. Both checks apply to every program, with a window or not, so that there is one rule.

The compatibility descriptor does not change: the period belongs to one loaded program.

## 5. A change of `delta` on a loaded program

`delta` is not a structural parameter. Today `set_param` and `resume` build new blocks and new
state, so the ring gets the size of the new `delta` and the run restarts. With a declared period
the same happens, with the same rule and the same period. The ring equals that of a fresh load of
the edited model. A larger `delta` can still exceed the state limit; `resume` then refuses and the
engine stays halted, as today.

## 6. The warning

The code stays `moving-average-coalesced`. **The warning comes once in every run for each window
block, at that block's first merge.** A rule with four windows can warn four times. A block's later
merges are silent, whether the run was restored or never stopped. The latch is a word of the block's
own state, so a block restored with it set does not warn. A new child, a new load or a `resume` with
edited parameters starts again. Today, silencing later merges hides an error of at most 0.025 % of
the input's range; with a declared period it can be 6 %.

Example: `δ = 1800`, `p = 60`. Two extra frames, at 245 and 250 s, merge once, warn and change no
output. Two hours later the host goes to 20 s frames. Of the next 300 frames 150 merge and 105
outputs change, by up to 0.49 for inputs between −50 and 50, and nothing is reported.

The latch stays as it was saved: a restored run must continue bit for bit. So the host has to keep
the warning (§7).

A block that the declaration made smaller (`n < T`) uses the new text:

> MovingAverage: frames closer than the declared frame period allows; checkpoints coalesced (window
> still spans delta)

A block that keeps today's count keeps today's text, because there the limit of the ring is the
cause. The new text is 116 bytes and today's is 120, so the storage that Checked mode reserves for
warnings does not grow. The number is not in the text.

## 7. What the documentation tells a host

`Engine::declared_frame_period()` returns what was declared, also before a load. "Time is
host-supplied" in [host responsibilities](../host-responsibilities.md) gains:

- The warning does not give the declared number; `declared_frame_period()` does.
- Declare the period your frames really have. A period too short costs memory only. Once two real
  gaps together are shorter than the declared period, outputs can change.
- The warning comes once in every run for each window block, at that block's first merge. From then
  on treat that block's window as inexact until a fresh start; its later merges are not reported.
- Keep each warning with the run, beside its snapshots, and show it again after a restore.
- With the cadence helper, give the same number to `Cadence::new` and to `FramePeriod`. The engine
  cannot read it from the helper, which sits above the facade.
- With uneven frames, declare the shortest normal gap. The gap of a `MaxGap` schedule is the longest
  one, so it is the wrong number here.
- Do not run a backlog of frames with stamps close together.
- Key stored blobs by content id and period. Keep the period beside a replay capture, which does not
  record it.

## 8. Pull requests and tests

| # | Pull request | Contents |
| --- | --- | --- |
| 1 | Blocks | `FramePeriod`, the shared constructor function, the slot rule, the second warning text. No caller declares a period yet; every golden is byte-identical. |
| 2 | Blob | Section 6, the decoder, `Decoded` and `source()`, `from_blob_declared`, `inspect_blob`, `oce-diff`, `docs/compiled-schedule-blob.md`. `BlobSource` gains a field, so **Breaking (API)** for `oce-graph`; **Breaking (format)**. The facade still passes "not declared". |
| 3 | Facade | After #1261: `EngineOptions`, the accessor, the seed, `resume`, `compile_blob`, the snapshot field, the checkpoint's program record and their error, host text, benchmark rows, the library rules. **Breaking (format)** for the snapshot. |

In this order no engine can declare a period that its blob or snapshot would drop. If a release is
tagged after #1261, the snapshot change of pull request 3 bumps the version too (rule 10).

The migration note of pull request 3 tells a host to declare its period in the upgrade that first
offers it. An upgrade refuses old snapshots anyway, so it costs no second cold start. A host that
declares later, or changes its period, starts every program cold once.

| Test | Passes when |
| --- | --- |
| Sizes | `n` for the cases of §2, `T` for a very short `p`, 8 for a very long one; no period gives today's lengths |
| Twice the real spacing | A period of twice the real frame spacing is bit-identical to no period, no warning. The cases are pinned: `δ = 1800`, `p = 60`, 30 s frames from 0.1 s; and `δ = 60`, `p = 0.2`, 0.1 s frames. Both fail without the `+ 1`; in a short window the floor of 8 would hide that |
| Three times the real spacing | One warning with the new text, before the first changed output; no warning for a window of 7 real frames |
| Allowed histories | Seeded stamps with every pair of gaps at least `p`: equal to the unbounded history; late frame, extra frame and long gap included |
| Backlog and dense frames | Each window block warns once; the ring never fills; the error stays within `range/(2n)` |
| Restored latch | A run that has warned is saved, restored and merges again, from a snapshot and from a checkpoint. Its outputs and its state are bit-identical to those of the run that never stopped, and that block gives no second warning |
| Very long window | One week at 1 s: today's ring and today's text |
| Period refusals | Zero, negative, NaN, infinite: typed error |
| Seed and `resume` | Children report the period and have its layout; after a change of `delta`, the state equals a fresh load's |
| Blob | Every undeclared golden byte-identical; round trip; facade and executable agree frame by frame; decode, `source()` and encode give the same bytes, also for a program with no window; hostile section 6; mismatch in both directions; same content id and class hashes |
| Snapshot | Mismatch in both directions, "not declared" included, raised before the identity, also for a program with no window; a run restored in mid-window continues bit for bit |
| Checkpoint | The same refusal from `restore_checkpoint`, for rings of equal and of different size; checkpoint, `to_snapshot`, restore keeps the period |
| Frame cost | A frame that merges allocates nothing. *(Amended 2026-12-25, issue #1314.)* Neither does one that warns, in the block and in a compiled program. At the facade the first warning of an engine allocates its record, as [slot frames](../complete-frame-contract.md#current-slot-indexed-execution-api) always did |
| Library rules | AHU-0022, VAV-0005, HW-0011, VFD-0004 and SYS-0006, each at its step in the pinned library commit: outputs bit for bit with and without the period, planned stamps and stamps up to 0.25 and 0.45 of a period off. The rule's output must take both values, and a period five times too long must change outputs in all five, so the test can fail |

The five graphs (151 kB at `f2190f46`) are copied into the engine's library fixtures, and the
library commit and each content id are recorded beside them. The test generates their inputs. The
library runs its own vectors with a declared period after it moves its engine pin.

`docs/benchmarks.md` gains two rows in the memory table and the same two in the slot-frame table:
"Windowed rule (AHU-0022), not declared" and the same with "declared" and the period. The period is
the rule's step at the pinned library commit. They are measured on the final build, not copied from
the prototype.

## 9. Left out

**Other rings.** `CDL.Discrete.TriggeredMovingMean` keeps its last `n` triggered samples. Its size
is a count, not a time, so a frame period says nothing about it. No other class is affected: every
other state length in `oce-blocks` is a small constant for its mode. The search covered every
`state_len` in the crate.

**Reading the latch.** The saved latch already says that a block has merged. A read-only call could
report it later without changing any state. That is a possible addition; no issue is filed for it.

## Differences from the design answer

These are differences from the first answer. The second one accepts them all.

1. **One more slot.** With `⌈2δ/p⌉` slots, `2r` equals `p` when the quotient is whole. A host
   exactly twice as fast is then on the limit, and the rounding of a stamp decides. For `δ = 1800`,
   `p = 60` and 30 s frames from 0.1 s, 6,000 frames gave 3 merges and 4 changed outputs, by up to
   0.19 for inputs between −50 and 50. For `δ = 60`, `p = 0.2` and 0.1 s frames, 2,168 of 6,000
   outputs changed. With one more slot there were none. It costs 16 bytes for each window.
2. **"One of three times warns"** is certain only when the window holds more than 8 real frames. At
   exactly 8 the rounding of a stamp decides, and below that there is no merge.
3. **"Late frames never merge"** is true for a frame up to one period late, not for a backlog.
4. **The execution mode is not a load option.** It is fixed by the constructor
   (`engine.rs`, `with_execution_mode`), so the period is too.
5. **Nobody can ask a blob for another period today.** The facade does not load blobs, and
   `Executable::from_blob` (`blob/executable.rs`) takes only bytes. The error needs the new entry of
   §3.
6. **The warning names the declared period in words, without its number.** The text comes from the
   `no_std` block crate, where printing a real number can link float formatting into firmware. Its
   budget allows no new `core::fmt` function (the cost was not measured).

## Decided

Design answers of 2026-12-24 on this note. No point is open.

- The extra slot (§2): yes.
- `from_blob_declared` (§3): add it.
- The warning text (§6): words only, no number.
- A snapshot with another period (§4): refused for every program, with a window or not.
- The five library rules (§8): copied into the engine's library fixtures.
- A second warning after a restore (§6): no.
- Order (§8): #1261 lands before the facade part.
