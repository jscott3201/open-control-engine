"""Check regenerated artifacts against the release and the same-input loader replay."""

import json
import subprocess
import sys
from pathlib import Path

base = Path(sys.argv[1])


def release(path):
    return subprocess.check_output(
        ["git", "show", f"ae0c91e42f491fc08f2c685111229ed7243a09a3:{path}"]
    )


def digest(data):
    value = 0x6C62272E07BB014262B821756295C58D
    for byte in data:
        value = ((value ^ byte) * 0x1000000000000000000013B) % (1 << 128)
    return f"{value:032x}"


api = Path("crates/oce-api/tests/fixtures")
cxf = Path("crates/oce-cxf/tests/fixtures")
stage = Path("tests/fixtures/determinism/stage_holds.oceb")
blobs = [*sorted((api / "blob").glob("*.oceb")), stage]
assert len(blobs) == 47
for blob in blobs:
    old, new = release(blob), blob.read_bytes()
    assert old[:8] == new[:8] and old[14:-4] == new[14:-4], blob
    assert old[8:14] == bytes([0, 0, 11, 0, 0, 0])
    assert new[8:14] == bytes([0, 0, 12, 0, 0, 0])
    assert old[-4:] != new[-4:]
    print(blob, "version+CRC", old[-4:].hex(), new[-4:].hex())

trace = stage.with_suffix(".trace.tsv")
assert (
    release(trace).replace(b"7b92259aab371db1", b"6e637f6e5242db0d")
    == trace.read_bytes()
)
for path in [
    *(api / "blob_summary").glob("*.json"),
    api / "content_id/pin.tsv",
    *(cxf / "export").glob("*.cxf.json"),
    cxf / "expectations/g36_boundary_input_allowed_delta.golden",
    *Path("crates/leverage/oce-author/tests/fixtures/emit").glob("*.cxf.json"),
]:
    assert release(path).replace(b"0.11.0", b"0.12.0") == path.read_bytes(), path
    print(path, "version only")


def records(data):
    return {
        key: (pin, status)
        for line in data.decode().splitlines()
        if line and not line.startswith("#")
        for key, pin, status in [line.split()]
    }


oracle = cxf / "expectations/g36_export_content.txt"
before, after = records(release(oracle)), records(oracle.read_bytes())
assert len(before) == 47 and before.keys() == after.keys()
checked = set()
for row in (base / "release").glob("*.json"):
    source = Path(json.loads(row.read_text())["path"])
    if source.parent != cxf / "g36":
        continue
    name = source.stem
    old = row.with_suffix(".export").read_bytes()
    semantic = (base / "final" / row.with_suffix(".export").name).read_bytes()
    new = (base / "post" / row.with_suffix(".export").name).read_bytes()
    assert before[name][0] == digest(old) and after[name][0] == digest(new), source
    assert before[name][1] == after[name][1], source
    checked.add(name)
    print(
        source, "effective attributes + version" if semantic != old else "version only"
    )
assert checked == before.keys()
