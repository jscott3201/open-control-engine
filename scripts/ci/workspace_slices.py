"""Require every test of the debug workspace suite in exactly one of its nextest slices.

The suite runs as `cargo nextest run --workspace ... --partition slice:K/N`, one run per slice
(issue #1147): release-gate.yml's `test-suite` runs one slice per job, and `.agents/gate.sh full`
runs the N slices one after another. A slice only ever runs its own tests, so a test that fell in
no slice would never run, and no run would fail for it. This lists the suite once per slice, with
the same selection and nextest profile the runs use, and requires:

  * the same test binaries, with the same listing status, and the same tests in every listing;
  * every test that a listing excludes for a reason other than the partition (an ignored test, a
    filter) excluded for that same reason in every listing, so it is outside the suite, not lost;
  * every other test selected by exactly one slice and outside the partition in all the others;
  * no slice that selects no test.

It reads nextest's machine-readable list (`--message-format json`, whose `filter-match` says
`matches`, or `mismatch` with a `reason` such as `partition`), and refuses any shape it does not
know rather than guess. Usage: python3 scripts/ci/workspace_slices.py N, N at least 2.
"""

import json
import subprocess
import sys
from collections.abc import Callable, Sequence

USAGE = "usage: python3 scripts/ci/workspace_slices.py N  (the number of slices, 2 or more)"


def listing_command(index: int, slices: int) -> list[str]:
    """The listing of one slice: the run's own selection and profile, as JSON."""
    return [
        "cargo",
        "nextest",
        "list",
        "--workspace",
        "--locked",
        "--profile",
        "ci",
        "--message-format",
        "json",
        "--partition",
        f"slice:{index}/{slices}",
    ]


def tests_of(listing: object, index: int) -> tuple[dict[str, str], dict[tuple[str, str], str]]:
    """The binaries of one listing with their status, and each test's verdict in it.

    A verdict is `matches`, `partition`, or `excluded:<reason>` for any other mismatch.
    """
    if not isinstance(listing, dict) or not isinstance(listing.get("rust-suites"), dict):
        raise ValueError(f"slice {index}: the listing has no rust-suites table")
    binaries: dict[str, str] = {}
    verdicts: dict[tuple[str, str], str] = {}
    for binary, suite in listing["rust-suites"].items():
        if not isinstance(suite, dict) or not isinstance(suite.get("testcases"), dict):
            raise ValueError(f"slice {index}: binary {binary} has no testcases table")
        binaries[binary] = str(suite.get("status"))
        for name, case in suite["testcases"].items():
            match = case.get("filter-match") if isinstance(case, dict) else None
            status = match.get("status") if isinstance(match, dict) else None
            reason = match.get("reason") if isinstance(match, dict) else None
            if status == "matches" and reason is None:
                verdicts[(binary, name)] = "matches"
            elif status == "mismatch" and reason == "partition":
                verdicts[(binary, name)] = "partition"
            elif status == "mismatch" and isinstance(reason, str) and reason:
                verdicts[(binary, name)] = f"excluded:{reason}"
            else:
                raise ValueError(f"slice {index}: {binary} {name} has an unknown filter-match {match!r}")
    return binaries, verdicts


def check(listings: Sequence[object]) -> str:
    """Raise ValueError unless the listings, slice 1 first, cover the suite once; else summarise."""
    slices = len(listings)
    if slices < 2:
        raise ValueError(f"{slices} listing(s): a partition needs at least two slices")
    parsed = [tests_of(listing, index) for index, listing in enumerate(listings, start=1)]
    binaries, first = parsed[0]
    for index, (other_binaries, verdicts) in enumerate(parsed[1:], start=2):
        if other_binaries != binaries:
            raise ValueError(f"slice {index} lists other binaries, or other statuses, than slice 1")
        if verdicts.keys() != first.keys():
            extra = sorted(verdicts.keys() ^ first.keys())[:3]
            raise ValueError(f"slice {index} lists other tests than slice 1, for example {extra}")
    counts = [0] * slices
    excluded = 0
    for test in sorted(first):
        seen = [verdicts[test] for _, verdicts in parsed]
        label = f"{test[0]} {test[1]}"
        if any(verdict.startswith("excluded:") for verdict in seen):
            if len(set(seen)) != 1:
                raise ValueError(f"{label} is excluded in some slices and not others: {seen}")
            excluded += 1
            continue
        selected = [index for index, verdict in enumerate(seen) if verdict == "matches"]
        if len(selected) != 1:
            where = ", ".join(str(index + 1) for index in selected) or "none"
            raise ValueError(f"{label} is selected by {len(selected)} slices ({where}), not exactly one")
        counts[selected[0]] += 1
    for index, count in enumerate(counts, start=1):
        if count == 0:
            raise ValueError(f"slice {index} of {slices} selects no test")
    return (
        f"OK: {sum(counts)} tests of {len(binaries)} binaries in exactly one of {slices} slices "
        f"({', '.join(str(count) for count in counts)}); {excluded} excluded from every slice "
        "by another filter."
    )


# The first listing builds every test binary of the workspace, so a cold build runs inside it. The
# bound is generous for that, inside release-gate.yml's 60-minute limit on a slice cell, and is
# there so that a hung build or test binary fails this check instead of holding a local gate open.
LISTING_TIMEOUT_SECONDS = 2400


def run_listing(
    command: list[str], run: Callable[..., subprocess.CompletedProcess] = subprocess.run
) -> object:
    """Run one listing and parse its standard output; cargo's build output goes to stderr."""
    completed = run(command, check=True, stdout=subprocess.PIPE, timeout=LISTING_TIMEOUT_SECONDS)
    return json.loads(completed.stdout)


def main(argv: Sequence[str], lister: Callable[[list[str]], object] = run_listing) -> int:
    if len(argv) != 1 or not (argv[0].isascii() and argv[0].isdigit()) or int(argv[0]) < 2:
        print(USAGE, file=sys.stderr)
        return 2
    slices = int(argv[0])
    try:
        listings = [lister(listing_command(index, slices)) for index in range(1, slices + 1)]
        print(check(listings))
    except (ValueError, subprocess.SubprocessError, OSError) as error:
        print(f"FAIL: workspace slices: {error}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
