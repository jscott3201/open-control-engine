"""Prove a false RQ load fails the control oracle without writing to a capture."""

import subprocess
import sys
from pathlib import Path
from tempfile import TemporaryDirectory

base = Path(sys.argv[1])
paths = (base / "paths").read_text().splitlines()
index = paths.index("_proof/829/minted/joint_conflict.json")
with TemporaryDirectory() as directory:
    copy = Path(directory)
    (copy / "RQ").mkdir()
    for item in base.iterdir():
        if item.name != "RQ":
            (copy / item.name).symlink_to(item.resolve())
    for row in (base / "RQ").glob("*.json"):
        source = base / "B" / row.name if row.stem == str(index) else row
        (copy / "RQ" / row.name).symlink_to(source.resolve())
    result = subprocess.run(
        [sys.executable, Path(__file__).with_name("index.py"), copy],
        check=False,
        capture_output=True,
        text=True,
    )
    assert result.returncode and "AssertionError: ('joint_conflict', 'RQ', ('+',)" in (
        result.stderr
    ), result.stderr
    print("Rejected mutation:", result.stderr.splitlines()[-1])
