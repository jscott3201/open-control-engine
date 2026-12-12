"""Offline canary controls: two registered bundles, no engine or network required."""

import json
import subprocess
import unittest
from pathlib import Path
from tempfile import TemporaryDirectory
from unittest.mock import patch

import library_canary as canary


class Replay(unittest.TestCase):
    def setUp(self):
        temp = TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)
        self.fault = self.root / "faults/ahu/AHU-0001"
        self.routine = self.root / "routines/g36/zone/state"
        self.receipt = {
            "content_id": "original",
            "engine_version": "1",
            "passed": True,
            "body": {
                "totals": {"scenarios": {"pass": 1}},
                "mutants": {"total": 1, "caught": 1},
            },
        }
        for directory in (self.fault, self.routine):
            (directory / "mutants").mkdir(parents=True)
            for stem in ("graph", "mutants/error"):
                (directory / f"{stem}.oce").write_text(stem)
                (directory / f"{stem}.cxf.jsonld").write_text(
                    '{"S231:translationSoftwareVersion": "1"}'
                )
            (directory / "receipt.json").write_text(json.dumps(self.receipt))
            (directory / "card.md").write_text(
                '---\nverified:\n  content_id: "original"\n---\n'
            )
            (directory / "vectors.json").write_text(
                '{"mutants":[{"path":"mutants/error.cxf.jsonld"}],"scenarios":[{}]}'
            )
        (self.root / "faults/registry.json").write_text(
            '{"rules":[{"family":"ahu","id":"AHU-0001"}]}'
        )
        (self.root / "routines/registry.json").write_text(
            '{"routines":[{"directory":"g36/zone/state"}]}'
        )
        self.identity = b"original\n"
        self.verdict = 0

    def command(self, argv, *, cwd, capture_output, check):
        _, verb, *args = argv
        code = 0
        output = b""
        if verb == "emit":
            self.assertEqual(
                args[1:4], ["--namespace", "urn:open-control-library:bundle:", "-o"]
            )
            self.assertTrue((cwd / args[0]).is_file())
            Path(args[-1]).write_text('{"S231:translationSoftwareVersion": "2"}')
        elif verb == "id":
            self.assertEqual(args, ["graph.cxf.jsonld"])
            output = self.identity
        else:
            self.assertEqual(verb, "verify")
            self.assertEqual(
                args[:-1],
                [
                    "vectors.json",
                    "--subject",
                    "graph.cxf.jsonld",
                    "--require-mutants-caught",
                    "--out",
                ],
            )
            (Path(args[-1]) / "receipt.json").write_text(json.dumps(self.receipt))
            code = self.verdict
        return subprocess.CompletedProcess(argv, code, output, b"")

    def replay(self):
        with patch.object(subprocess, "run", self.command):
            return canary.replay(self.root, Path("oce"))

    def test_version_only_change_is_clean(self):
        self.receipt["engine_version"] = "2"
        self.assertEqual(
            self.replay(),
            "2 bundles checked; 2 scenarios passed; 2 mutants caught; 0 bundles with drift.",
        )

    def test_graph_and_mutant_keep_every_other_byte(self):
        for file in (
            self.fault / "graph.cxf.jsonld",
            self.routine / "mutants/error.cxf.jsonld",
        ):
            file.write_bytes(file.read_bytes() + b"\n")
        report = self.replay()
        self.assertIn("`faults/ahu/AHU-0001`: emit (graph.oce)", report)
        self.assertIn("`routines/g36/zone/state`: emit (mutants/error.oce)", report)

    def test_id_and_card(self):
        self.identity = b"changed"
        self.assertEqual(self.replay().count(": id"), 2)
        self.identity = b"original"
        (self.fault / "card.md").write_text(
            '---\nverified:\n  content_id: "stale"\n---\n'
        )
        self.assertEqual(self.replay().count(": id"), 1)

    def test_failed_verdict_and_survivor(self):
        self.verdict = 1
        self.assertEqual(self.replay().count(": verify"), 2)
        self.verdict = 0
        self.receipt["body"]["mutants"]["caught"] = 0
        self.assertEqual(self.replay().count(": verify, receipt"), 2)

    def test_receipt_bytes(self):
        self.receipt["extra"] = True
        self.assertEqual(self.replay().count(": receipt"), 2)

    def test_no_verdict_is_a_hard_error(self):
        self.verdict = 2
        with self.assertRaises(subprocess.CalledProcessError):
            self.replay()

    def test_partial_or_unrecognised_layout_is_a_hard_error(self):
        (self.routine / "mutants/error.oce").unlink()
        with self.assertRaisesRegex(ValueError, "mutant"):
            self.replay()
        (self.fault / "graph.oce").unlink()
        with self.assertRaisesRegex(ValueError, "registries"):
            self.replay()
        (self.root / "faults/registry.json").write_text('{"rules":[]}')
        with self.assertRaisesRegex(ValueError, "empty"):
            self.replay()


class Issue(unittest.TestCase):
    @patch.dict(
        "os.environ",
        GITHUB_SERVER_URL="https://example.org",
        GITHUB_REPOSITORY="org/repo",
        GITHUB_RUN_ID="1",
    )
    def test_open_update_clear_then_stay_quiet(self):
        drift = "1 checked; 1 bundles with drift.\n- `x`: id"
        clean = "1 checked; 0 bundles with drift."
        with patch.object(
            canary, "gh", side_effect=["", "", "", "url", "", "7", "", "7", "", ""]
        ) as gh:
            for report in (drift, drift, clean, clean):
                canary.publish(report)
            self.assertEqual(
                [c.args[:2] for c in gh.call_args_list if c.args[0] != "api"],
                [
                    ("label", "create"),
                    ("issue", "create"),
                    ("issue", "comment"),
                    ("issue", "comment"),
                    ("issue", "close"),
                ],
            )
            self.assertIn(drift, gh.call_args_list[6].kwargs["body"])
            self.assertIn("Drift cleared", gh.call_args_list[8].args[-1])


if __name__ == "__main__":
    unittest.main()
