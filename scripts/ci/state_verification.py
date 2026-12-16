"""Run a complete instrumented binary, then prove its exact witness ran.

Only the exact pass may record. Archive replay uses the supplied binary, never
the local build. Keep reports from both passes outside nextest's scratch path.
"""

import json
import os
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path
from xml.etree import ElementTree

TARGET = Path("target/state-verification")
INVENTORY = json.loads(
    Path(__file__)
    .with_name("state_verification_inventory.json")
    .read_text(encoding="utf-8")
)
ORDINARY = {
    "blob": "every_fixture_round_trips_through_its_blob_bit_for_bit",
    "replay": "stage_clock_refusals_precede_scheduled_capture_and_can_continue",
    "reservation": "reservation_refusals_preserve_the_installed_executable_or_seed",
}
WITNESSES = {
    "blob": ("oce-conformance", "blob_round_trip", "blob_paths_match_live_state"),
    "reservation": (
        "oce-api",
        "checked_load_reservation",
        "reservation_retries_preserve_state",
    ),
    "replay": (
        "oce-replay",
        "missing_policy_outcomes",
        "refused_replay_preserves_stage_state",
    ),
}


def configure() -> None:
    if "CARGO_ENCODED_RUSTFLAGS" in os.environ:
        raise ValueError("encoded flags would override state verification")
    os.environ["RUSTFLAGS"] = (
        os.environ.get("RUSTFLAGS", "") + " --cfg oce_state_verification"
    )
    os.environ["CARGO_TARGET_DIR"] = str(TARGET)
    TARGET.mkdir(parents=True, exist_ok=True)


def expected_names(kind: str, *, instrumented: bool) -> set[str]:
    """Start with the checked-in ordinary suite, never the binary under test."""
    package, binary, witness = WITNESSES[kind]
    pinned = INVENTORY[f"{package}::{binary}"]
    names = set(pinned)
    if len(names) != len(pinned) or ORDINARY[kind] not in names or witness in names:
        raise ValueError(f"{kind}: invalid ordinary inventory")
    if instrumented:
        names.remove(ORDINARY[kind])
        names.add(witness)
    return names


def listed(data: dict, kind: str, *, instrumented: bool) -> set[str]:
    package, binary, _ = WITNESSES[kind]
    suite = f"{package}::{binary}"
    tests = data["rust-suites"][suite]["testcases"]
    if any(
        case["ignored"] or case["filter-match"]["status"] != "matches"
        for case in tests.values()
    ):
        raise ValueError(f"{suite}: ignored or filtered test")
    names = set(tests)
    expected = expected_names(kind, instrumented=instrumented)
    if names != expected:
        raise ValueError(
            f"{suite}: missing {sorted(expected - names)}, unexpected {sorted(names - expected)}"
        )
    return expected


def completed(report: Path, suite: str, expected: set[str]) -> None:
    cases = ElementTree.parse(report).findall("testsuite/testcase")
    passed = [
        case.attrib["name"]
        for case in cases
        if case.attrib["classname"] == suite
        and not any(
            case.find(tag) is not None for tag in ("failure", "error", "skipped")
        )
    ]
    if not expected or sorted(passed) != sorted(expected):
        raise ValueError(
            f"{suite}: incomplete run: expected {sorted(expected)}, passed {passed}"
        )


def ordinary(kind: str, listing: list[str], args: list[str]) -> None:
    """Run the ordinary binary and prove it cannot satisfy the instrumented gate."""
    package, binary, _ = WITNESSES[kind]
    suite = f"{package}::{binary}"
    env = os.environ.copy()
    for key in ("OCE_ROUND_TRIP_OUT", "OCE_ROUND_TRIP_EXPECT"):
        env.pop(key, None)
    data = json.loads(subprocess.check_output(listing, env=env))
    names = listed(data, kind, instrumented=False)
    profile = args[args.index("--profile") + 1]
    report = Path("target/nextest") / profile / "junit.xml"
    report.unlink(missing_ok=True)
    subprocess.run(args, check=True, env=env)
    completed(report, suite, names)
    if kind == "blob" and profile == "ci":
        with tempfile.TemporaryDirectory() as temp:
            output = Path(temp) / "forbidden"
            refusal = subprocess.run(
                [*args, "-E", f"test(={ORDINARY[kind]})"],
                env={**env, "OCE_ROUND_TRIP_OUT": str(output)},
                check=False,
                capture_output=True,
                text=True,
            )
            if (
                not refusal.returncode
                or output.exists()
                or "record and expect require private state verification"
                not in refusal.stdout + refusal.stderr
            ):
                raise ValueError("ordinary recorder did not refuse before writing")
            archive = str(Path(temp) / "ordinary.tar.zst")
            subprocess.run(
                [
                    "cargo",
                    "nextest",
                    "archive",
                    "-p",
                    package,
                    "--test",
                    binary,
                    "--locked",
                    "--archive-file",
                    archive,
                ],
                check=True,
                env=env,
            )
            archived = json.loads(
                subprocess.check_output(
                    [
                        "cargo",
                        "nextest",
                        "list",
                        "--archive-file",
                        archive,
                        "--workspace-remap",
                        ".",
                        "--message-format",
                        "json",
                    ],
                    env=env,
                )
            )
            listed(archived, kind, instrumented=False)
            try:
                listed(archived, kind, instrumented=True)
            except ValueError:
                pass
            else:
                raise ValueError("ordinary archive accepted as a witness")


def run(args: list[str]) -> None:
    if "OCE_BLESS_FRAME_DIGESTS" in os.environ:
        raise ValueError("bless Stage separately with the filtered schedule test")
    kind = args[0] if args[0] in WITNESSES else "blob"
    package, binary, witness = WITNESSES[kind]
    suite = f"{package}::{binary}"
    if args in ([kind], [kind, "--release"]):
        release = "--release" in args
        args = [
            "cargo",
            "nextest",
            "run",
            "-p",
            package,
            "--test",
            binary,
            "--locked",
            "--profile",
            "ci-release" if release else "ci",
            *(["--cargo-profile", "release"] if release else []),
            "--no-tests=fail",
        ]
    if args[:3] == ["cargo", "nextest", "archive"]:
        configure()
        subprocess.run(args, check=True)
        return
    if args[:3] != ["cargo", "nextest", "run"] or "--no-tests=fail" not in args:
        raise ValueError("expected a nextest run with empty selections fatal")
    profile = args[args.index("--profile") + 1]
    listing = [
        "cargo",
        "nextest",
        "list",
        "--message-format",
        "json",
        *(arg for arg in args[3:] if arg != "--no-tests=fail"),
    ]
    if "--archive-file" not in args and "--target" not in args:
        ordinary(kind, listing, args)
    configure()
    tests = listed(
        json.loads(subprocess.check_output(listing)), kind, instrumented=True
    )
    for exact in (False, True):
        env = os.environ.copy()
        if not exact:
            env.pop("OCE_ROUND_TRIP_OUT", None)
        command = args + (["-E", f"test(={witness})"] if exact else [])
        # Nextest's default store is workspace-relative even with CARGO_TARGET_DIR.
        report = Path("target/nextest") / profile / "junit.xml"
        report.unlink(missing_ok=True)
        subprocess.run(command, check=True, env=env)
        completed(report, suite, {witness} if exact else tests)
        label = "exact" if exact else "full"
        destination = TARGET / "nextest" / profile / f"{binary}-{label}.xml"
        destination.parent.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(report, destination)
    print(f"{suite}: {len(tests)} tests and exact {witness} passed")


if __name__ == "__main__":
    run(sys.argv[1:])
