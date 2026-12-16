"""Compare every observation, including refusals; never intersect path sets."""

import json
import sys
from copy import deepcopy
from pathlib import Path

ROOT = Path(sys.argv[1])
PRESSURE = "http://qudt.org/vocab/quantitykind/Pressure"
DIFFERENCE = "PressureDifference"
CUSTOM = "CustomQuantity"
CONFLICT = "UnitQuantityMismatch"
BAD = "MalformedDocument"
UNSUPPORTED = "NonSubsetConstruct"


def check(reference, candidate):
    assert reference.keys() == candidate.keys(), reference.keys() ^ candidate.keys()
    for name, before in reference.items():
        after = candidate[name]
        assert before == after, (
            name,
            [k for k in before.keys() | after.keys() if before.get(k) != after.get(k)],
        )


def verify_controls(rows, mode):
    marker = mode in ("marker", "combined")
    fallback = mode in ("fallback", "combined")
    delta = DIFFERENCE if marker else PRESSURE
    expected = {
        "plain": PRESSURE,
        "hash": PRESSURE.replace("/Pressure", "#Pressure"),
        "delta": delta,
        "typed_delta": delta,
        "different_end": CONFLICT if marker else PRESSURE,
        "explicit_conflict": DIFFERENCE if marker else CONFLICT,
        "missing": None,
        "unmapped": CUSTOM if fallback else None,
        "authored": CUSTOM,
        "native": DIFFERENCE,
        "joint": CONFLICT if marker and fallback else delta,
        "false": UNSUPPORTED if marker else PRESSURE,
        "bad": BAD if fallback else None,
        "orphan": BAD if marker else None,
    }
    assert rows.keys() == expected.keys()
    ids = {
        rows[n]["ends"][0]: rows[n]["id"]
        for n in ("plain", "hash", "missing", "native", "authored")
    }
    assert len(set(ids.values())) == 5
    for name, label in expected.items():
        row = rows[name]
        print(
            mode,
            name,
            row.get("id"),
            row.get("ends"),
            row.get("warnings"),
            row.get("codes"),
        )
        if label in (CONFLICT, BAD, UNSUPPORTED):
            assert row["codes"] == [label]
        else:
            assert row["warnings"] == "[]" and row["ends"] == [label, label]
            assert row["id"] == ids[label]
            assert row["frame"] == rows["missing"]["frame"]
            assert "outputs" in row["frame"]


def main():
    if not __debug__:
        raise RuntimeError(
            "Run without Python optimization; comparisons use assertions"
        )
    manifest = dict(
        line.split("\t") for line in (ROOT / "manifest.tsv").read_text().splitlines()
    )
    baseline = {}
    for mode in ("base", "marker", "fallback", "combined"):
        lines = (ROOT / f"{mode}.jsonl").read_text().splitlines()
        rows = dict(json.loads(line) for line in lines)
        assert len(lines) == len(rows)
        assert {k: v["sha256"] for k, v in rows.items()} == manifest
        tracked = {k: v for k, v in rows.items() if not k.startswith("control/")}
        assert len(tracked) == 940
        verify_controls(
            {k[8:]: v for k, v in rows.items() if k.startswith("control/")}, mode
        )
        if mode == "base":
            baseline = tracked
        check(baseline, tracked)
        for repo in ("engine", "library"):
            corpus = [v for k, v in tracked.items() if k.startswith(repo + "/")]
            print(
                mode,
                repo,
                len(corpus),
                "loaded",
                sum("id" in v for v in corpus),
                "executed",
                sum("outputs" in v.get("frame", {}) for v in corpus),
            )
    path = next(
        k
        for k, v in baseline.items()
        if v.get("labels")
        and any(
            len(bits) == 16 and set(bits) <= set("0123456789abcdef")
            for _, bits in v.get("frame", {}).get("outputs", [])
        )
    )
    for field in ("drop", "labels", "frame"):
        changed = baseline.copy()
        row = deepcopy(changed.pop(path))
        if field == "labels":
            row["labels"][0][1] = "ChangedQuantity"
            changed[path] = row
        elif field == "frame":
            output = next(
                out
                for out in row["frame"]["outputs"]
                if len(out[1]) == 16 and set(out[1]) <= set("0123456789abcdef")
            )
            output[1] = f"{int(output[1], 16) ^ 1:016x}"
            changed[path] = row
        try:
            check(baseline, changed)
        except AssertionError:
            print("detected", field, path)
        else:
            raise AssertionError(field)


if __name__ == "__main__":
    main()
