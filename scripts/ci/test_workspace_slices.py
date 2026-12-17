"""Hostile controls for workspace_slices.py: every way a test could miss its slice and pass.

Each listing is built as nextest writes one (`--message-format json`): binaries under
`rust-suites`, tests under `testcases`, each with a `filter-match`. The happy path deals tests out
the way `--partition slice:K/N` does; every other case breaks one property the check requires.
"""

import copy
import subprocess
import sys
import unittest
from pathlib import Path
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parent))
import workspace_slices

SUITE = {
    "oce-api::facade": ["a", "b", "c", "d"],
    "oce-blocks": ["e", "f"],
    "oce-cli::replay_gate": ["g"],
}
IGNORED = ("oce-blocks", "slow_ignored")


def listings(slices: int = 3, ignored: bool = True) -> list[dict]:
    """One listing per slice, tests dealt out in turn across all binaries, as nextest slices."""
    order = [(binary, name) for binary, names in SUITE.items() for name in names]
    owner = {test: position % slices for position, test in enumerate(order)}
    result = []
    for index in range(slices):
        suites = {}
        for binary, names in SUITE.items():
            cases = {}
            for name in names:
                selected = owner[(binary, name)] == index
                match = {"status": "matches"} if selected else {"status": "mismatch", "reason": "partition"}
                cases[name] = {"kind": "test", "ignored": False, "filter-match": match}
            if ignored and binary == IGNORED[0]:
                cases[IGNORED[1]] = {
                    "kind": "test",
                    "ignored": True,
                    "filter-match": {"status": "mismatch", "reason": "ignored"},
                }
            suites[binary] = {"binary-id": binary, "status": "listed", "testcases": cases}
        result.append({"rust-build-meta": {}, "test-count": len(order), "rust-suites": suites})
    return result


def case(data: list[dict], slice_number: int, binary: str, name: str) -> dict:
    return data[slice_number - 1]["rust-suites"][binary]["testcases"][name]


class Coverage(unittest.TestCase):
    def test_a_complete_partition_passes_and_counts_each_slice(self):
        summary = workspace_slices.check(listings())
        self.assertIn("7 tests of 3 binaries in exactly one of 3 slices (3, 2, 2)", summary)
        self.assertIn("1 excluded from every slice", summary)

    def test_two_slices_pass_too(self):
        self.assertIn("(4, 3)", workspace_slices.check(listings(slices=2)))

    def test_a_test_in_two_slices_fails(self):
        data = listings()
        case(data, 2, "oce-api::facade", "a")["filter-match"] = {"status": "matches"}
        with self.assertRaisesRegex(ValueError, r"oce-api::facade a is selected by 2 slices \(1, 2\)"):
            workspace_slices.check(data)

    def test_a_test_in_no_slice_fails(self):
        data = listings()
        case(data, 1, "oce-api::facade", "a")["filter-match"] = {"status": "mismatch", "reason": "partition"}
        with self.assertRaisesRegex(ValueError, r"oce-api::facade a is selected by 0 slices \(none\)"):
            workspace_slices.check(data)

    def test_a_slice_that_selects_nothing_fails(self):
        data = listings(slices=2)
        for binary, names in SUITE.items():
            for name in names:
                case(data, 1, binary, name)["filter-match"] = {"status": "matches"}
                case(data, 2, binary, name)["filter-match"] = {"status": "mismatch", "reason": "partition"}
        with self.assertRaisesRegex(ValueError, "slice 2 of 2 selects no test"):
            workspace_slices.check(data)

    def test_a_test_missing_from_one_listing_fails(self):
        data = listings()
        del data[2]["rust-suites"]["oce-blocks"]["testcases"]["f"]
        with self.assertRaisesRegex(ValueError, "slice 3 lists other tests than slice 1"):
            workspace_slices.check(data)

    def test_a_binary_missing_from_one_listing_fails(self):
        data = listings()
        del data[1]["rust-suites"]["oce-cli::replay_gate"]
        with self.assertRaisesRegex(ValueError, "slice 2 lists other binaries"):
            workspace_slices.check(data)

    def test_a_binary_skipped_in_one_listing_only_fails(self):
        data = listings()
        data[1]["rust-suites"]["oce-cli::replay_gate"]["status"] = "skipped"
        with self.assertRaisesRegex(ValueError, "slice 2 lists other binaries, or other statuses"):
            workspace_slices.check(data)

    def test_an_exclusion_in_some_slices_only_fails(self):
        data = listings()
        case(data, 2, "oce-blocks", "e")["filter-match"] = {"status": "mismatch", "reason": "expression"}
        with self.assertRaisesRegex(ValueError, "oce-blocks e is excluded in some slices and not others"):
            workspace_slices.check(data)

    def test_one_exclusion_for_two_reasons_fails(self):
        data = listings()
        case(data, 3, *IGNORED)["filter-match"] = {"status": "mismatch", "reason": "default-filter"}
        with self.assertRaisesRegex(ValueError, "slow_ignored is excluded in some slices and not others"):
            workspace_slices.check(data)

    def test_an_unknown_filter_match_fails_closed(self):
        for match in (
            {"status": "maybe"},
            {"status": "mismatch"},
            {"status": "mismatch", "reason": ""},
            {"status": "matches", "reason": "partition"},
            None,
        ):
            with self.subTest(match=match):
                data = listings()
                case(data, 1, "oce-blocks", "e")["filter-match"] = match
                with self.assertRaisesRegex(ValueError, "unknown filter-match"):
                    workspace_slices.check(data)

    def test_a_listing_of_another_shape_fails_closed(self):
        for broken in ({}, {"rust-suites": []}, [], None):
            with self.subTest(broken=broken):
                data = listings()
                data[1] = broken
                with self.assertRaisesRegex(ValueError, "slice 2: the listing has no rust-suites"):
                    workspace_slices.check(data)
        data = listings()
        data[0]["rust-suites"]["oce-blocks"] = {"status": "listed"}
        with self.assertRaisesRegex(ValueError, "slice 1: binary oce-blocks has no testcases"):
            workspace_slices.check(data)

    def test_fewer_than_two_listings_fail(self):
        for data in ([], listings()[:1]):
            with self.subTest(count=len(data)):
                with self.assertRaisesRegex(ValueError, "at least two slices"):
                    workspace_slices.check(data)


