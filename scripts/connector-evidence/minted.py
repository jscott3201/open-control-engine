import json
from pathlib import Path

base = Path("_proof/829")
out = base / "minted"
out.mkdir(exist_ok=True)
fixture = Path(
    "crates/oce-cxf/tests/fixtures/composite_contract/accepted/minimal_nested.jsonld"
)
for name, fields in {
    "joint_conflict": {
        "u": {"qudt:hasQuantityKind": {"@id": "q:Pressure"}},
        "sub.gain.u": {"S231:quantity": "PressureDifference"},
    },
    "nested": {
        "sub.u": {"S231:unit": "K"},
        "sub.y": {"qudt:hasQuantityKind": {"@id": "q:TemperatureDifference"}},
    },
    "nested_conflict": {
        "sub.u": {"S231:unit": "K"},
        "sub.gain.u": {"S231:unit": "degC"},
    },
    "nested_root": {"sub.u": {"S231:unit": "K"}, "u": {"S231:unit": "degC"}},
    "joint_kind": {
        "sub.u": {"qudt:hasQuantityKind": {"@id": "q:Pressure"}},
        "u": {"S231:quantity": "PressureDifference"},
    },
}.items():
    d = json.loads(fixture.read_text())
    d["@context"].update(
        qudt="http://qudt.org/schema/qudt#", q="http://qudt.org/vocab/quantitykind/"
    )
    for k, v in fields.items():
        next(n for n in d["@graph"] if n["@id"].endswith("minimal_nested." + k)).update(
            v
        )
    (out / (name + ".json")).write_text(json.dumps(d))
paths = base / "paths"
paths.write_text(
    "".join(p + "\n" for p in paths.read_text().splitlines() if "/minted/" not in p)
    + "".join(str(p) + "\n" for p in sorted(out.glob("*.json")))
)
