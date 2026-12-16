"""Negative controls for the ordinary and instrumented nextest boundaries."""

import json
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

import state_verification as runner


def listing(kind: str, names: set[str]) -> dict:
    package, binary, _ = runner.WITNESSES[kind]
    cases = {
        name: {"ignored": False, "filter-match": {"status": "matches"}}
        for name in names
    }
    return {"rust-suites": {f"{package}::{binary}": {"testcases": cases}}}


class InventoryControls(unittest.TestCase):
    def test_ignored_filtered_and_incomplete_reports_are_refused(self):
        for kind, (package, binary, witness) in runner.WITNESSES.items():
            suite = f"{package}::{binary}"
            names = runner.expected_names(kind, instrumented=True)
            for ignored in (True, False):
                data = listing(kind, names)
                case = data["rust-suites"][suite]["testcases"][witness]
                if ignored:
                    case["ignored"] = True
                else:
                    case["filter-match"]["status"] = "mismatch"
                with self.assertRaisesRegex(ValueError, "ignored or filtered"):
                    runner.listed(data, kind, instrumented=True)
            with tempfile.TemporaryDirectory() as directory:
                report = Path(directory) / "junit.xml"
                for outcome in ("skipped", "failure", "error", "missing"):
                    cases = "".join(
                        f'<testcase classname="{suite}" name="{name}">'
                        + (f"<{outcome}/>" if name == witness else "")
                        + "</testcase>"
                        for name in names
                        if name != witness or outcome != "missing"
                    )
                    report.write_text(
                        f"<testsuites><testsuite>{cases}</testsuite></testsuites>",
                        encoding="utf-8",
                    )
                    with self.assertRaisesRegex(ValueError, "incomplete run"):
                        runner.completed(report, suite, names)

    def test_ordinary_and_instrumented_are_not_interchangeable(self):
        for kind in runner.WITNESSES:
            for flagged in (True, False):
                with self.subTest(kind=kind, flagged=flagged):
                    names = runner.expected_names(kind, instrumented=flagged)
                    data = listing(kind, names)
                    runner.listed(data, kind, instrumented=flagged)
                    with self.assertRaisesRegex(ValueError, "missing"):
                        runner.listed(data, kind, instrumented=not flagged)
                    for name in names:
                        with self.assertRaisesRegex(ValueError, "missing"):
                            runner.listed(
                                listing(kind, names - {name}),
                                kind,
                                instrumented=flagged,
                            )

    def test_partial_binary_never_reaches_execution(self):
        for path, args in (
            ("archive", ["--archive-file", "partial.tar.zst", "--profile", "ci"]),
            ("WASI", ["--target", "wasm32-wasip1", "--profile", "ci"]),
            ("release", ["--profile", "ci-release", "--cargo-profile", "release"]),
        ):
            command = ["cargo", "nextest", "run", *args, "--no-tests=fail"]
            for flagged in (True, False):
                names = runner.expected_names("blob", instrumented=flagged)
                names.remove(
                    next(name for name in names if name.startswith("controls::"))
                )
                with (
                    self.subTest(path=path, flagged=flagged),
                    patch.object(runner, "ordinary"),
                    patch.object(runner, "configure"),
                    patch.object(
                        runner.subprocess,
                        "check_output",
                        return_value=json.dumps(listing("blob", names)),
                    ),
                    patch.object(runner.subprocess, "run") as execute,
                    self.assertRaisesRegex(ValueError, "missing"),
                ):
                    runner.run(command)
                execute.assert_not_called()

    def test_release_witnesses_select_release_codegen_and_report(self):
        for kind in ("reservation", "replay"):
            with (
                self.subTest(kind=kind),
                patch.object(
                    runner, "ordinary", side_effect=ValueError("stop before build")
                ) as ordinary,
                self.assertRaisesRegex(ValueError, "stop before build"),
            ):
                runner.run([kind, "--release"])
            for command in ordinary.call_args.args[1:]:
                self.assertEqual(command[command.index("--profile") + 1], "ci-release")
                self.assertEqual(
                    command[command.index("--cargo-profile") + 1], "release"
                )


if __name__ == "__main__":
    unittest.main()
