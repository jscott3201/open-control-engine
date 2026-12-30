# Benchmarks

Measured tick throughput and heap use for the Open Control Engine, recorded per run with the
commit, host and method that produced it.

## Read this first

**Historical throughput numbers are not gated.** Nothing in CI or in `.agents/gate.sh` re-measures those runs, so they
are a record of what was observed, not a promise about `HEAD`. A performance figure that no test
enforces drifts silently — the same failure mode that got a git SHA deleted from every provenance
record in [PR #204](https://github.com/jscott3201/open-control-engine/pull/204), and the reason
the numbers live here rather than in `README.md`, where they would be read as a standing claim.

Treat a run below as evidence about **that commit on that host**. To make a claim about a
different commit, measure the current contract with the compiled harness described below. The
retired execution profiles are not interchangeable with complete-frame work.

The complete-frame harness below now runs structural allocation assertions and emits non-gating
latency observations. Historical throughput runs retain their original method and limits.

## Engine, child and snapshot bytes

2026-12-25, engine at `1d728f2f` with the change of
[#1314](https://github.com/jscott3201/open-control-engine/issues/1314). Apple M5, arm64 macOS
27.4, rustc 1.97.1. Default features, locked dependencies. Debug and release codegen (workspace
thin LTO, one codegen unit) printed identical figures. These are observations of that revision on
that host, not a promise about `HEAD` and not a budget: no test pins a number, so a figure can
move with the code without failing anything.

The [memory harness](../crates/oce-api/tests/memory_observations.rs), a module of the
`frame_observations` binary, loads the same five fixtures as the complete-frame harness, a program
the size of an air handler, and one fault rule with and without a declared frame period, in each
execution mode. It counts requested heap bytes and
allocations on the measuring thread with the counting allocator the binary already links, after one
unmeasured load of the same fixture has settled process-wide initialization. It measures no time.
Print the figures with
`cargo nextest run -p oce-api --locked --profile ci --no-tests=fail --test frame_observations -E 'test(/^memory_observations::/)' --success-output immediate`.

- **Loaded engine:** heap kept by `Engine::with_options` and `load_cxf`, with the returned
  `LoadReport` and `LoadedModel` dropped. It includes the empty engine's own heap (672 B in
  Reference, 992 B in Checked), which the slot table's "CXF load retained" column leaves out.
  Without it a load of the controller keeps 688,680 → 704,543 B at this revision; the slot table,
  recorded with #963, shows an earlier one.
  The `Engine` value itself is a further 456 B wherever the host keeps it.
- **Seed:** heap kept by `Engine::into_run_seed` on such a load: the graph, the schedule, the I/O
  inventory, the load metadata and the program record.
- **Child:** heap one `RunSeed::fresh_engine` call adds beside its seed. The child shares all that
  the seed holds. It has its own blocks, state, parameter table, frame generation (with an index
  of the block paths) and, in Checked, candidate workspace.
- **Tuned program:** heap a child adds when the host first tunes it, with `halt`, `set_param` and
  `resume`: a graph of its own, which it keeps and which later edits write into, and a program
  record of its own, which each later edit replaces. The graph shares the names of blocks and
  connectors with the one it is made from, so the figure leaves those out. The record holds no name
  but the model id, and shares that. A dash marks a document with no parameter that a host can set.
- **Snapshot:** the length of `Engine::state_snapshot`, which is `Engine::state_snapshot_len` before
  any capture. It is the same before the first frame, after it and after any other.
- **Capture:** allocations and requested bytes summed over one `state_snapshot` call whose handle
  is dropped inside the measurement. The peak is the same number of bytes: the checkpoint and the
  snapshot are held together. **Held** is the heap an `EngineStateSnapshot` keeps while the host
  holds it: its bytes, two reference counts and padding.
- **Checkpoint:** heap one `Engine::checkpoint` keeps beside its engine: the connector values and
  the state words, in two allocations, or one for a program without state words. The program record
  is the engine's. `Engine::checkpoint_into` a checkpoint that has held the program, and
  `EngineCheckpoint::write_snapshot` into a buffer of the snapshot's length, allocate nothing, in
  every row.
- **Export:** the length of `Engine::program_manifest`.
- **Air handler:** no complete air-handler program is in the repository. The harness puts the eight
  Guideline 36 sequences of a multizone air handler with a relief damper into one root
  ([`air_handler.rs`](../crates/oce-api/tests/support/air_handler.rs)): 294 blocks and 719
  connectors. Nothing wires one sequence to another, and no name gets longer for it.
- **Windowed rule:** AHU-0022 of open-control-library
  ([copied](../crates/oce-api/tests/fixtures/library_rules/README.md)), a fault rule of 14 blocks.
  Four of them are moving windows, one of 120 s and three of 900 s. Its vectors run at 30 s, which is
  the declared period.

| Fixture | Loaded engine, R → C (B) | Seed (B) | Child, R → C (B) | Tuned program (B) | Snapshot (B) | Capture allocations / bytes | Held (B) | Checkpoint (B) | Export (B) |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| Arithmetic | 7,024 → 7,464 | 6,816 | 208 → 648 | – | 181 | 2 / 272 | 200 | 72 | 920 |
| Assertion | 6,862 → 7,348 | 5,982 | 880 → 1,366 | 1,568 | 154 | 2 / 248 | 176 | 72 | 880 |
| Controller (213-block G36) | 689,352 → 705,535 | 615,368 | 73,984 → 90,167 | 146,548 | 4,104 | 3 / 17,464 | 4,120 | 13,344 | 337,267 |
| Delay | 9,590 → 10,118 | 8,502 | 1,088 → 1,616 | 2,408 | 232 | 3 / 408 | 248 | 160 | 1,255 |
| Feedback | 6,513 → 6,961 | 6,160 | 353 → 801 | – | 161 | 3 / 288 | 184 | 104 | 1,025 |
| Air handler (294 blocks) | 1,016,087 → 1,038,739 | 931,125 | 84,962 → 107,614 | 223,520 | 5,923 | 3 / 24,184 | 5,944 | 18,240 | 536,200 |
| Windowed rule (AHU-0022), not declared | 176,035 → 309,527 | 41,035 | 135,000 → 268,492 | 7,676 | 131,936 | 3 / 264,280 | 131,952 | 132,328 | 15,955 |
| Windowed rule (AHU-0022), declared 30 s | 48,035 → 53,527 | 41,035 | 7,000 → 12,492 | 7,676 | 3,936 | 3 / 8,280 | 3,952 | 4,328 | 15,955 |

The seed, tuned program, snapshot, capture, held, checkpoint and export figures were the same in both
modes. A first named frame left every engine's heap where the load left it, so the loaded figure is
also the running engine's. A snapshot takes 132 bytes and the model id, 2 to 9 bytes for each
connector and 8 for each state word, so the controller's 521 connectors and 105 state words make
4,104 bytes. The export is 82 times as long because it spells a block's authored IRI in every
connector key that names the block. One export of the controller makes 11,057 allocations of
2,631,682 B in all and peaks at 1,267,610 B, 3.8 times its length; a held `ProgramManifest` keeps
930,735 B, its bytes and what was decoded from them. A Reference child of the controller adds 11 %
of what a Reference load keeps, and a Checked child 13 % of a Checked load. In every row a child is
the loaded engine less the seed, to the byte.

A host that runs one program on many units therefore needs the seed's heap once, and the child's
heap and one `Engine` value for each unit that keeps the seed's parameters. A unit tuned through
`resume` also holds its own graph and program record: for the controller in Checked, 146,548 B
beside the child's 90,167 B.

**What a declared period moves.** Without one, each of the four windows has 2,048 history slots,
together 16,440 state words. For a frame every 30 s they need 9 slots and three times 61, together 440
words. A loaded engine and a child each keep 128,000 B less in Reference and 256,000 B less in
Checked, which holds the state twice. A snapshot is 128,000 B shorter, and a capture asks for
256,000 B less, because it holds a checkpoint and a snapshot. The seed, the export and the tuned
program do not move: none of them holds state. The period itself takes 8 B in the program record
and 8 B in the `Engine` value, declared or not, so every seed, loaded engine and tuned program here
has 8 B more than the same harness printed before
[#1314](https://github.com/jscott3201/open-control-engine/issues/1314).

**What the program record moved.** Until
[#1278](https://github.com/jscott3201/open-control-engine/issues/1278) each capture built the
execution manifest again and dropped it. That change kept it, in the record that the engine, its
children and their checkpoints share.
[#1261](https://github.com/jscott3201/open-control-engine/issues/1261) keeps an identity and the
connector order instead, 152 B and 4 B for each connector, and took the names out of the snapshot.
The same harness on `ba74fc1a`, before both, on `a92c5370`, between them, and on `f268071a`, with
both, before the record also held a period:

| Fixture | Record (B) | Tuned program (B) | Snapshot (B) | `state_snapshot` allocations / bytes |
|---|---:|---:|---:|---:|
| Arithmetic | none → 2,263 → 164 | – | 1,094 → 181 | 119 / 17,698 → 100 / 13,801 → 2 / 272 |
| Assertion | none → 2,445 → 164 | 1,396 → 3,841 → 1,560 | 1,023 → 154 | 124 / 17,569 → 103 / 13,490 → 2 / 248 |
| Controller (213-block G36) | none → 261,312 → 2,236 | 144,304 → 405,616 → 146,540 | 381,079 → 4,104 | 12,236 / 4,388,320 → 11,153 / 3,486,807 → 3 / 17,464 |
| Delay | none → 3,492 → 172 | 2,228 → 5,720 → 2,400 | 1,516 → 232 | 179 / 24,443 → 153 / 18,902 → 3 / 408 |
| Feedback | none → 2,704 → 168 | – | 1,188 → 161 | 155 / 20,164 → 134 / 15,661 → 3 / 288 |

The snapshot column has the lengths after a frame; the earlier layout was 8 B shorter before the
first one. A loaded engine and a seed each keep the record's bytes, once for all children that keep
the seed's parameters. A child itself keeps what it kept.

**What sharing the program moved.** Until
[#1262](https://github.com/jscott3201/open-control-engine/issues/1262) a child shared only the
graph and the model id, and copied the schedule, the I/O inventory and the semantic warnings. The
same harness on `9826da04`, before that change:

| Fixture | Child before, R → C (B) | Child now, R → C (B) | Less for each child (B) |
|---|---:|---:|---:|
| Arithmetic | 1,636 → 2,076 | 208 → 648 | 1,428 |
| Assertion | 1,802 → 2,288 | 880 → 1,366 | 922 |
| Controller (213-block G36) | 294,500 → 310,683 | 73,984 → 90,167 | 220,516 |
| Delay | 2,958 → 3,486 | 1,088 → 1,616 | 1,870 |
| Feedback | 1,905 → 2,353 | 353 → 801 | 1,552 |

- **Loaded engine and seed:** 416 B more in every row. The three parts moved from the `Engine`
  value, 800 B before, to three heap allocations with reference counts. The value and the heap of
  one engine together grew by 56 B.
- **Snapshot, capture and held:** unchanged by it. A snapshot holds its own bytes, never a part of
  the engine.

This table was first recorded on 2026-12-18 at `a6f44d6f`. Between that revision and `9826da04`
only the controller's figures moved, each by about 0.1 % or less.

**What the figures depend on.** They are requested sizes, before the system allocator's rounding
and bookkeeping, and they are not resident memory. No allocation on these paths depends on debug
assertions. Beyond type layouts and lengths, which 64-bit targets share for one toolchain and
lockfile, they depend on one target detail: the standard library's hash tables size their control
bytes by the target's group width, 16 bytes with SSE2 on x86_64 and 8 with NEON on arm64
(hashbrown 0.17.1, the version rustc 1.97.1's standard library links), so each allocated table
is 8 B larger on x86_64. A loaded engine keeps up to three, the I/O inventory's path indexes; a
seed keeps the same ones, and its children share them and have none of their own. The loaded,
seed and child figures are therefore expected to carry over to 64-bit Linux on either
architecture to within a few tens of bytes (up to 24 B more on x86_64 for a loaded engine and a
seed), but were measured on one host only. The capture path uses no hash table. A portable snapshot's
length is the same on every target. A target-bound snapshot records the capture architecture and
operating system as length-prefixed strings, so its length, capture bytes and held bytes differ
between targets by an amount that follows the label lengths (`aarch64` is one byte longer than
`x86_64`). All six programs here are portable.

The harness asserts relations rather than numbers: a second load keeps the same heap as the first;
as a self-check of the harness, the empty engine's heap plus the load's delta is the loaded heap;
every child of one seed adds the same heap, exactly what a load keeps beyond a seed, so a copy of
any part of the program fails the check; a `state_snapshot` costs one checkpoint and its encoding, a
capture into a kept checkpoint and writing it into a kept buffer allocate nothing, and a dropped
checkpoint frees what it added; dropping a child frees exactly what it added, in any order and with
the seed there or gone; dropping the seed before children that were not tuned frees nothing, and the
last of them frees the program; tuning a child adds a graph and a record once, and dropping the seed
after its only child was tuned frees part of what the seed held; a Checked engine or child keeps
more than a Reference one, for its candidate workspace; a first named frame keeps nothing; a dropped
snapshot leaves no allocation and a repeated capture costs the same; a held snapshot keeps at least
its own length; each snapshot is its 30-byte header, the body length that header carries and a
16-byte trailer, within the 64 MiB cap; the first frame leaves the length alone; the snapshot
carries the SHA-256 of the manifest its engine exports; and the two modes write snapshots and
exports of equal length. These checks run wherever the `oce-api` suite runs: on a PR that runs the
determinism lane, that is x86_64 and arm64 Linux in debug and release codegen and the macOS arm64
cell; a docs-only or leverage-only PR runs none of them. The figures print only when success output
is shown.

## Capture, encoding and restore

2026-12-25, `a92c5370` before and after the change of
[#1261](https://github.com/jscott3201/open-control-engine/issues/1261). Apple M5, arm64 macOS
27.4, rustc 1.97.1, release codegen, Checked. Both builds ran in turn, three times each, on a
machine that other work shared. Each run reports the median of 9 to 25 batches of a call; a cell
gives the lowest and highest of the three runs. No test holds any of these times.

| Program | Connectors / state words | Copy alone | `checkpoint_into` | `write_snapshot` | `from_bytes` | Snapshot length (B) |
|---|---:|---:|---:|---:|---:|---:|
| Feedback loop | 11 / 5 | 0.014–0.015 µs | 0.044–0.047 µs | 0.63–0.64 µs | 0.37–0.38 µs | 290 |
| Controller (213-block G36) | 521 / 105 | 0.68–0.69 µs | 3.2–3.4 µs | 11 µs | 6.2–6.8 µs | 4,104 |
| Air handler (294 blocks) | 719 / 123 | not measured | 3.7–3.9 µs | 16–18 µs | 8.9–9.1 µs | 5,923 |
| `MovingAverage`, 300 s | 2 / 4,110 | 0.26–0.40 µs | 0.49–0.69 µs | 71–72 µs | 35–36 µs | 33,050 |
| `MovingAverage`, one day | 2 / 262,158 | 25–27 µs | 61–66 µs | 4.5–4.6 ms | 2.2–2.3 ms | 2,097,434 |

**Copy alone** writes the buffers without a check, which no public call does. The difference to
`checkpoint_into` is the validation of the live state. For the one-day window, whose 131,072 slots
are the most one `MovingAverage` holds, it is about 40 µs. Print both with
`cargo nextest run -p oce-api --release --locked --profile ci --no-tests=fail --lib -E 'test(report_capture_time)' --success-output immediate`.
The other columns and the table below came from a throwaway program over the public calls. The two
checksum passes over the bytes make up most of `write_snapshot`, which is why its time follows the
length.

| Call | Feedback loop, before → after | Controller, before → after | Air handler, before → after | One-day window, before → after |
|---|---:|---:|---:|---:|
| `checkpoint` | 0.08 → 0.08 µs | 3.0–3.2 → 3.3 µs | 3.7–3.8 → 3.8–3.9 µs | 61–67 → 62–63 µs |
| `to_snapshot` | 25–26 → 0.7 µs | 1.8–1.9 ms → 11–12 µs | 2.8–2.9 ms → 16–18 µs | 5.0–5.2 → 4.6 ms |
| `state_snapshot` | 26 → 0.7–0.8 µs | 1.9 ms → 14–15 µs | 2.9–3.0 ms → 20–21 µs | 5.1–5.3 → 4.6–4.7 ms |
| `EngineStateSnapshot::from_bytes` | 18–19 → 0.4 µs | 1.4 ms → 6.2–6.8 µs | 2.1–2.2 ms → 8.9–9.1 µs | 2.7–2.8 → 2.2–2.3 ms |
| `restore_checkpoint`, same program record | 0.09–0.10 → 0.09–0.10 µs | 4.8–4.9 → 5.1–5.5 µs | 5.7–5.9 → 5.9–6.2 µs | 119–129 → 119–165 µs |
| `restore_checkpoint`, from another load | 0.3 → 0.1 µs | 21–22 → 6.0–6.6 µs | 30–32 → 7.2–7.6 µs | 119–122 → 119–123 µs |
| `resume` with one edit | 9.6–9.7 → 12 µs | 755–780 → 980–1,070 µs | 1.2 → 1.5–1.6 ms | not measured |
| `load_cxf` | 95–98 → 100 µs | 7.0–7.1 → 7.3–7.7 ms | 11 → 11–12 ms | 89–115 → 113–114 µs |
| `program_manifest` | none → 26–27 µs | none → 2.0 ms | none → 3.1–3.2 ms | none → 6 µs |
| `ProgramManifest::from_bytes` | none → 19–20 µs | none → 1.4–1.5 ms | none → 2.2 ms | none → 4 µs |

`Engine::state_snapshot_len` reads a number, in about 1 ns.

**The program record.** A load, and a `resume` with edits, build it; a frame, a capture and a
restore do not. Until [#1278](https://github.com/jscott3201/open-control-engine/issues/1278) each
capture and restore did that work: at `ba74fc1a` a checkpoint of the controller took 682–727 µs, a
`restore_checkpoint` 627–656 µs and a `resume` with one edit 17 µs. The edited `resume` now takes
about 1 ms, of which SHA-256 over the manifest's 337 KB is about 0.6 ms: the same build without the
digest took 0.37–0.42 ms, so the FNV-1a-128 before it took about 0.4 ms. Of the 1,687 allocations
and 789,660 requested bytes of that `resume`, building the record makes 1,539 and 745,908. The cost
follows the size of the program, not of the edit, so a host pays it once for a `resume` that folds
in many edits.

## Checked and Reference execution

December 2026, Apple M5, arm64 macOS 27.3, rustc 1.97.1. These observations measure
the change in Reference frame cost since before #653 and the additional cost of selecting
Checked on the same host.

Checked, the default of `Engine::new()`, copies every connector value and every state word on each
frame that it evaluates, into memory reserved at load. The frame runs on the copy. When it succeeds,
the engine takes the copy over, advances the time and the frame sequence, and then delivers the
warnings. A numeric refusal discards the copy with its warnings: the last accepted outputs, state,
time and sequence stay, and the host can correct the input and try the same time again. Reference
runs in place, without the copy. The additional cost below is that copy and the numeric checks;
[host responsibilities](host-responsibilities.md) gives the refusals and the memory. Background: the
[design note](design/internal-nonfinite.md#what-an-unchanged-state-refusal-costs).

**[Owner rulings, 2026-12-10 (#653)](https://github.com/jscott3201/open-control-engine/issues/653#issuecomment-7600488632):**

1. **Checked is the host-facade default.** Conformance and oracle runs select
   Reference explicitly; production firmware keeps selecting Reference at compile time.
   The switch follows [#965](https://github.com/jscott3201/open-control-engine/pull/965)
   so its replay trace change can be measured independently of the new warning fields.
2. **The standing Reference cost is not accepted as permanent and does not block 0.9.0.**
   The release ships with the cost documented below.
   [#964](https://github.com/jscott3201/open-control-engine/issues/964) tracks compiling
   the numeric probe hooks out of Reference execution.

The [named-frame harness](../crates/oce-api/tests/frame_observations.rs) at `aad5ea05` uses
the same five fixtures, equal model time, 64 warmups and two timer boundaries as #959.
Separate release builds used `cargo test --release --locked -p oce-api --test frame_observations --no-run`;
the `oce-blocks` fingerprints contained only `alloc,std`. For each comparison, run one exact
libtest per process (`--nocapture`), 12 pairs alternating AB/BA. Each observation is the median
of five 2,048-frame batch means. Times are ns/frame. Paired Δ is the median of **B minus A
within each pair**; MAD is the median absolute deviation of those differences. The medians of
the two arms need not differ by Δ. A paired MAD is neither a confidence interval nor a timing
assertion. Only the measuring process held a machine-wide build slot during each retained session.

The SHA-256 prefixes are `b1a0fec7180b` (pre-#653 `924bfc5b`), `58f8732f721d`
(two independent, byte-identical `271d8fdd` builds), `6717d68c6cb2` (`271d8fdd` with
only `Probe::observe` returning `value`), and `3e5718b159c2` (two modes in one
qualification binary). The unmodified historical builds use
`report_frame_latency_without_a_flaky_ratio_threshold --exact --nocapture`. The
qualification binary adds `report_checked_frame_latency_without_a_flaky_ratio_threshold`.
The probe edit is a disposable Reference timing control, never a Checked correctness path.

**Named frames.** Each cell is paired Δ (MAD), in ns/frame. “Standing” compares the unmodified
tip with the pre-#653 base; “select Checked” changes only the mode in the qualification binary.

| Fixture | Standing: commit | Standing: prepare + commit | Select Checked: commit | Select Checked: prepare + commit |
|---|---:|---:|---:|---:|
| Arithmetic | −1 (3) | 0 (4) | +33.5 (4.5) | +32.5 (8) |
| Assertion | +9.5 (4) | +8.5 (9.5) | +46 (3.5) | +40 (4) |
| Controller | +373.5 (76.5) | +355 (51.5) | +678 (46) | +624.5 (18) |
| Delay | +6.5 (3.5) | +10 (4.5) | +35 (4) | +31.5 (3.5) |
| Feedback | +2.5 (6) | +0.5 (4) | +21.5 (8.5) | +23 (5.5) |

The identical binaries measured controller commit **+15.5 (23)** and prepare + commit
**−4.5 (27.5)**. Their observed scatter is about 23–28 ns, versus about 90 ns in #959;
this is an empirical resolution check, not an error bound. Against base, both controller
deltas exceed one paired MAD (about **6.1% / 5.2%** on baseline medians of 6,098 / 6,833 ns).
Restoring the real `observe` body in place of the identity adds **431.5 (67.5) / 431.5 (55)**
ns. This implicates how the probe sites compile into the linked Reference path; it does not
isolate the cost of a runtime branch from inlining or code layout. Reference does not copy
the candidate. Arithmetic prepare + commit was +30 (15) ns in #959; here it is **0 (4)**,
with an identical-binary result of **+5 (7)**. The earlier arithmetic cost is **unattributed**.

The direct comparison from pre-#653 Reference (`924bfc5b`) to Checked measures the cumulative
cost to a host. It has its own paired runs: the two comparisons above use different linked
binaries, so adding their deltas would not give this result.

| Fixture | Commit: pre-#653 Reference → Checked | Δ (MAD), ns | Prepare + commit: pre-#653 Reference → Checked | Δ (MAD), ns |
|---|---:|---:|---:|---:|
| Arithmetic | 136 → 159 | +22.5 (2.5) | 242.5 → 267 | +25 (4) |
| Assertion | 136.5 → 176.5 | +38.5 (6) | 192.5 → 234.5 | +42 (5.5) |
| Controller | 6,122.5 → 6,934.5 | +823.5 (63) | 6,859 → 7,706 | +876.5 (94) |
| Delay | 148 → 186.5 | +39 (2) | 236.5 → 273 | +36.5 (2.5) |
| Feedback | 81 → 112 | +31 (9.5) | 89 → 117.5 | +33 (10.5) |

**Slot frames and the cost of history.** The [slot harness](../crates/oce-api/tests/slot_cost_observations.rs)
loads fresh CXF in each mode, resolves slots and inputs outside the timer, times the first
frame once, then reuses the same legal inputs at time zero. The corpus uses the existing
corpus schedule's frame-zero values; this measures steady throughput, not the varying 160-frame
conformance schedule. Warm batches use 2,048 frames except for the maximum window (128) and
full arena (64), to bound multi-MiB traffic. A separate warmed frame measures heap use
outside both timers. For the two warning controls the graph is identical: the Boolean input
either silences all four assertions or emits four 1,024-byte UTF-8 messages every frame.
The corpus and stress runs each used 12 fresh Reference/Checked process pairs, alternating which
mode ran first. For each fixture, a process's warm observation was the median of its five batch
means; the table reports the median across 12 processes per mode and the median (MAD) of the
12 within-pair Checked-minus-Reference differences.

| Slot workload | Warm Reference → Checked (ns) | Paired Δ (MAD), ns | First Reference → Checked (ns) | CXF load retained, R → C (bytes) | CXF load peak, R → C (bytes) |
|---|---:|---:|---:|---:|---:|
| 46 G36 fixtures, equal weight¹ | 391 → 516 | +124.7 (3.3) | — | — | — |
| Cooling-only controller | 3,193 → 3,862.5 | +673 (21.5) | 10,896 → 12,854 | 512,713 → 528,364 | 2,093,261 → 2,093,261 |
| Relief fan group (largest candidate payload) | 3,225 → 4,638 | +1,426.5 (26.5) | 8,417 → 10,000 | 576,174 → 624,717 | 1,533,852 → 1,545,990 |
| Maximum `MovingAverage` (262,158 words) | 42 → 26,911.5 | +26,868 (216.5) | 792 → 26,063 | 2,143,312 → 4,240,815 | 2,148,367 → 4,245,870 |
| Full `TriggeredMovingMean` (4,194,304 words) | 38 → 599,146.5 | +599,108 (11,256.5) | 4,793,208.5 → 5,984,979.5 | 33,559,162 → 67,113,762 | 33,564,856 → 67,119,456 |
| Four quiet assertions | 56 → 79 | +24 (2) | 437.5 → 520.5 | 7,210 → 11,650 | 24,269 → 28,709 |
| Four publishing assertions | 115 → 200 | +85.5 (1.5) | 625 → 958.5 | 7,210 → 11,650 | 24,269 → 28,709 |
| Windowed rule (AHU-0022), not declared² | 312.5 → 2,129 | +1,832.5 (35) | 2,688 → 5,167 | 175,363 → 308,535 | 218,318 → 351,490 |
| Windowed rule (AHU-0022), declared 30 s² | 310 → 422.5 | +109.5 (9.5) | 1,188 → 1,625 | 47,363 → 52,535 | 95,582 → 95,582 |

¹ Average the 46 per-fixture observations within each process, then pair the processes.

² Measured on 2026-12-25 with the change of
[#1314](https://github.com/jscott3201/open-control-engine/issues/1314) on `1d728f2f`, by the same
method in a run of its own (`slot_cost_observations::reference_windowed_rule` and
`checked_windowed_rule`), after one unmeasured load. Apple M5, arm64 macOS 27.4, rustc 1.97.1,
release codegen. The Mac was not idle: two builds of another project ran, and the load average was
5.6 on 10 cores. Compare these two rows with each other and not with the rows above, which were not
measured again. The declared period makes the warm Checked frame 1,702 (24) ns shorter, because
Checked copies the whole state for each frame and the windows are 128,000 B smaller. It does not
move the Reference frame, +1.5 (12) ns, which copies no state.

Retained and peak are additional heap bytes during `load_cxf` on the measuring thread, with
the fresh `Engine`, input document and harness outside that scope. The warmed slot frame's
additional peak was **0 B** in both modes on all 52 rows. The median process high-water
RSS (`/usr/bin/time -l`, includes harness and allocator) for the entire corpus run was
10,960,896 → 10,944,512 B; for the four stress rows together, 40,452,096 → 76,185,600 B.
These are neither blob-decode peaks nor the sum of the individual models' footprints.
For comparison, the existing full-arena blob test measured 33,555,644 B live after Reference
decode, 33,554,504 B of candidate arrays and 96 B of workspace, for a Checked peak of
67,110,244 B while decoding the same blob. The retained and peak columns are from the revision
this run was recorded with, [#963](https://github.com/jscott3201/open-control-engine/pull/963),
merged as `4c4eec57`, and are not re-measured; for the controller's retained heap at a later
revision see [Engine, child and snapshot bytes](#engine-child-and-snapshot-bytes).

**What is copied.** The warm-copy control uses the decoded fixture's real array lengths,
separately copying `values` + `words` and gather/shadow workspace. Each cell times just that
loop, not the swap or scheduler. Under Checked, arrays are copied even when the ring is
mostly unoccupied; success does not copy them back. The current driver copies workspace as
well because scratch tails and initial-event flags can remain observable. The isolated loops
give the scale of the work, not an additive decomposition of frame latency.

| Shape | Values + words (B) | Workspace (B) | Array copy (ns) | Workspace copy (ns) |
|---|---:|---:|---:|---:|
| Arithmetic | 72 | 48 | 3 | 5 |
| Assertion | 72 | 24 | 3 | 4 |
| Controller | 13,448 | 1,851 | 474.5 | 26 |
| Delay | 160 | 48 | 6 | 5 |
| Feedback | 104 | 24 | 5 | 4 |
| Relief fan group | 48,232 | 144 | 834.5 | 7 |
| Maximum window | 2,097,312 | 24 | 24,038 | 5 |
| Full arena | 33,554,504 | 96 | 569,392.5 | 8 |

The four-warning frame over its quiet control cost 60 ns in Reference and 120 ns in Checked;
the paired difference of those increments was **+61 (1.5) ns**. This includes assertion,
buffer and delivery work, not just text copying. The full-arena result is instead dominated
by copying state: the isolated array copy was 0.569 ms against a 0.599 ms warm frame delta.

## Complete-frame observations

2026-09-19, implementation working tree based on `64e7ba83ff78a6d07750502d0f3f037b8b39f519`.
Apple M5, aarch64-apple-darwin, macOS 27.0 (26A5425a), Rust 1.97.1. Default features, locked
dependencies; dev/debug and release (workspace thin LTO, one codegen unit). These are local
observations, not hosted x86_64/arm64 qualification, equipment cadence or universal speed claims.

The historical version of [`frame_observations.rs`](../crates/oce-api/tests/frame_observations.rs)
used five representative fixtures. Load was excluded. Constant schema-valid synthetic inputs were staged once for legacy tick;
native frames supply the same complete values each time. Equal model time 0.0 deliberately tests
repeat transitions. After 64 warmup calls, five 2,048-call batch means are measured, alternating
commit/tick order. Commit timing excludes preparation and outer plan-batch allocation but includes
plan and result destruction. End-to-end preparation+commit is also reported. Legacy tick includes
its MemStore snapshot where inputs are bound, uses no-op diagnostics and produces no retained frame,
so this is a cost comparison between different contracts, not an equivalent-work speedup.
Only this test was scheduled during explicit measurements; other machine activity was not controlled.

Median of five batch means, nanoseconds per call:

| Case | Debug tick | Debug commit | Debug prepare+commit | Release tick | Release commit | Release prepare+commit |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Add arithmetic | 211 | 390 | 1,357 | 34 | 76 | 171 |
| Sampled delay | 345 | 518 | 1,473 | 42 | 79 | 158 |
| Zero-input Pre feedback | 282 | 471 | 533 | 35 | 68 | 69 |
| 213-block G36 controller | 18,631 | 17,714 | 26,550 | 2,578 | 2,557 | 3,246 |
| Assert, zero boundary outputs | 214 | 466 | 993 | 28 | 79 | 126 |

Commit batch-mean ranges (debug / release ns): arithmetic 388–399 / 63–78;
delay 488–526 / 78–86; feedback 419–473 / 63–69; controller 17,625–17,951 / 2,538–2,637;
assertion 453–475 / 72–91. These short samples expose host drift, not tail latency or confidence
intervals. No timing value or ratio is an assertion; the functional determinism tests are separate.

The historical debug/release harness asserted the exact allocation formula over 128 preparation+commit
repetitions per fixture and zero outstanding allocations after drop, with a 1,024-byte positive
control. It counts the synchronous thread only. N is logical inputs, T fan-out targets, B boundary
outputs and D emitted warnings (these cases have at most one):

| Case | N / T / B / D | Preparation allocations / bytes | Commit allocations / bytes |
| --- | --- | --- | --- |
| Add | 2 / 2 / 1 / 0 | 4 / 120 | 2 / 66 |
| Delay | 2 / 2 / 1 / 0 | 4 / 120 | 2 / 59 |
| Pre | 0 / 0 / 2 / 0 | 0 / 0 | 3 / 114 |
| Controller | 14 / 43 / 10 / 0 | 16 / 956 | 11 / 1,136 |
| Assert | 1 / 2 / 0 / 1 | 3 / 64 | 3 / 262 |

Preparation uses N+2 buffers for nonempty N. Historical commit capture used B+1 buffers for nonempty B, with
`B * size_of::<(String, Value)>() + sum(path_bytes)` bytes; zero B allocates none. Each warning
copies its source/message and grows a Vec geometrically (one warning uses four event slots).
Value cloning preserves bits and shares immutable String payloads. This reference-mode budget is structural:
no shadow RunState, whole-engine copy or rollback. Existing evaluator allocations, notably wide
Sort, remain a separate baseline cost; this fixture census does not erase them.

The shared evaluation-core extraction based on `8ea3e8f38d580868179bfa985b443b71ca3b86c1`
re-ran this exact census in debug and release on aarch64-apple-darwin/Rust 1.97.1: all five
preparation/commit counts and byte budgets above remain unchanged. The latency test also ran,
but these observations are not a speed gate or a before/after performance claim. The historical
timing table above is not re-blessed. The frame-only contraction removes the legacy comparison;
the current harness measures commit and preparation-plus-commit only, retaining the allocation
formula checks. All accepted frames now retain warnings. No current latency claim is inferred from
the historical tick columns.

Canonical replay delivery additionally retains the accepted inputs in every completed receipt:
N canonical path buffers plus one N-pair vector for nonempty N, costing
`N * size_of::<(String, Value)>() + sum(input_path_bytes)`. Prepared Values move into this vector;
there is no second value-byte copy. Placement capture scans block classes under the state policy.
The current harness asserts these added counts/bytes over the same 128 repetitions with zero retained
allocations after drop. The historical table above is not a current total or latency prediction.
Record encoding/decoding is separate opt-in work; the [replay contract](replay-record.md) documents
its caps and streamed-host allocation evidence, not a speed claim.

Run observations explicitly with `--success-output immediate --test-threads 1` on the focused
`frame_observations` nextest binary. It is also included in the existing oce-api matrix test set
(debug and release codegen, per PR);
normal success-output suppression hides passing timing logs, but allocation checks still execute.
Use `--locked --profile ci --no-tests=fail` for debug and
`--locked --profile ci-release --cargo-profile release --no-tests=fail` for release. The full
repository gate remains [`.agents/gate.sh`](../.agents/gate.sh), not this measurement selection.

## `sqrt`: `libm` software versus the hardware instruction (issue #399)

2026-11-08, working tree based on `84cc1a1`. Apple M5, aarch64-apple-darwin, Rust 1.97.1, release
(thin LTO, one codegen unit). Since GitHub #428 every core `sqrt` is `libm::sqrt`, and with the
`libm` `arch` feature currently off (`default-features = false`) that is a software routine, where
`f64::sqrt` lowers to `fsqrt`. Both are correctly rounded, so the question is cost only. Feature
unification by a future dependency could turn `arch` on; that would change speed only, with no
determinism effect, because `sqrt` is correctly rounded either way.

- **Per call** (standalone loop, 2^20 calls, best of 21): `f64::sqrt` 0.50 ns, `libm::sqrt` 2.77 ns —
  about 2.3 ns more per call.
- **Per frame** (`frame_observations.rs` commit, two binaries differing only in the `CDL.Reals.Sqrt`
  call, run alternately ten times each, 50 batch means per cell): a one-block `Sqrt` model,
  median 93 ns with `libm` against 90 ns with `std`, minimum 79 ns for both; the unchanged `Add`
  model in the same binaries moved 123.5 against 115.5 ns, so run-to-run noise (about 7 %) exceeds
  the difference. The 213-block G36 controller calls no `sqrt`; its medians were 5,166 against
  5,122 ns, within the same noise.

No frame measurement separates the two above the 2 % threshold the issue set, so `math::sqrt` keeps
the one `libm` path in every build. A model dense in `Sqrt` blocks or psychrometric blocks would be
the case to re-measure; the `libm` `arch` feature, which routes `sqrt` to the instruction on
aarch64 and x86_64 without `std`, is the lever that would keep one path.

## What the historical throughput runs measured

The now-retired steady-state `Engine::tick()` on real G36 fixtures, through the then-public facade:
`Engine::in_memory()` → `load_cxf()` → `tick()`.

- **Load is excluded from the tick figure** and reported separately. Loading happens once;
  ticking happens forever, so blending them would flatter the result and describe neither.
- Ticks are run for a fixed wall-clock window after a warmup, so first-touch page faults and any
  lazily initialised state land in the warmup rather than the measurement.
- The clock is read in batches, so the timing call is not itself the workload.
- Time advances monotonically. The engine rejects time regression, so `t` only ever increases
  across warmup and measurement.

## What is *not* measured

Stated explicitly, because the gap between these and the numbers below is where a wrong
conclusion would come from.

- **Load / parse / resolve throughput** beyond the load table below and the `load_cxf` row under
  [Capture, encoding and restore](#capture-encoding-and-restore).
- **Tail latency.** These are means over millions of ticks. For equipment control the tail
  usually matters more than the mean, and one property that governs it — whether the evaluator
  thread allocates during a block tick — is gated separately and much more strictly, by
  `crates/oce-blocks/tests/tick_allocation_census.rs` (registry-wide, with a positive control),
   which runs per-PR. Current facade frame allocation and frame-purity checks also run
   per-PR in `frame_observations.rs` and `frame_purity.rs`. Historical throughput is not gated.
- **Multi-core or concurrent engines.** Single engine, single thread.
- **Any architecture other than the one in the run header.** CI runs a determinism matrix across
  x86_64 and arm64 precisely because one machine does not speak for both. The byte figures in
  "Engine, child and snapshot bytes" are expected to carry over to within a few tens of bytes,
  for the reasons given there, but were measured on one host only.
- **Time on 64-bit ARM Linux, and the time of a snapshot capture.** No observation in this file
  comes from 64-bit ARM Linux. The hosted arm64 runner is a shared virtual machine, so a timing
  from it would say little about a device; such a run waits for target hardware or a clear need
  ([owner decision of 2026-12-18 on #1243](https://github.com/jscott3201/open-control-engine/issues/1243#issuecomment-7860224014)).
  A capture is reported in allocations and bytes, not time.
- **Resident memory and allocator overhead.** The byte figures are requested heap sizes on the
  measuring thread, not what a process's allocator or operating system charges for them.
- **A footprint call.** The facade offers no method that returns the heap an engine or a seed's
  child owns: a host reads the figures above or counts with an allocator of its own.
  [#1252](https://github.com/jscott3201/open-control-engine/issues/1252) is the design issue for
  one.
- **Storage.** `oce-api` calls no storage port. The runs below date from before that and used the
  in-memory store.

## Runs

The runs in this section are the oldest on the page. The first table times the removed `tick()`, the
second `load_cxf`. Later measurements have sections of their own above.

### 2026-07-30 · `b5b19e7` · Apple M5 (10 cores) · rustc 1.95.0 · macOS 26.6 · `--release`

Warmup 20,000 ticks · 2.0 s measurement window · `dt` = 1.0 simulated second per tick.

| fixture | CDL class refs | ns/tick | ticks/sec |
| --- | ---: | ---: | ---: |
| `cooling_only_controller` | 222 | 2,508 | 398,801 |
| `multizone_vav_relief_fan_group` | 228 | 2,706 | 369,558 |
| `multizone_vav_supply_fan` | 71 | 755 | 1,325,349 |
| `ahu_economizer` | 12 | 141 | 7,095,155 |
| `vav_single_zone` | 8 | 144 | 6,932,518 |

Repeated back to back; the two runs agreed within ~2% on the large fixtures and ~6% on the
smallest. Measured on an otherwise idle machine — an earlier attempt taken while a parallel build
was running produced numbers that were not reproducible, which is why the method above insists on
it.

### Load, same commit and host — 60 iterations per fixture

Reported as first / median / min in one process, because a single first-call figure carries
process-start and page-cache cost.

| fixture | KiB | first ms | **median ms** | min ms | first÷med | MiB/s at median |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| `cooling_only_controller` | 409 | 7.84 | **2.62** | 2.48 | 3.0× | 154 |
| `multizone_vav_relief_fan_group` | 366 | 2.55 | **2.12** | 2.02 | 1.2× | 169 |
| `multizone_vav_supply_fan` | 112 | 0.89 | **0.68** | 0.66 | 1.3× | 159 |
| `ahu_economizer` | 16 | 0.14 | **0.11** | 0.10 | 1.3× | 144 |
| `vav_single_zone` | 14 | 0.11 | **0.09** | 0.08 | 1.3× | 150 |

These numbers were measured before #230, which added a working-clone `@context` expansion pass to
ingest; load cost moved roughly +9–12% there, tick cost not at all.

**Correction to an earlier revision of this file.** It reported `11.0 ms` for
`cooling_only_controller` and placed the "runs agreed within ~2%" sentence where it read as
covering that column too. Both were wrong. That figure was a **single first call in a cold
process** — it is the first fixture measured, so it absorbed process start and page-cache misses.
Measured properly it is **2.62 ms**, a 4.2× overstatement. A second process invocation shows the
same fixture's first/median ratio collapse from 3.0× to 1.3× once the page cache is warm, while
every other fixture sat at 1.1–1.5× in both runs. The tick figures above were unaffected: they were
always taken after a 20,000-tick warmup, which is exactly the discipline the load column lacked.

**Observation — load throughput is flat.** 144–169 MiB/s across a 29× size range, through the whole
`load_cxf` pipeline: `import_cxf` (JSON-LD parse **and** resolve to a flat ground ModelGraph),
`flatten`, §7.10 attribute unification, structural validation, then the build tail (registry,
schedule, state, outputs, io, params, store recovery). That is not a JSON parse, so a plain parser
MB/s intuition does not apply. The measured revision re-ran pure validation in the build tail.
Current `load_cxf` validates once before entering `build_validated_model_in_memory`
and calls no storage port (GitHub #390). The historical table includes the cost of the second
validation and the storage calls.

**Observation — cost is linear in block count.** Across a 28× size range the per-block cost holds
at roughly 11 ns (11.3 / 11.9 / 10.6 / 11.8 ns for the four largest). `vav_single_zone` is the
exception at ~18 ns per block, and it is the expected one: at 8 blocks the fixed per-tick overhead
(finite/monotonic time checks, output refresh) stops being amortised. No superlinear term is
visible, so a sequence twice the size costs about twice as much.

**Caveat on "CDL class refs".** That column counts CDL type references in the fixture's JSON-LD.
It is a proxy for scheduled block count, not the count itself, so the per-block figures are
indicative rather than exact. The linearity across 28× is the load-bearing part and does not
depend on the proxy being tight.

**In deployment terms.** `cooling_only_controller` is the largest fixture *document* in the corpus
(409 KiB; 213 blocks and 268 connections after import) and ticks in ~2.5 µs. Building control
sequences run at a 1 Hz cadence or slower.

> **Correction, 2026-07-31.** This paragraph previously called it "the largest sequence in the
> fixture corpus (213 instances, 377 edges)". Both halves were wrong: `relief_fan_group` imports
> to 226 blocks, more than this fixture's 213 (pinned at
> `crates/oce-cxf/tests/resolve_g36_relief_fan_group.rs:145-146`), and 377 was the pre-import
> `isConnectedTo` count, not the 268 connections the tick loop actually runs. The measured timing
> above is unchanged and was not re-run — only the description of what was measured is corrected.

## Reproducing a run

Use the repository's compiled `frame_observations` nextest binary for current measurements, with
the focused settings above. It submits a complete frame on every iteration and separately reports
commit-only and preparation-plus-commit cost. There is no sparse staging or implicit hold-last
benchmark profile. Historical tables retain the method and limits of their recorded revisions;
they are not predictions for the frame-only facade. No older timing table has been regenerated.

Run it on an **idle** machine, and run it at least twice — a figure that does not reproduce is not
a measurement.

**To measure load rather than ticks**, loop the `Engine::new()` + `load_cxf` pair on its own
(60 iterations is plenty) and report **first / median / min**, not a single call. The first call in
a cold process absorbs process start and page-cache misses; on the largest fixture that inflated the
figure by 3× and produced the erroneous `11.0 ms` corrected above. Reporting only a median hides the
cold cost from anyone who cares about startup, and reporting only a first call is simply wrong —
report both. Time `Engine::new()` inside the measured region and let the engine and the returned
`LoadedModel` drop outside it, since teardown is not part of load.

## Adding a run

Give a new measurement a section of its own above
[What the historical throughput runs measured](#what-the-historical-throughput-runs-measured), and
name the date, short SHA, host, toolchain and profile in it. Never edit an older run to match a
newer one: the value of this file is the trend, and a rewritten history has no trend in it. If a run
regresses, record it and say so — that is the entire point of keeping the record.
