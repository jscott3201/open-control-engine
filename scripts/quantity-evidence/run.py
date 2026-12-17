"""Run in a fresh proof directory; all four builds share one disposable archive."""

import hashlib
import json
import shutil
import subprocess
import sys
import tarfile
from io import BytesIO
from pathlib import Path

BASE = "68bd425a7005e1e71d1821b4db8730830b1644f7"
ENGINE = "0462b0c5aef9fb006d9a84e55ffc19e9b2033040"
LIBRARY = "5ce3e70ef562035edfbd274a1d06609708a92802"
OUT = Path(sys.argv[1]).resolve()
TREE = OUT / "workspace"
INPUTS = OUT / "inputs"
HERE = Path(__file__).parent
READER = Path("crates/oce-cxf/src/quantity_kind.rs")


def git(repo, *args):
    return subprocess.check_output(["git", "-C", repo, *args])


def collect(repo, name, revision):
    paths = git(repo, "ls-tree", "-r", revision).decode().splitlines()
    rows = []
    for line in paths:
        entry, path = line.split("\t", 1)
        if not path.endswith((".jsonld", ".cxf.json")):
            continue
        blob = entry.split()[2]
        data = git(repo, "cat-file", "blob", blob)
        obj = json.loads(data)
        if not isinstance(obj, dict) or not isinstance(obj.get("@graph"), list):
            print("excluded: no graph array", name, path)
            continue
        dest = INPUTS / name / path
        dest.parent.mkdir(parents=True, exist_ok=True)
        dest.write_bytes(data)
        rows.append(f"{name}\t{path}\t{blob}\n")
    (OUT / f"{name}-graph-blobs.tsv").write_text("".join(rows))
    return len(rows)


def controls():
    base = json.loads(
        (
            INPUTS
            / "engine/crates/oce-api/tests/fixtures/content_id/pass_through.jsonld"
        ).read_bytes()
    )
    base["@context"].update(
        qudt="http://qudt.org/schema/qudt/", q="http://qudt.org/vocab/quantitykind/"
    )
    kind = {"qudt:hasQuantityKind": {"@id": "q:Pressure"}}
    marker = "qudt:isDeltaQuantity"
    marked = {**kind, marker: True}
    custom = {"S231:hasQuantityKind": "CustomQuantity"}
    native = {"S231:quantity": "PressureDifference"}
    typed = {"@type": "http://www.w3.org/2001/XMLSchema#boolean", "@value": "true"}
    cases = {
        "plain": (kind, {}),
        "delta": (marked, {}),
        "typed_delta": ({**kind, marker: typed}, {}),
        "different_end": (marked, kind),
        "explicit_conflict": (marked, native),
        "unmapped": (custom, {}),
        "missing": ({}, {}),
        "authored": ({"S231:quantity": "CustomQuantity"}, {}),
        "hash": (kind, {}),
        "native": (native, {}),
        "false": ({**kind, marker: False}, {}),
        "bad": ({"S231:hasQuantityKind": 5}, {}),
        "joint": (
            marked,
            {"S231:hasQuantityKind": "http://qudt.org/vocab/quantitykind/Pressure"},
        ),
        "orphan": ({marker: True}, {}),
    }
    (INPUTS / "control").mkdir()
    for name, (a, b) in cases.items():
        doc = json.loads(json.dumps(base))
        if name == "hash":
            doc["@context"]["q"] = "http://qudt.org/vocab/quantitykind#"
        doc["@graph"][6].update(a)
        doc["@graph"][8].update({"S231:unit": "Pa", **b})
        (INPUTS / "control" / name).write_text(json.dumps(doc, indent=2) + "\n")


def run():
    if not __debug__:
        raise RuntimeError(
            "Run without Python optimization; comparisons use assertions"
        )
    TREE.mkdir(parents=True)
    with tarfile.open(fileobj=BytesIO(git(".", "archive", BASE))) as archive:
        archive.extractall(TREE, filter="data")
    assert collect(".", "engine", ENGINE) == 300
    assert collect(sys.argv[2], "library", LIBRARY) == 640
    assert len(list((INPUTS / "library").rglob("graph.cxf.jsonld"))) == 139
    assert len(list((INPUTS / "library").rglob("mutants/*.jsonld"))) == 501
    controls()
    paths = sorted(p for p in INPUTS.rglob("*") if p.is_file())
    (OUT / "manifest.tsv").write_text(
        "".join(
            f"{p.relative_to(INPUTS)}\t{hashlib.sha256(p.read_bytes()).hexdigest()}\n"
            for p in paths
        )
    )
    example = TREE / "crates/oce-api/examples/quantity_capture.rs"
    example.parent.mkdir(exist_ok=True)
    shutil.copyfile(HERE / "capture.rs", example)
    source = READER.read_text()
    changed = (
        git(".", "diff", "--name-only", BASE, "--", ":(glob)crates/**/src/**")
        .decode()
        .splitlines()
    )
    assert str(READER) in changed
    (OUT / "overlay.txt").write_text("".join(f"{name}\n" for name in changed))
    anchor = "Ok(Some(claim)) => claim,"
    assert source.count(anchor) == 1
    for mode, skip in [
        ("base", ""),
        ("marker", "Literal"),
        ("fallback", "Marker"),
        ("combined", ""),
    ]:
        if mode != "base":
            for name in changed:
                dest = TREE / name
                dest.parent.mkdir(parents=True, exist_ok=True)
                shutil.copyfile(name, dest)
            isolated = (
                source.replace(
                    anchor,
                    f"Ok(Some(Claim::{skip})) => continue,\n                {anchor}",
                )
                if skip
                else source
            )
            (TREE / READER).write_text(isolated)
        shutil.copyfile(TREE / READER, OUT / f"{mode}.rs")
        command = [
            *sys.argv[3:],
            "cargo",
            "run",
            "--locked",
            "--manifest-path",
            TREE / "Cargo.toml",
            "-p",
            "oce-api",
            "--example",
            "quantity_capture",
            "--",
            OUT,
        ]
        # Separate processes exercise new hash seeds even for refused inputs.
        for suffix in ("", "-repeat"):
            with (OUT / f"{mode}{suffix}.jsonl").open("w") as log:
                subprocess.run(command, stdout=log, check=True)
    subprocess.run([sys.executable, HERE / "compare.py", OUT], check=True)


if __name__ == "__main__":
    run()
