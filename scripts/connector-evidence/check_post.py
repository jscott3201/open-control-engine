"""Compare the exact same inputs on both sides of the engine fence."""

import sys
from collections import Counter
from pathlib import Path

before, after = map(Path, sys.argv[1:])
assert {p.name for p in before.iterdir()} == {p.name for p in after.iterdir()}
counts = Counter()
for p in sorted(before.iterdir()):
    a, b = p.read_bytes(), (after / p.name).read_bytes()
    counts[p.suffix] += 1
    if p.suffix == ".json":
        assert a == b, p
    elif p.suffix == ".export":
        key = b'"S231:translationSoftwareVersion":"'
        assert a.count(key + b"0.11.0") == 1, p
        assert a.replace(key + b"0.11.0", key + b"0.12.0") == b, p
    else:
        assert p.suffix in (".blob", ".state")
        blob = p.suffix == ".blob"
        offset = 8 if blob else 16
        trailer = 4 if blob else 16
        assert a[offset : offset + 6] == bytes([0, 0, 11, 0, 0, 0]), p
        assert b[offset : offset + 6] == bytes([0, 0, 12, 0, 0, 0]), p
        assert a[:offset] == b[:offset] and a[-trailer:] != b[-trailer:], p
        if blob:
            assert a[14:-4] == b[14:-4], p
        else:
            assert a[22:30] == b[22:30] and a[30:46] != b[30:46], p
            assert a[46:-16] == b[46:-16], p
print(counts)
