"""Summarize the per-path ledgers. Exclude synthetic controls from corpus totals."""

import json
import sys
from pathlib import Path

base = Path(sys.argv[1])
modes = ["R", "N", "RN", "Q", "RQ", "NQ", "RNQ"]
fields = {
    "diagnostics": "W",
    "error": "E",
    "raw": "R",
    "effective": "A",
    "points": "P",
    "topology": "T",
    "domains": "D",
    "state": "S",
    "export": "X",
    "id": "I",
    "blob": "B",
}
rows = {}
for mode in modes:
    changes = json.loads((base / f"{mode}.changes.json").read_text())
    sources = json.loads((base / f"{mode}.sources.json").read_text())
    assert len(sources) == sum(len(row["fields"]) for row in changes)
    for gain in sources:
        assert gain["active_sources"] and all(
            src["exact"] == gain["exact"] for src in gain["active_sources"]
        ), gain
    for row in changes:
        path = row["path"]
        if path.startswith("_proof/829/minted/"):
            continue
        delta = row["delta"]
        assert not delta.keys() - fields.keys(), path
        if "id" in delta:
            assert all(delta["id"]), path
        if "domains" in delta:
            assert "R" in mode and Path(path).name in {
                "declared_output_attrs.jsonld",
                "declared_output_attrs.export.cxf.json",
            }, path
        flags = "".join(letter for key, letter in fields.items() if key in delta)
        rows.setdefault(path, {})[mode] = f"{flags}:{len(row['fields'])}"

print("path", *modes, sep="\t")
for path, results in sorted(rows.items()):
    name = path.replace("_proof/829/library/", "library/")
    print(name, *(results.get(mode, "-") for mode in modes), sep="\t")
