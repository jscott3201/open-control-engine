"""Summarize the per-path ledgers. Exclude synthetic controls from corpus totals."""

import json
import re
import sys
from pathlib import Path

base = Path(sys.argv[1])
modes = ["R", "N", "RN", "Q", "RQ", "NQ", "RNQ"]

# Independent load (+) / refusal (-) and ordered severity, code and subject.
unused = "Warning:UnusedBoundaryInput@z"
undriven = "Warning:UndrivenBoundaryOutput@z"
malformed = "Error:MalformedDocument@z"
conflict = "Error:UnitQuantityMismatch@"
outcomes = {
    "A": ("+",),
    "B": ("-", conflict + "u"),
    "C": ("-", conflict + "sub.u"),
    "D": ("+", unused),
    "E": ("-", malformed, unused),
    "F": ("-", malformed),
    "G": ("+", undriven),
    "H": ("-", malformed, undriven),
    "I": ("+", unused, "Warning:DisplayUnitDivergence@z"),
    "J": ("-", conflict + "sub.a", unused),
    "K": ("-", conflict + "z", unused),
}
# Columns: B R N RN Q RQ NQ RNQ
controls = {
    "joint_conflict": "AAAAABAB",
    "joint_kind": "AAAACCCB",
    "nested": "AAAAAAAA",
    "nested_conflict": "CCCBCCCB",
    "nested_root": "CCCBCCCB",
    "review_InputInteger": "DDDDEEEE",
    "review_InputBoolean": "DDDDEEEE",
    "review_InputReal": "DDDDDDDD",
    "review_InputBlank": "DDDDFFFF",
    "review_OutputInteger": "GGGGHHHH",
    "review_OutputBoolean": "GGGGHHHH",
    "review_OutputReal": "GGGGGGGG",
    "review_OutputBlank": "GGGGFFFF",
    "review_display": "DDIIDDII",
    "review_display_peer": "DDIIDDII",
    "review_root_priority": "JJJKJJJK",
}
diagnostic = re.compile(
    r'Diagnostic \{ severity: (\w+), code: (\w+), message: "(?:[^"\\]|\\.)*", '
    r'subject: Some\("http://example\.org#cc\.minimal_nested\.([^"]+)"\) \}'
)
seen = set()
for index, path in enumerate((base / "paths").read_text().splitlines()):
    if not path.startswith("_proof/829/minted/"):
        continue
    name = Path(path).stem
    assert name not in seen, name
    seen.add(name)
    for mode, key in zip(["B", *modes], controls[name], strict=True):
        capture = json.loads((base / mode / f"{index}.json").read_text())
        assert capture["path"] == path, (name, mode)
        loaded = "id" in capture
        assert loaded != ("error" in capture), (name, mode)
        text = capture["diagnostics" if loaded else "error"]
        findings = diagnostic.findall(text)
        assert len(findings) == text.count("Diagnostic {"), (name, mode, text)
        actual = ("+" if loaded else "-", *(f"{s}:{c}@{p}" for s, c, p in findings))
        assert actual == outcomes[key], (name, mode, actual, outcomes[key])
assert seen == controls.keys(), seen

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