class Command(unittest.TestCase):
    def test_each_listing_uses_the_runs_selection_profile_and_its_slice(self):
        self.assertEqual(
            workspace_slices.listing_command(2, 3),
            "cargo nextest list --workspace --locked --profile ci --message-format json "
            "--partition slice:2/3".split(),
        )

    @patch("builtins.print")
    def test_main_lists_every_slice_in_order_and_passes(self, _print):
        data = listings()
        seen = []

        def lister(command):
            seen.append(command[-1])
            return copy.deepcopy(data[len(seen) - 1])

        self.assertEqual(workspace_slices.main(["3"], lister), 0)
        self.assertEqual(seen, ["slice:1/3", "slice:2/3", "slice:3/3"])

    @patch("builtins.print")
    def test_main_fails_on_a_bad_partition_or_a_failed_listing(self, _print):
        broken = listings()
        case(broken, 1, "oce-blocks", "e")["filter-match"] = {"status": "matches"}
        self.assertEqual(workspace_slices.main(["3"], lambda command: broken[int(command[-1][6]) - 1]), 1)

        def failing(command):
            raise subprocess.CalledProcessError(101, command)

        self.assertEqual(workspace_slices.main(["3"], failing), 1)

        def garbled(command):
            raise ValueError("Expecting value: line 1 column 1 (char 0)")

        self.assertEqual(workspace_slices.main(["3"], garbled), 1)

        def hung(command):
            raise subprocess.TimeoutExpired(command, workspace_slices.LISTING_TIMEOUT_SECONDS)

        self.assertEqual(workspace_slices.main(["3"], hung), 1)

    def test_a_listing_runs_under_a_timeout_and_parses_its_output(self):
        calls = []

        def run(command, **options):
            calls.append((command, options))
            return subprocess.CompletedProcess(command, 0, stdout=b'{"rust-suites": {}}')

        command = workspace_slices.listing_command(1, 3)
        self.assertEqual(workspace_slices.run_listing(command, run), {"rust-suites": {}})
        self.assertEqual(
            calls,
            [(command, {"check": True, "stdout": subprocess.PIPE, "timeout": workspace_slices.LISTING_TIMEOUT_SECONDS})],
        )
        self.assertGreater(workspace_slices.LISTING_TIMEOUT_SECONDS, 0)

    def test_a_listing_that_outlives_its_timeout_fails_closed(self):
        def run(command, **options):
            raise subprocess.TimeoutExpired(command, options["timeout"])

        with patch("builtins.print"):
            self.assertEqual(
                workspace_slices.main(["3"], lambda command: workspace_slices.run_listing(command, run)), 1
            )

    @patch("builtins.print")
    def test_main_refuses_a_slice_count_it_cannot_use(self, _print):
        def never(command):
            raise AssertionError("listed with an unusable slice count")

        for argv in ([], ["1"], ["0"], ["-3"], ["three"], ["٣"], ["3", "4"], [""]):
            with self.subTest(argv=argv):
                self.assertEqual(workspace_slices.main(argv, never), 2)


if __name__ == "__main__":
    unittest.main()
