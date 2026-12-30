"""Exercise the release gate's sole permitted skip and missing-job controls."""

import unittest
from pathlib import Path
from unittest.mock import patch

import release_ci_ok


class ReleaseResults(unittest.TestCase):
    def test_release_needs_match_required_results(self):
        workflow = (
            Path(__file__).resolve().parents[2] / ".github/workflows/release-gate.yml"
        )
        aggregate = workflow.read_text().split("\n  release-ok:\n")[1]
        needs = aggregate.split("    needs:\n")[1].split("    runs-on:")[0]
        self.assertEqual(
            {line.strip().removeprefix("- ") for line in needs.splitlines()},
            release_ci_ok.JOBS,
        )

    @patch("builtins.print")
    def test_event_and_result_matrix(self, _print):
        for event, required in (
            ("schedule", "success"),
            ("workflow_dispatch", "success"),
            ("push", "skipped"),
            ("pull_request", "skipped"),
        ):
            for job in ("library-canary", "gate", "docs-section", "docs-book"):
                for result in ("success", "skipped", "failure", "cancelled", None):
                    with self.subTest(event=event, job=job, result=result):
                        needs = {
                            key: {"result": "success"} for key in release_ci_ok.JOBS
                        }
                        needs["library-canary"]["result"] = required
                        expected = needs.pop(job)["result"]
                        if result is not None:
                            needs[job] = {"result": result}
                        if expected == result:
                            release_ci_ok.check(event, needs)
                        else:
                            with self.assertRaises(ValueError):
                                release_ci_ok.check(event, needs)

    @patch("builtins.print")
    def test_unknown_event_is_refused(self, _print):
        needs = {key: {"result": "success"} for key in release_ci_ok.JOBS}
        for canary in ("success", "skipped"):
            needs["library-canary"]["result"] = canary
            for event in ("merge_group", "pull_request_target", "", None):
                with self.subTest(event=event, canary=canary):
                    with self.assertRaisesRegex(ValueError, "unknown release event"):
                        release_ci_ok.check(event, needs)


if __name__ == "__main__":
    unittest.main()
