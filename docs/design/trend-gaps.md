# When does a silent commissioning trend stop counting?

**Owner decisions — #793, tracked by #1013, reviewed in GitHub #1049.**
The [commissioning contract](commissioning.md) holds the last trend value to `stop`
unless the reference sets `maxGap`. A dead logger and a live point inside its
deadband can produce identical rows.

## What promise does the site make?

**1. Opt in per unsampled reference.** Set `maxGap` in positive finite model seconds, applying
independently to each compared output, either reference role, all types. Reject null,
zero, negatives and effective `sampling` (including inherited sampling) with a typed
error. Keep `sampling-required` for unsampled aligned-grid pending #792. Omission means
unlimited hold and byte parity for canonical specs, IDs, receipts, curves and CLI output.
Choose a limit only with a known refresh guarantee, allowing for jitter. A logged repeat
refreshes age even inside the deadband; engine frames, input substitutions, other points
and synthetic carries never do. No inferred cadence or deadband exemption.

**2. Expire the hold, not the entire gap.** A later outage
must not erase an earlier measured failure. Collapse equal timestamps last row wins.
For an actual log at `s`, admit through `e = s + maxGap` **inclusive**. A new row at `r`
owns `r`; if late, only `(e,r)` is stale. With no successor through `stop`, exclude
`(e,stop]` if nonempty. Clip to the closed window; age the pre-window seed from its
actual time. An expired seed allows recovery on the next row. If either series lacks
a sample at or before `start`, retain decision 16: `no_data`, no instants, no `last_sample_t`.

Round the sum once in binary64 model time; compare exactly, without snapping or epsilon.
Refuse non-finite or non-advancing expiries and distinct cuts collapsed by the shift to
window seconds. Insert effective expiries in the union. Classify each exact instant
once for counts and its following open stretch separately for duration and coverage:
an eligible expiry can fail at zero duration even though the following stretch is stale.

## Can partial evidence pass?

**3. Unmasked staleness prevents a pass.** Count masked first, then uncovered (input refusal **or** stale),
then compared. Keep aging and accepting logs through both exclusions. Apply #745:
eligible-only window ranges, original coordinates, separate bands, no tolerance or
interpolation across gaps. Keep the eligible left limit at an exclusion, never the
excluded value. A restart at `stop` compares only the new pair, even under #792:
no prior level reaches it. At an eligible expiry opening a gap, error and bound
curves show the judged value followed by `nan` at the same coordinate. The marker
breaks the curve but is not a second instant or envelope input.

Report `fail` for any eligible failure (including non-finite
engine output), else `no_data` for zero comparisons **or any unmasked staleness**, even
over an input refusal, else `pass`. Input-only gaps retain today's rule. Across outputs
keep `fail` before `no_data` before `pass`; only a pass sets `passed` and permits exit 0.

**4. Hash the limit and coverage evidence.** Bind `maxGap` into `spec_id`; add `time.max_gap`
and per-output stale fields to the hashed receipt only when enabled. For seeded outputs
keep `last_sample_t` as the actual last log through `stop`, even if expired or masked.
Without a seed there is no hold to expire: omit `last_sample_t` (never null, `start`
or a later row), report an empty list and zero stale totals. The output stays `no_data`.
Report `stale_intervals` as maximal unmasked stale
pieces in model seconds with both endpoint inclusion flags, first 64 chronologically,
uncapped `stale_intervals_total` and `stale_time_s` summed in order before truncation. Include input
overlaps once. Instant counts alone can miss an entire open gap.

## Independent acceptance checks

Hand-union closed freshness intervals and subtract them from unmasked time; check
endpoints separately. Assume matching values, valid seeds and `maxGap = 60` s:

- `[0,3600]`, rows at 0, 50, 100: `(160,3600]` costs 3,440 s, output and run `no_data`;
  omit the key and reproduce the old pass bytes. A mismatch at 50 still fails.
- `[0,120]`, rows at −60 and 120: only the endpoints are fresh. A mismatch at 120
  fails for zero seconds. Add a row at 0 and refresh at 60: pass. Move that refresh
  one representable time later: `no_data` even with no intervening representable time.
- Rows at 0 and 100, stop 120; mask `[50,80)`, input outage `[70,90)`:
  stale report `[80,100)`, 20 s, `no_data`. Extend the mask to 100: pass.
- `[0,120]`, only row at 0, mask `[60,120)`: only `stop` is unmasked and stale.
  Report one interval `[120,120]`, both endpoints included, `stale_time_s = 0`,
  `no_data` despite the earlier matches.
- `[0,120]`, no mask, Boolean trend logs `false` only at 0. The engine alone switches
  from `false` to `true` at 60. Expiry is inclusive, so the mismatch at 60 wins over
  stale `(60,120]`: `fail` with `exceedance_time_s = 0`.

Before replay add at most one cut per in-window trend row plus one seed to the existing
instant bound `N`. Charge enlarged `N` for discrete and `2N−1` for Real, including
lowered caps, `ΣN(1 + indicators) ≤ 2²⁴` and applicable aligned work. Merge in linear
time; share envelope budgets across spans. Pin typed `too-many-points` one over each
cap, 64/65 intervals, epoch rounding, both roles and repeat-run receipt/curve bytes.
