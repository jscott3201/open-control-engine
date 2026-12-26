# oce-registry

`Resolved::verify_detailed` returns a `VerificationError` with the same `refusal`
as `verify`, plus the failing file or field (`at`), optional underlying `cause`
and engine `diagnostic_codes`. `Refusal::MEANINGS` pairs the stable codes with
their explanations for `oce vocab`.

Offline reader and verifier for [`oce/registry/v1`](schema/registry.schema.json).
The library generates the index. The schema describes its closed records; `Index::read`
also enforces canonical UTF-8 (sorted keys, two spaces, LF, final newline), ASCII
ordering of rows by id and files by path, stamp consistency, paths and budgets.

1. Parse `Selector::parse("ID@oce:canon1:…")` before acquiring the index.
2. Pass decompressed bytes to `Index::read`, then call `index.resolve(&selector)`.
   `bases()` lists stamped provenance nearest first, without inheritance or downloads.
3. Read exactly `files()` under `path()` from the same snapshot. Bound streams **before**
   allocating and while reading. Pass a `BTreeMap<String, Vec<u8>>` keyed by the relative
   paths to `Resolved::verify`. Publish only on success. The caller owns transport,
   its 120-second deadline, snapshot evidence and publication.

Ids match `[A-Za-z0-9][A-Za-z0-9_-]{0,251}` so `ocl:` plus an id fits the authoring
limit. Each path component uses only ASCII letters, digits, `_`, `-` and `.`, is
nonempty, has no trailing dot and cannot name a Windows device even with an extension.
Ids are unique ignoring ASCII case, and exclude device names. Display fields `name`
and `g36` exclude C0, DEL and C1 controls, zero-width and directional marks
(U+200B–U+200F), line and paragraph separators (U+2028–U+2029), bidi embeddings,
overrides and isolates, invisible operators and deprecated formatting controls
(U+202A–U+202E, U+2060–U+2064, U+2066–U+206F), U+00AD, U+061C, U+180E and U+FEFF.
Bundle directories are exclusive; no case aliases,
including shared parent spellings. Faults use `faults/<equipment>/<id>`; routines
use a directory below `routines/g36/`. Mutants are paired by stem under `mutants/`.

Limits: 8 MiB index, 4,096 rows, 12 nested containers, 1,024 UTF-8 bytes per string,
256 bytes and 16 components per directory or bundle-relative path, 64 files per row, 16 MiB per file,
64 MiB per bundle, 32 base edges. Existing authoring, engine and verification limits
also apply. `Refusal::code` and `exit_code` distinguish clean misses from bad input.

The manifest authenticates file bytes relative to the selected snapshot. The verifier
re-emits CXF, checks identity, replays exact vectors and requires every mutant caught
by a value mismatch or missing diagnostic. The replay is `oce_verify::run_vectors`, so every
vector runs in Reference and in Checked execution: a frame that a host would refuse is
`verification-failed` with the cause `checked-refused` when the comparison itself did not fail.
Same-version receipts must reproduce
byte for byte. Across versions we reconstruct the canonical passing receipt with
the stamped version, stored timings and first catches, recompute its id and compare
all bytes. Each catch must reference a scenario and expectation at a valid tick:
a missing diagnostic at its instant, or a mismatch in its window with the declared
output, typed expectation and a same-type actual with different bits.
A receipt stamped before receipts recorded the Checked run (engine 0.13.0 and earlier) is
`receipt-mismatch` with the cause `no-checked-run`: the library verifies and stamps the bundle
again. A file that is no receipt of a vector set is `malformed-receipt`. A run in which the two
execution modes disagree is `verification-failed` with the cause `execution-modes-differ`, a fault of
the running engine and not of the bundle. `VerificationError::explanation` and its `Display` say each
of these in a sentence.
`Verified::differing_catches` lists mutant CXF paths in vector order where the
stored first catch differs from fresh replay. An unlisted mutant's catch is confirmed
by replay. A difference is informational: we cannot prove what an older engine produced.
Verification is
evidence of behaviour on these vectors, not deployment permission.
