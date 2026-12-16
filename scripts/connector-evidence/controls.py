import json
from copy import deepcopy
from pathlib import Path

base = Path("_proof/829")
fixture = json.loads(
    Path(
        "crates/oce-cxf/tests/fixtures/composite_contract/accepted/minimal_nested.jsonld"
    ).read_text()
)
fixture["@context"].update(
    qudt="http://qudt.org/schema/qudt#", q="http://qudt.org/vocab/quantitykind/"
)
root = fixture["@graph"][0]["@id"]


def spare(direction, ty):
    d = deepcopy(fixture)
    key = "S231:has" + direction
    top = d["@graph"][0]
    top[key] = [top[key], {"@id": root + ".z"}]
    d["@graph"].append(
        {
            "@id": root + ".z",
            "@type": "S231:Real" + direction,
            "S231:isOfDataType": {"@id": "S231:" + ty},
        }
    )
    return d


controls = []


def emit(name, d):
    path = base / "minted" / ("review_" + name + ".json")
    path.write_text(json.dumps(d))
    controls.append(str(path))


for direction in ["Input", "Output"]:
    for ty in ["Integer", "Boolean", "Real"]:
        d = spare(direction, ty)
        d["@graph"][-1]["qudt:hasQuantityKind"] = {"@id": "q:Pressure"}
        emit(direction + ty, d)
    d = spare(direction, "Real")
    d["@graph"][-1]["qudt:hasQuantityKind"] = {"@id": " "}
    emit(direction + "Blank", d)
d = spare("Input", "Real")
d["@graph"][-1].update(
    {"S231:displayUnit": "degC", "S231:isConnectedTo": {"@id": root + ".sub.a"}}
)
sub = next(n for n in d["@graph"] if n["@id"] == root + ".sub")
sub["S231:hasInput"] = [sub["S231:hasInput"], {"@id": root + ".sub.a"}]
d["@graph"].append(
    {"@id": root + ".sub.a", "@type": "S231:RealInput", "S231:displayUnit": "degF"}
)
emit("display", d)
next(n for n in d["@graph"] if n["@id"] == root + ".sub.u")["S231:unit"] = "K"
emit("display_peer", d)
d["@graph"][-1]["S231:unit"] = "Pa"
d["@graph"][-2]["S231:unit"] = "K"
emit("root_priority", d)
with (base / "paths").open("a") as f:
    for p in controls:
        print(p, file=f)
(base / "review-controls.json").write_text(json.dumps(controls, indent=2))
