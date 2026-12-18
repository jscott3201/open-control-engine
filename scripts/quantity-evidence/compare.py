"""Compare every observation, including refusals; never intersect path sets."""

import json
import sys
from copy import deepcopy
from pathlib import Path

ROOT = Path(sys.argv[1])
PRESSURE = "http://qudt.org/vocab/quantitykind/Pressure"
HASH = PRESSURE.replace("/Pressure", "#Pressure")
DIFFERENCE = "PressureDifference"
CUSTOM = "CustomQuantity"
CONFLICT = "UnitQuantityMismatch"
BAD = "MalformedDocument"
UNSUPPORTED = "NonSubsetConstruct"
ROOT_ID = "http://example.org#ex.pass"
A, B = ROOT_ID + ".a", ROOT_ID + ".b"
IDS = {
    PRESSURE: "4cac298dd89aeaca197d66c61bb049d100aa9b560fc82640a51f7d9cc8b2b19e",
    HASH: "3cb8cd7f769131b7e32710bdb007e4c6309aff74cd012f388cce6816db841507",
    DIFFERENCE: "6117e0c84f75cfe0415d8e99ebbca7515e990542eb5760bc31d7749c4edb05df",
    CUSTOM: "09d7a8ab0dfea7e29400c83f8df2886eaa2f46e5cbb55714654b37cf1f309b4b",
    None: "3fa9665e8a24471bcb4b0b70761020fe098f3b3e115bfb4d56c3382109d3fa97",
}
REFERENCES = {
    PRESSURE: "plain",
    HASH: "hash",
    DIFFERENCE: "native",
    CUSTOM: "authored",
    None: "missing",
}
KIND = '{\n        "@id": "q:Pressure"\n      }'
TYPED = '{\n        "@type": "http://www.w3.org/2001/XMLSchema#boolean",\n        "@value": "true"\n      }'


def check(reference, candidate):
    assert reference.keys() == candidate.keys(), reference.keys() ^ candidate.keys()
    for name, before in reference.items():
        after = candidate[name]
        assert before == after, (
            name,
            [k for k in before.keys() | after.keys() if before.get(k) != after.get(k)],
        )


def evidence(name, marker, fallback):
    """Hand-written source tokens, including spaces inside the JSON values."""
    sources = [[B, "unit", "S231:unit", '"Pa"']]
    left = right = None
    if name in (
        "plain",
        "hash",
        "delta",
        "typed_delta",
        "different_end",
        "explicit_conflict",
        "joint",
        "false",
    ):
        sources.append([A, "quantity", "qudt:hasQuantityKind", KIND])
        left = HASH if name == "hash" else PRESSURE
        if marker and name not in ("plain", "hash"):
            sources.append(
                [
                    A,
                    "isDeltaQuantity",
                    "qudt:isDeltaQuantity",
                    TYPED if name == "typed_delta" else "true",
                ]
            )
            left = DIFFERENCE
    if name == "different_end":
        sources.append([B, "quantity", "qudt:hasQuantityKind", KIND])
        right = PRESSURE
    if name == "explicit_conflict":
        sources.append([B, "quantity", "S231:quantity", '"PressureDifference"'])
        right = DIFFERENCE
    if name == "joint" and fallback:
        sources.append([B, "quantity", "S231:hasQuantityKind", json.dumps(PRESSURE)])
        right = PRESSURE
    if name in ("native", "authored"):
        left = DIFFERENCE if name == "native" else CUSTOM
        sources.append([A, "quantity", "S231:quantity", json.dumps(left)])
    if name == "unmapped" and fallback:
        sources.append([A, "quantity", "S231:hasQuantityKind", '"CustomQuantity"'])
        left = CUSTOM
    return sorted(sources), [[left, None], [right, "Pa"]]


def diagnostic(code, message):
    return f'Diagnostic {{ severity: Error, code: {code}, message: {json.dumps(message, ensure_ascii=False)}, subject: Some("{A}") }}'


