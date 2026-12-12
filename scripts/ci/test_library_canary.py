"""Offline canary controls: two registered bundles, no engine or network required."""

import hashlib
import json
import os
import subprocess
import unittest
from importlib import import_module
from pathlib import Path
from tempfile import TemporaryDirectory
from unittest.mock import patch

import library_canary as canary

ROOT = Path(__file__).resolve().parents[2]
CONTENT = "oce:canon1:" + "a" * 64
SPEC = "spec:fnv1a128:" + "b" * 32
RUN = subprocess.run


def built_reader():
    if binary := os.environ.get("OCE_READ_INDEX"):
        return Path(binary)
    target = Path(os.environ.get("CARGO_TARGET_DIR", ROOT / "target"))
    for profile in ("release", "debug"):
        binary = target / profile / "examples/read_index"
        if binary.is_file():
            return binary
    return None


def manifest(directory: Path) -> list[dict]:
    files = []
    for path in sorted(directory.rglob("*")):
        if path.is_file():
            data = path.read_bytes()
            files.append(
                {
                    "path": path.relative_to(directory).as_posix(),
                    "bytes": len(data),
                    "sha256": hashlib.sha256(data).hexdigest(),
                }
            )
    return files


class Replay(unittest.TestCase):
    def setUp(self):
        temp = TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)
        self.fault = self.root / "faults/ahu/AHU-0001"
        self.routine = self.root / "routines/g36/zone/state"
        self.receipt = {
            "content_id": CONTENT,
            "spec_id": SPEC,
            "engine_version": "0.9.0",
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
            (directory / "diagram.svg").write_text("<svg/>")
            (directory / "card.md").write_bytes(b"\xff")  # Opaque to the engine.
            (directory / "vectors.json").write_text(
                '{"mutants":[{"path":"mutants/error.cxf.jsonld"}],"scenarios":[{}]}'
            )
        for filename in (
            "class-manifest.json",
            "interface.json",
            "overview.svg",
            "source.md",
            "specialization.json",
            "specialization.schema.json",
        ):
            (self.routine / filename).write_text("{}")
        self.rows: list[dict] = [
            {
                "kind": kind,
                "id": name,
                "name": name,
                "equipment": "ahu" if kind == "fault" else "zone",
                "derived_from": None,
                "g36": None if kind == "fault" else "5.3",
                "files": manifest(directory),
                "path": str(directory.relative_to(self.root)),
                "status": status,
                "content_id": CONTENT,
                "verified": {
                    "content_id": CONTENT,
                    "engine_version": "0.9.0",
                    "spec_id": SPEC,
                    "mutants": {"caught": 1, "total": 1},
                },
            }
            for kind, name, directory, status in (
                ("fault", "AHU-0001", self.fault, "verified"),
                ("routine", "G36-ZONE", self.routine, "reference"),
            )
        ]
        self.rows[0]["method"] = "rule"
        self.index = {
            "schema": "oce/registry/v1",
            "engine_version": "0.9.0",
            "bundles": self.rows,
        }
        self.identity = (CONTENT + "\n").encode()
        self.verdict = 0
        self.emitted = '{"S231:translationSoftwareVersion": "2"}'
        self.draft = None

    def command(
        self, argv, *, cwd=None, capture_output=False, check, stdin=None, stdout=None
    ):
        if stdin is not None:
            self.assertEqual(argv, [Path("examples/read_index")])
            self.assertTrue(check)
            self.assertEqual(stdout, subprocess.PIPE)
            if reader := built_reader():
                return RUN([reader], stdin=stdin, stdout=stdout, check=check)
            # No Rust build in the offline PR fixture job. Model the refusal
            # exercised below rather than letting a bad stamp reach replay.
            data = stdin.read()
            index = json.loads(data)
            for row in index["bundles"]:
                stamp = row["verified"]
                if stamp and (
                    stamp["content_id"] != row["content_id"]
                    or stamp["engine_version"] != index["engine_version"]
                ):
                    raise subprocess.CalledProcessError(1, argv)
            return subprocess.CompletedProcess(argv, 0, data)
        assert cwd is not None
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
        data = (
            json.dumps(self.index, ensure_ascii=False, sort_keys=True, indent=2) + "\n"
        )
        (self.root / "registry.json").write_bytes(data.encode())
        with patch.object(subprocess, "run", self.command):
            return canary.replay(self.root, Path("oce"))

    def test_version_only_change_is_clean(self):
        self.receipt["engine_version"] = "0.10.0"
        self.assertEqual(
            self.replay(),
            "2 bundles checked (0 drafts); 2 scenarios passed; 2 mutants caught; 0 bundles with drift.",
        )

    def test_spec_id_change_across_versions_is_drift(self):
        self.receipt.update(
            engine_version="0.10.0", spec_id="spec:fnv1a128:" + "c" * 32
        )
        self.assertEqual(self.replay().count(": spec_id"), 2)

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

    def make_draft(self):
        self.draft = self.fault
        self.rows[0].update(status="draft", verified=None, content_id=None)
        (self.fault / "receipt.json").unlink()
        for path in (self.fault / "mutants").iterdir():
            path.unlink()
        (self.fault / "vectors.json").write_text('{"scenarios":[{}]}')
        self.rows[0]["files"] = manifest(self.fault)

    def test_fixture_matches_registry_schema(self):
        try:
            schema = import_module("jsonschema")
        except ModuleNotFoundError:
            self.skipTest("optional jsonschema is not installed")
        path = ROOT / "crates/leverage/oce-registry/schema/registry.schema.json"
        contract = json.loads(path.read_bytes())
        schema.validate(self.index, contract)
        self.make_draft()
        schema.validate(self.index, contract)

    def test_draft_replays_without_stamp_or_mutants(self):
        self.make_draft()
        self.assertEqual(
            self.replay(),
            "2 bundles checked (1 drafts); 2 scenarios passed; 1 mutants caught; 0 bundles with drift.",
        )

        (self.fault / "receipt.json").touch()
        with self.assertRaisesRegex(ValueError, "receipt.json"):
            self.replay()

    def test_inconsistent_index_is_a_hard_error_before_replay(self):
        for field, value in (
            ("content_id", "oce:canon1:" + "c" * 64),
            ("engine_version", "0.8.0"),
        ):
            with (
                patch.dict(self.rows[0]["verified"], {field: value}),
                patch.object(canary, "check") as check,
                self.assertRaises(subprocess.CalledProcessError),
            ):
                self.replay()
            check.assert_not_called()

    def test_missing_and_unlisted_directories(self):
        moved = self.root / "elsewhere"
        self.routine.rename(moved)
        with self.assertRaisesRegex(ValueError, "directories"):
            self.replay()
        moved.rename(self.routine)
        for extra in (self.fault.parent / "AHU-0002", self.routine.parent / "other"):
            extra.mkdir()
            with self.assertRaisesRegex(ValueError, extra.name):
                self.replay()
            extra.rmdir()

    def test_id_and_registry_stamp(self):
        self.identity = ("oce:canon1:" + "c" * 64).encode()
        self.assertEqual(self.replay().count(": id"), 2)

    def test_stored_receipt_disagrees_with_valid_stamp(self):
        stored = self.fault / "receipt.json"
        receipt = json.loads(stored.read_bytes())
        score = receipt["body"]["mutants"]
        for source, field, value in (
            (receipt, "engine_version", "0.8.0"),
            (receipt, "spec_id", "spec:fnv1a128:" + "c" * 32),
            (score, "caught", 0),
            (score, "total", 2),
        ):
            with patch.dict(source, {field: value}):
                stored.write_text(json.dumps(receipt))
                self.rows[0]["files"] = manifest(self.fault)
                self.assertEqual(self.replay().count("receipt (registry stamp)"), 1)

    def test_stored_receipt_identity_across_versions(self):
        self.receipt["engine_version"] = "0.10.0"
        stored = self.routine / "receipt.json"
        stored.write_text(stored.read_text().replace(CONTENT, "oce:canon1:" + "c" * 64))
        self.rows[1]["files"] = manifest(self.routine)
        self.assertIn("`routines/g36/zone/state`: id", self.replay())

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
        with self.assertRaisesRegex(ValueError, "registry"):
            self.replay()
        for row in self.rows:
            with (
                patch.dict(self.index, bundles=[row]),
                self.assertRaisesRegex(ValueError, "empty"),
            ):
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
