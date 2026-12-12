"""Offline canary controls: two registered bundles, no engine or network required."""

import json
import os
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
            "spec_id": "spec",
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
                '---\nstatus: verified\nverified:\n  content_id: "original"\n'
                '  engine_version: "1"\n  spec_id: "spec"\n  mutants: { caught: 1, total: 1 }\n---\n'
            )
            (directory / "vectors.json").write_text(
                '{"mutants":[{"path":"mutants/error.cxf.jsonld"}],"scenarios":[{}]}'
            )
        (self.root / "faults/registry.json").write_text(
            '{"rules":[{"family":"ahu","id":"AHU-0001","status":"verified"}]}'
        )
        (self.root / "routines/registry.json").write_text(
            '{"routines":[{"directory":"g36/zone/state","status":"verified"}]}'
        )
        self.identity = b"original\n"
        self.verdict = 0
        self.emitted = '{"S231:translationSoftwareVersion": "2"}'
        self.draft = None

    def command(self, argv, *, cwd, capture_output, check):
        _, verb, *args = argv
        code = 0
        output = b""
        if verb == "emit":
            self.assertEqual(
                args[1:4], ["--namespace", "urn:open-control-library:bundle:", "-o"]
            )
            self.assertTrue((cwd / args[0]).is_file())
            Path(args[-1]).write_text(self.emitted)
        elif verb == "id":
            self.assertNotEqual(cwd, self.draft)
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
                    *([] if cwd == self.draft else ["--require-mutants-caught"]),
                    "--out",
                ],
            )
            fresh = json.loads(json.dumps(self.receipt))
            if cwd == self.draft:
                del fresh["body"]["mutants"]
            (Path(args[-1]) / "receipt.json").write_text(json.dumps(fresh))
            code = self.verdict
        return subprocess.CompletedProcess(argv, code, output, b"")

    def replay(self):
        with patch.object(subprocess, "run", self.command):
            return canary.replay(self.root, Path("oce"))

    def test_version_only_change_is_clean(self):
        self.receipt["engine_version"] = "2"
        self.assertEqual(
            self.replay(),
            "2 bundles checked (0 drafts); 2 scenarios passed; 2 mutants caught; 0 bundles with drift.",
        )

    def test_graph_and_mutant_keep_every_other_byte(self):
        for file in (
            self.fault / "graph.cxf.jsonld",
            self.routine / "mutants/error.cxf.jsonld",
        ):
            file.write_bytes(file.read_bytes() + b"\n")
        report = self.replay()
        self.assertIn("`faults/ahu/AHU-0001`: emit (`graph.oce`)", report)
        self.assertIn("`routines/g36/zone/state`: emit (`mutants/error.oce`)", report)

    def test_invalid_version_is_drift_only_on_output(self):
        stored = self.fault / "graph.cxf.jsonld"
        original = stored.read_text()
        for value in ("{}", original.replace('"1"', '""'), original + original):
            with self.subTest(value=value):
                self.emitted = value
                self.assertEqual(self.replay().count(": emit"), 2)
                stored.write_text(value)
                with self.assertRaisesRegex(ValueError, "translator version"):
                    self.replay()
                stored.write_text(original)

    def test_hostile_mutant_names(self):
        for name in ("@user.oce", "[url](x).oce", "line\nbreak.oce", "bad..name.oce"):
            with self.subTest(name=name):
                path = self.fault / "mutants" / name
                path.touch()
                with self.assertRaisesRegex(ValueError, "mutant name"):
                    self.replay()
                path.unlink()

    def test_draft_replays_without_stamp_or_mutants(self):
        self.draft = self.fault
        registry = self.root / "faults/registry.json"
        registry.write_text(registry.read_text().replace("verified", "draft"))
        (self.fault / "card.md").write_text("---\nstatus: draft\n---\n")
        (self.fault / "receipt.json").unlink()
        for path in (self.fault / "mutants").iterdir():
            path.unlink()
        (self.fault / "vectors.json").write_text('{"scenarios":[{}]}')
        self.assertEqual(
            self.replay(),
            "2 bundles checked (1 drafts); 2 scenarios passed; 1 mutants caught; 0 bundles with drift.",
        )

    def test_registry_paths_must_be_exact(self):
        for registry, old, new in (
            ("faults", "ahu", "nested/faults/ahu"),
            ("routines", "g36/zone/state", "g36"),
        ):
            path = self.root / registry / "registry.json"
            saved = path.read_text()
            path.write_text(saved.replace(old, new))
            with self.assertRaisesRegex(ValueError, "location"):
                self.replay()
            path.write_text(saved)

    def test_id_and_card(self):
        self.identity = b"changed"
        self.assertEqual(self.replay().count(": id"), 2)
        self.identity = b"original"
        card = self.fault / "card.md"
        original = card.read_text()
        card.write_text(original.replace("original", "stale"))
        self.assertEqual(self.replay().count(": id"), 1)
        for old in ('"1"', '"spec"', "caught: 1", "total: 1"):
            card.write_text(
                original.replace(old, old.replace("1", "2").replace("spec", "other"))
            )
            self.assertEqual(self.replay().count("receipt (card stamp)"), 1)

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


