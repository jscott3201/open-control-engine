# Unicode 17.0.0 CXF invisible characters

The shared `oce_diag::is_cxf_invisible` table covers characters that can hide a
spelling change or introduce a visually ambiguous space or line boundary. It
does not fold look-alikes or classify private-use characters as invisible.
`char::UNICODE_VERSION` and every scalar are checked against the union in
`invisible_policy_matches_the_unicode_union_on_every_scalar`.

In addition to the `Cc` and `Cf` excerpt below, extract the separator sections
with `sed -n '1,8p;3500,3526p' DerivedGeneralCategory.txt` and the default
ignorables with `sed -n '1,8p;10703,10750p' DerivedCoreProperties.txt` from
`https://www.unicode.org/Public/17.0.0/ucd/DerivedCoreProperties.txt` (SHA-256
`24c7fed1195c482faaefd5c1e7eb821c5ee1fb6de07ecdbaa64b56a99da22c08`).
To regenerate, take the inclusive hexadecimal intervals before `;` on all
non-comment data lines in the three excerpts. Remove U+0020 (ordinary spaces
inside lexical terms are significant), sort, and merge overlapping or adjacent
intervals. The result is 4,289 code points in 29 ranges.

Run this from the repository root to print the replacement body of `RANGES`
in `crates/oce-diag/src/quoting.rs` from the three checked-in excerpts:

```sh
python3 - <<'PY'
from pathlib import Path

points = set()
for source in Path("crates/oce-cxf/tests/fixtures/unicode").glob("Derived*.txt"):
    for line in source.read_text(encoding="utf-8").splitlines():
        data = line.partition("#")[0].strip()
        if data:
            span = data.partition(";")[0].split("..")
            points.update(range(int(span[0], 16), int(span[-1], 16) + 1))
points.remove(0x20)
ranges = []
for point in sorted(points):
    if ranges and ranges[-1][1] + 1 == point:
        ranges[-1][1] = point
    else:
        ranges.append([point, point])
assert (len(points), len(ranges)) == (4289, 29)
for start, end in ranges:
    print(f"        (0x{start:04X}, 0x{end:04X}),")
PY
```

## General categories `Cc` and `Cf`

`DerivedGeneralCategory-17.0.0-Cc-Cf.txt` is a verbatim excerpt of the Unicode Character Database
file `extracted/DerivedGeneralCategory.txt`, version 17.0.0. It is the independent source the unit
test `the_format_table_holds_every_code_point_unicode_17_assigns_to_cf_and_no_other` in
`crates/oce-cxf/src/format_controls.rs` reads: every Unicode scalar value is checked against it,
so the hand-written `Cf` table (`FORMAT_RANGES`) and `char::is_control` must each agree with it
code point by code point (issue #629; the second review of GitHub #641 found that a range shifted by
one passed the shape-only tests).

Nothing reads it at run time, and no test fetches anything.

## How it was cut

1. Download `https://www.unicode.org/Public/17.0.0/ucd/extracted/DerivedGeneralCategory.txt`
   (277,514 bytes; SHA-256
   `d62e5bab70ca74f099343f71224fa051cb1fdd61a1ab45c0488c44cfc0b6102e`; its first line is
   `# DerivedGeneralCategory-17.0.0.txt`, dated 2025-07-24).
2. Keep its header and its `General_Category=Control` and `General_Category=Format` sections,
   unchanged, with nothing added:

   ```bash
   sed -n '1,8p;3530,3563p' DerivedGeneralCategory.txt > DerivedGeneralCategory-17.0.0-Cc-Cf.txt
   ```

   The excerpt is 42 lines (SHA-256
   `3af2141d00bbef4e312424ac7042b6ed13e51744f050f68472ca81089b977d93`). Line 3530 is
   `# General_Category=Control` and line 3563 the Format section's `# Total code points: 170`.
3. Cross-check: Python 3.15.2's `unicodedata` (`unidata_version` `17.0.0`) assigns exactly the 235
   code points the excerpt lists to `Cc` (65) and `Cf` (170), and no others.

For a later Unicode version, refresh all excerpts, both tables (`FORMAT_RANGES` and
`RANGES`), counts, digests and line numbers together.

## License

The excerpts are Unicode data, not open-control code, and are not under the repository's MIT OR
Apache-2.0. Unicode's terms of use (<https://www.unicode.org/copyright.html>, which the data file's
header reaches through <https://www.unicode.org/terms_of_use.html>) put every data file under
`https://www.unicode.org/Public/` under the **Unicode License v3**. That license grants its
permissions provided its copyright and permission notice appears with every copy, so the notice
travels with the excerpts. [`LICENSE`](LICENSE) beside them is the license's full text, copied byte
for byte from <https://www.unicode.org/license.txt> on 2026-11-12 (1,995 bytes; SHA-256
`e7a93b009565cfce55919a381437ac4db883e9da2126fa28b91d12732bc53d96`; it reads "Copyright © 1991-2026
Unicode, Inc."). Each excerpt keeps its source's copyright line. All four files sit inside
`oce-cxf`'s package root, so a `cargo package` of the crate ships them together.