def verify_controls(rows, mode, base):
    marker = mode in ("marker", "combined")
    fallback = mode in ("fallback", "combined")
    delta = DIFFERENCE if marker else PRESSURE
    expected = {
        "plain": PRESSURE,
        "hash": HASH,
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
    # Only the unchanged base supplies byte/digest references. Agreement
    # classes are fixed by the hand-derived direct-wire labels, not the loader.
    varying = ("blob", "export", "manifest", "points", "topology")
    for field in varying:
        assert len({base[n][field] for n in REFERENCES.values()}) == 5, field
    for name, label in expected.items():
        row = rows[name]
        want = {"sha256": row["sha256"]}
        if label in (BAD, UNSUPPORTED):
            message = {
                "bad": "S231:hasQuantityKind requires a string literal",
                "orphan": "isDeltaQuantity requires a QUDT kind on the same connector",
                "false": "only true isDeltaQuantity with QUDT slash Pressure is supported",
            }[name]
            refusal = f"Validation([{diagnostic(label, message)}])"
            want.update(
                {"codes": [label], "import": refusal, "error": f"Cxf({refusal})"}
            )
        else:
            sources, declared = evidence(name, marker, fallback)
            want.update(
                {
                    "sources": sources,
                    "declared": declared,
                    "import": f'ValidationReport {{ model_iri: Some("{ROOT_ID}"), diagnostics: [] }}',
                }
            )
            if label == CONFLICT:
                message = f'connected cluster members declare conflicting quantity values ["{DIFFERENCE}", "{PRESSURE}"]; §7.10 (R13.1) requires agreement ({A} and {B})'
                err = (
                    f"ValidationError {{ diagnostics: [{diagnostic(label, message)}] }}"
                )
                want.update(
                    {
                        "codes": [label],
                        "validation": f"Err({err})",
                        "error": f"Validate({err})",
                        "effective": [[None, None], declared[1]],
                    }
                )
            else:
                want.update(
                    {
                        "id": "oce:canon1:" + IDS[label],
                        "warnings": "[]",
                        "export_warnings": "[]",
                        "validation": "Ok([])",
                        "ends": [label, label],
                        "effective": [[label, "Pa"], [label, "Pa"]],
                        "labels": [
                            [A, label, "Pa", None],
                            [B, label, "Pa", None],
                            [ROOT_ID + ".gai.y", None, None, None],
                            [ROOT_ID + ".u", None, None, None],
                        ],
                        "frame": {
                            "diagnostics": "[]",
                            "outputs": [
                                [B, "3ff4000000000000"],
                                [ROOT_ID + ".y", "4004000000000000"],
                            ],
                        },
                    }
                )
                for field in (*varying, "inputs", "domains", "interface"):
                    ref = REFERENCES[label] if field in varying else "missing"
                    value = base[ref][field]
                    assert (
                        isinstance(value, str)
                        and len(value) == 64
                        and len(bytes.fromhex(value)) == 32
                    )
                    want[field] = value
        check({name: want}, {name: row})


def main():
    if not __debug__:
        raise RuntimeError(
            "Run without Python optimization; comparisons use assertions"
        )
    records = (ROOT / "manifest.tsv").read_text().splitlines()
    manifest = dict(line.split("\t") for line in records)
    assert len(records) == len(manifest), "duplicate manifest path"
    baseline = {}
    base_controls = {}
    for mode in ("base", "marker", "fallback", "combined"):
        lines = (ROOT / f"{mode}.jsonl").read_text().splitlines()
        rows = dict(json.loads(line) for line in lines)
        assert len(lines) == len(rows)
        assert (ROOT / f"{mode}-repeat.jsonl").read_bytes() == (
            ROOT / f"{mode}.jsonl"
        ).read_bytes(), (mode, "fresh-process drift")
        assert {k: v["sha256"] for k, v in rows.items()} == manifest
        tracked = {k: v for k, v in rows.items() if not k.startswith("control/")}
        assert len(tracked) == 940
        controls = {k[8:]: v for k, v in rows.items() if k.startswith("control/")}
        if mode == "base":
            base_controls = controls
        verify_controls(controls, mode, base_controls)
        print(mode, len(controls), "controls matched")
        if mode == "combined":
            for field in ("sources", "export"):
                corrupted = deepcopy(controls)
                if field == "sources":
                    corrupted["typed_delta"][field] = controls["delta"][field]
                else:
                    corrupted["unmapped"][field] = controls["missing"][field]
                try:
                    verify_controls(corrupted, mode, base_controls)
                except AssertionError:
                    print("detected", field, "control drift")
                else:
                    raise AssertionError(field)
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
