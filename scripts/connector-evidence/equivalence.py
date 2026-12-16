"""Fail closed on missing, excess, or divergent paths or artifacts on either side."""

import json
import sys
from hashlib import sha256
from pathlib import Path

base = Path("_proof/829")
left, right = sys.argv[1:]


def index(name):
    root = base / name
    result = {}
    files = set()
    for row in root.glob("*.json"):
        rec = json.loads(row.read_text())
        p = rec["path"]
        assert p not in result, p
        artifacts = {
            ext: row.with_suffix("." + ext)
            for ext in ("json", "blob", "state", "export")
            if row.with_suffix("." + ext).is_file()
        }
        result[p] = artifacts
        files.update(artifacts.values())
    assert files and files == set(root.iterdir()), (root, set(root.iterdir()) - files)
    return result


L, R = index(left), index(right)


def synthetic(p):
    return p.startswith("_proof/829/minted/")


common = set(L) & set(R)
extra = set(L) ^ set(R)
assert all(synthetic(p) and left == "release" and p in R for p in extra), extra
assert len([p for p in common if not synthetic(p)]) == 940
controls = {str(p) for p in (base / "minted").glob("*.json")}
assert len(controls) == 16
assert {p for p in R if synthetic(p)} == controls
assert extra == controls if left == "release" else not extra
ledger = []
errors = []
for p in sorted(common):
    row = {"path": p, "synthetic": synthetic(p)}
    for ext in sorted(set(L[p]) | set(R[p])):
        a, b = [
            side[p][ext].read_bytes() if ext in side[p] else None for side in (L, R)
        ]
        if a != b:
            errors.append((p, ext))
        row[ext] = [sha256(v).hexdigest() if v is not None else None for v in (a, b)]
    ledger.append(row)
(base / f"{left}-{right}.json").write_text(
    json.dumps(
        {"paths": ledger, "single_side": sorted(extra), "differences": errors}, indent=1
    )
)
print(
    left,
    right,
    "common",
    len(common),
    "separate synthetic",
    len(extra),
    "artifacts",
    sum(len(r) - 2 for r in ledger),
    "differences",
    len(errors),
)
if errors:
    raise SystemExit(str(errors[:10]))
