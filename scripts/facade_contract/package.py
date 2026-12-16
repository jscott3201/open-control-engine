"""Verify the actual facade package without requiring published engine dependencies."""

import json
import os
import shutil
import subprocess
import tarfile
import tempfile
from pathlib import Path


def verify_package(root: Path, target: Path) -> None:
    metadata = json.loads(
        subprocess.check_output(
            ["cargo", "metadata", "--locked", "--no-deps", "--format-version", "1"],
            cwd=root,
        )
    )
    packages = {p["name"]: p for p in metadata["packages"]}
    facade = packages["oce-api"]
    if facade["features"]:
        raise ValueError("oce-api must have no Cargo features")
    command = [
        "cargo",
        "package",
        "-p",
        "oce-api",
        "--locked",
        "--offline",
        "--no-verify",
        "--exclude-lockfile",
        "--allow-dirty",
        "--target-dir",
        str(target),
    ]
    names = subprocess.check_output(
        [*command, "--list"], text=True, cwd=root
    ).splitlines()
    if "src/lib.rs" not in names or any("state_verification" in name for name in names):
        raise ValueError("unexpected facade package file list")
    subprocess.run(command, cwd=root, check=True)
    name = "oce-api-" + facade["version"]
    with tempfile.TemporaryDirectory(dir=target) as temporary:
        directory = Path(temporary)
        with tarfile.open(target / "package" / f"{name}.crate") as archive:
            if sorted(archive.getnames()) != sorted(f"{name}/{path}" for path in names):
                raise ValueError("package and file list disagree")
            archive.extractall(directory, filter="data")
        # Resolve unpublished engine crates from this checkout. Neither the unpacked
        # manifest nor its sources are rewritten. Keep the repository witness out of
        # reach of the relative #[path] even when the checkout itself has the file.
        patches = [
            f"{dep['name']} = {{ path = {json.dumps(dep['path'])} }}"
            for dep in facade["dependencies"]
            if dep.get("path") and not dep["kind"]
        ]
        (directory / "Cargo.toml").write_text(
            f'[workspace]\nresolver = "3"\nmembers = ["{name}"]\n[patch.crates-io]\n'
            + "\n".join(patches)
            + "\n",
            encoding="utf-8",
        )
        shutil.copyfile(root / "Cargo.lock", directory / "Cargo.lock")
        build = [
            "cargo",
            "check",
            "--lib",
            "--offline",
            "--target-dir",
            str(target / "unpacked"),
        ]
        subprocess.run(build, cwd=directory / name, check=True)
        env = os.environ.copy()
        env["RUSTFLAGS"] = env.get("RUSTFLAGS", "") + " --cfg oce_state_verification"
        refusal = subprocess.run(
            build,
            cwd=directory / name,
            env=env,
            text=True,
            capture_output=True,
            check=False,
        )
        if not refusal.returncode or "state_verification.rs" not in refusal.stderr:
            raise ValueError(f"expected absent witness source: {refusal.stderr}")
    print("facade package: normal build passed; verification source absent")
