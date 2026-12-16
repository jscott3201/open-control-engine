import collections
import hashlib
import json
import re
from pathlib import Path

base = Path("_proof/829")


def digest(p):
    return hashlib.sha256(p.read_bytes()).hexdigest() if p.exists() else None


def read(p):
    d = json.loads(p.read_text())
    for name in ["state", "blob", "export"]:
        f = p.with_suffix("." + name)
        if f.exists():
            d[name] = digest(f)
    return d


for f in (base / "release").iterdir():
    assert f.read_bytes() == (base / "B" / f.name).read_bytes(), f
fields = re.compile(
    r"\b(unit|quantity|min|max|display_unit|nominal|unbounded): (None|Some\(.*?\))(?=,| })"
)
for mode in ["B", "R", "N", "RN", "Q", "RQ", "NQ", "RNQ"]:
    stats = collections.defaultdict(collections.Counter)
    out = []
    for f in sorted((base / "B").glob("*.json")):
        a = read(f)
        b = read(base / mode / f.name)
        p = a["path"]
        assert b["path"] == p
        group = (
            "vendor"
            if p.startswith("third_party")
            else "library"
            if "/library/" in p
            else "minted"
            if "/minted/" in p
            else "repo"
        )
        s = stats[group]
        s["total"] += 1
        s["load"] += "id" in b
        delta = {
            k: [a.get(k), b.get(k)]
            for k in sorted(set(a) | set(b))
            if a.get(k) != b.get(k)
        }
        if ("id" in a) != ("id" in b):
            s["load_change"] += 1
            print(mode, "LOAD", p, str(b.get("error"))[:220])
        if "domains" in delta and "id" in a and "id" in b:
            print(mode, "DOMAIN", p, delta["domains"])
        if "id" in delta:
            print(mode, "ID", p)
        if "error" in delta and "id" not in a and "id" not in b:
            print(mode, "REFUSAL", p, str(b["error"])[:95])
        s.update(delta.keys())
        changes = []
        if "effective" in delta and "id" in a and "id" in b:
            for i, (x, y) in enumerate(zip(*delta["effective"], strict=True)):
                if x == y:
                    continue
                old = dict(fields.findall(x))
                new = dict(fields.findall(y))
                assert old != new, (x, y)
                for k, previous in old.items():
                    if previous == new[k]:
                        continue
                    assert previous == "None" and k in (
                        "unit",
                        "quantity",
                        "min",
                        "max",
                    ), (p, k, x, y)
                    role = "root" if x.startswith("root") else "port"
                    s[role + "." + k] += 1
                    changes.append([i, k, new[k], x, y])
        if delta or group == "minted":
            out.append(
                {
                    "path": p,
                    "index": f.stem,
                    "delta": delta,
                    "fields": changes,
                    "error": b.get("error"),
                }
            )
    (base / (mode + ".changes.json")).write_text(json.dumps(out, indent=1))
    for group, c in stats.items():
        print(mode, group, dict(c))