@patch.dict(
    "os.environ",
    GITHUB_EVENT_NAME="schedule",
    GITHUB_REF="refs/heads/development",
    GITHUB_SERVER_URL="https://example.org",
    GITHUB_REPOSITORY="org/repo",
    GITHUB_RUN_ID="1",
)
class Issue(unittest.TestCase):
    revision = "a" * 40
    prefix = "1 bundles checked (0 drafts); 1 scenarios passed; 1 mutants caught; "
    drift = prefix + "1 bundles with drift.\n- `x`: id"
    clean = prefix + "0 bundles with drift."

    def test_open_update_clear_then_stay_quiet(self):
        with patch.object(
            canary, "gh", side_effect=["", "", "", "url", "", "7", "", "7", "", ""]
        ) as gh:
            for report in (self.drift, self.drift, self.clean, self.clean):
                canary.publish(report, self.revision)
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
            self.assertIn(self.revision, gh.call_args_list[3].args[-1])
            self.assertIn(self.revision, gh.call_args_list[6].kwargs["body"])
            self.assertIn(self.drift, gh.call_args_list[6].kwargs["body"])
            self.assertIn("Drift cleared", gh.call_args_list[8].args[-1])

    def test_dispatch_only_publishes_from_development(self):
        os.environ["GITHUB_EVENT_NAME"] = "workflow_dispatch"
        with patch.object(canary, "gh", return_value="7") as gh:
            canary.publish(self.drift, self.revision)
            self.assertEqual(gh.call_args.args[:2], ("issue", "comment"))
            gh.reset_mock()
            for ref in ("refs/heads/ci/test", "refs/tags/development"):
                os.environ["GITHUB_REF"] = ref
                with patch("builtins.print") as log:
                    canary.publish(self.drift, self.revision)
                    canary.publish(self.clean, self.revision)
                    log.assert_called_with(f"Publishing skipped for {ref}")
                with self.assertRaisesRegex(ValueError, "incomplete"):
                    canary.publish(self.drift.splitlines()[0], self.revision)
            gh.assert_not_called()

    def test_large_report_keeps_whole_lines_and_logs_everything(self):
        lines = [
            f"- `bundle-{index}`: " + "emit (`mutants/file.oce`), " * 10
            for index in range(400)
        ]
        summary = (
            self.prefix.replace("1 bundles", "400 bundles") + "400 bundles with drift."
        )
        report = "\n".join([summary, *lines])
        with (
            patch.object(canary, "gh", return_value="7") as gh,
            patch("builtins.print") as log,
        ):
            canary.publish(report, self.revision)
            self.assertIn(report, log.call_args.args[0])
            body = gh.call_args.kwargs["body"]
            self.assertLessEqual(len(body), 60000)
            self.assertIn("/actions/runs/1", body)
            self.assertIn(summary, body)
            kept = [line for line in body.splitlines() if line.startswith("- ")]
            self.assertGreater(len(kept), 100)
            self.assertEqual(kept, lines[: len(kept)])
            self.assertTrue(
                body.endswith(
                    f"… and {400 - len(kept)} more bundles with drift (see the run log)"
                )
            )

    def test_duplicate_incomplete_and_failed_lookup_are_hard_errors(self):
        with patch.object(canary, "gh", return_value="7\n8") as gh:
            with self.assertRaisesRegex(ValueError, "incomplete"):
                canary.publish(self.drift.splitlines()[0], self.revision)
            gh.assert_not_called()
            with self.assertRaisesRegex(ValueError, "multiple"):
                canary.publish(self.drift, self.revision)
            gh.assert_called_once()
        with (
            patch.object(
                subprocess, "run", side_effect=subprocess.CalledProcessError(1, "gh")
            ),
            self.assertRaises(subprocess.CalledProcessError),
        ):
            canary.publish(self.clean, self.revision)


if __name__ == "__main__":
    unittest.main()
