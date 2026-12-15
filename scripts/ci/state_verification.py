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


def listed(data: dict, suite: str, witness: str) -> set[str]:
    tests = data["rust-suites"][suite]["testcases"]
    if any(
        case["ignored"] or case["filter-match"]["status"] != "matches"
        for case in tests.values()
    ):
        raise ValueError(f"{suite}: ignored or filtered test")
    names = set(tests)
    if witness not in names:
        raise ValueError(f"{suite}: missing or filtered witness {witness}")
    return names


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


def ordinary(kind: str, listing: list[str], args: list[str]) -> set[str]:
    """Run the ordinary binary and prove it cannot satisfy the instrumented gate."""
    package, binary, witness = WITNESSES[kind]
    suite = f"{package}::{binary}"
    env = os.environ.copy()
    for key in ("OCE_ROUND_TRIP_OUT", "OCE_ROUND_TRIP_EXPECT"):
        env.pop(key, None)
    data = json.loads(subprocess.check_output(listing, env=env))
    names = listed(data, suite, ORDINARY[kind])
    if witness in names:
        raise ValueError(f"{suite}: witness present without instrumentation")
    report = Path("target/nextest/ci/junit.xml")
    report.unlink(missing_ok=True)
    subprocess.run(args, check=True, env=env)
    completed(report, suite, names)
    if kind == "blob":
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
            if listed(archived, suite, ORDINARY[kind]) != names:
                raise ValueError("ordinary archive changed its test inventory")
            try:
                listed(archived, suite, witness)
            except ValueError:
                pass
            else:
                raise ValueError("ordinary archive accepted as a witness")
    return names - {ORDINARY[kind]}


def run(args: list[str]) -> None:
    if "OCE_BLESS_FRAME_DIGESTS" in os.environ:
        raise ValueError("bless Stage separately with the filtered schedule test")
    kind = args[0] if args[0] in WITNESSES else "blob"
    package, binary, witness = WITNESSES[kind]
    suite = f"{package}::{binary}"
    if args == [kind]:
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
            "ci",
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
    native = "--archive-file" not in args and "--target" not in args and profile == "ci"
    unrelated = ordinary(kind, listing, args) if native else None
    configure()
    tests = listed(json.loads(subprocess.check_output(listing)), suite, witness)
    if ORDINARY[kind] in tests or (
        unrelated is not None and tests - {witness} != unrelated
    ):
        raise ValueError(f"{suite}: wrapper collision or unrelated tests changed")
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
