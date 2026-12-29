"""Hostile controls for ci_ok.py: every way a skipped or failed job could read as green.

The last-but-one class composes the real classifier and pr-gate.yml's own lane map with the check.
"""

import os
import subprocess
import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import ci_ok

LANES = {"determinism-matrix": "core", "leverage-lane": "leverage", "clippy": "core"}
# The README lane (issue #503): `facade-contract` is the one job filtered on `readme`.
README_LANES = {**LANES, "facade-contract": "readme"}
# The bare-metal job (issue #1270): `no-std-build` is the one job filtered on `cadence`.
CADENCE_LANES = {**LANES, "no-std-build": "cadence"}


def outputs(
    core="true",
    leverage="true",
    gate_scripts="false",
    docs_only="false",
    readme=None,
    cadence=None,
):
    # `core` implies `readme` and `cadence`, as the classifier emits them; a case that needs another
    # value says so.
    return {
        "core": core,
        "leverage": leverage,
        "readme": core if readme is None else readme,
        "gate_scripts": gate_scripts,
        "docs_only": docs_only,
        "section": "true",
        "cadence": core if cadence is None else cadence,
    }


def needs(lane_outputs, **results):
    data = {
        "changes": {"result": "success", "outputs": lane_outputs},
        "docs": {"result": "success"},
    }
    for job, result in results.items():
        data[job.replace("_", "-")] = {"result": result}
    return data


class ResultCheck(unittest.TestCase):
    def assert_refused(self, data, message, lanes=LANES):
        with self.assertRaisesRegex(ci_ok.CheckError, message):
            ci_ok.check(data, lanes)

    def test_full_lane_all_green_passes(self):
        data = needs(outputs(gate_scripts="true"), determinism_matrix="success",
                     leverage_lane="success", clippy="success")
        self.assertIn("clippy: success", ci_ok.check(data, LANES))

    def test_leverage_only_skips_are_accepted(self):
        data = needs(outputs(core="false"), determinism_matrix="skipped",
                     leverage_lane="success", clippy="skipped")
        report = ci_ok.check(data, LANES)
        self.assertIn("determinism-matrix: skipped by the lane filter (core=false)", report)

    def test_docs_only_skips_every_filtered_job(self):
        data = needs(outputs(core="false", leverage="false", docs_only="true"),
                     determinism_matrix="skipped", leverage_lane="skipped", clippy="skipped")
        ci_ok.check(data, LANES)

    def test_skip_while_lane_ran_fails(self):
        data = needs(outputs(), determinism_matrix="skipped", leverage_lane="success",
                     clippy="success")
        self.assert_refused(data, r"determinism-matrix.*skipped while core=true")

    def test_leverage_lane_skipped_while_leverage_ran_fails(self):
        data = needs(outputs(core="false"), determinism_matrix="skipped",
                     leverage_lane="skipped", clippy="skipped")
        self.assert_refused(data, r"leverage-lane.*skipped while leverage=true")

    def test_gate_script_change_admits_no_skip(self):
        # gate_scripts implies core and gates nothing of its own (issue #502): a gate-script
        # change runs the whole determinism lane, so a determinism job skipped under it fails.
        data = needs(outputs(gate_scripts="true"), determinism_matrix="success",
                     leverage_lane="success", clippy="skipped")
        self.assert_refused(data, r"'clippy': 'skipped while core=true'")

    def test_readme_only_runs_the_readme_job_and_skips_both_other_lanes(self):
        data = needs(outputs(core="false", leverage="false", readme="true"),
                     determinism_matrix="skipped", leverage_lane="skipped", clippy="skipped",
                     facade_contract="success")
        report = ci_ok.check(data, README_LANES)
        self.assertIn("facade-contract: success", report)
        self.assertIn("determinism-matrix: skipped by the lane filter (core=false)", report)
        self.assertIn("leverage-lane: skipped by the lane filter (leverage=false)", report)

    def test_readme_with_leverage_skips_only_the_determinism_lane(self):
        data = needs(outputs(core="false", readme="true"), determinism_matrix="skipped",
                     leverage_lane="success", clippy="skipped", facade_contract="success")
        ci_ok.check(data, README_LANES)

    def test_readme_job_is_skipped_when_the_readme_did_not_change(self):
        data = needs(outputs(core="false"), determinism_matrix="skipped",
                     leverage_lane="success", clippy="skipped", facade_contract="skipped")
        self.assertIn("facade-contract: skipped by the lane filter (readme=false)",
                      ci_ok.check(data, README_LANES))

    def test_readme_job_skipped_while_the_readme_lane_ran_fails(self):
        for lane_outputs in (outputs(core="false", leverage="false", readme="true"), outputs()):
            data = needs(lane_outputs, determinism_matrix="skipped", leverage_lane="skipped",
                         clippy="skipped", facade_contract="skipped")
            self.assert_refused(data, r"'facade-contract': 'skipped while readme=true'",
                                README_LANES)

    def test_broken_quickstart_fails_a_readme_only_change(self):
        # The acceptance case of issue #503: the README lane ran and its job failed.
        for result in ("failure", "cancelled"):
            data = needs(outputs(core="false", leverage="false", readme="true"),
                         determinism_matrix="skipped", leverage_lane="skipped", clippy="skipped",
                         facade_contract=result)
            self.assert_refused(data, f"'facade-contract': '{result}'", README_LANES)

    def test_readme_job_missing_from_the_lane_map_cannot_skip(self):
        # A job filtered on `readme` but absent from JOB_LANES is an unfiltered job to this
        # check: its skip fails, whatever the lane output says.
        data = needs(outputs(core="false"), determinism_matrix="skipped",
                     leverage_lane="success", clippy="skipped", facade_contract="skipped")
        self.assert_refused(data, r"'facade-contract': 'skipped'")

    def test_readme_output_is_required(self):
        for value in (None, "", "yes"):
            broken = outputs(core="false")
            if value is None:
                del broken["readme"]
            else:
                broken["readme"] = value
            data = needs(broken, determinism_matrix="skipped", leverage_lane="success",
                         clippy="skipped", facade_contract="skipped")
            self.assert_refused(data, "missing or not true/false.*readme", README_LANES)

    def test_cadence_change_runs_the_bare_metal_job_beside_the_leverage_lane(self):
        data = needs(outputs(core="false", cadence="true"), determinism_matrix="skipped",
                     leverage_lane="success", clippy="skipped", no_std_build="success")
        report = ci_ok.check(data, CADENCE_LANES)
        self.assertIn("no-std-build: success", report)
        self.assertIn("determinism-matrix: skipped by the lane filter (core=false)", report)

    def test_other_leverage_change_skips_the_bare_metal_job(self):
        data = needs(outputs(core="false"), determinism_matrix="skipped",
                     leverage_lane="success", clippy="skipped", no_std_build="skipped")
        self.assertIn("no-std-build: skipped by the lane filter (cadence=false)",
                      ci_ok.check(data, CADENCE_LANES))

    def test_bare_metal_job_skipped_while_cadence_ran_fails(self):
        for lane_outputs in (outputs(core="false", cadence="true"), outputs()):
            data = needs(lane_outputs, determinism_matrix="success", leverage_lane="success",
                         clippy="success", no_std_build="skipped")
            if lane_outputs["core"] == "false":
                data["determinism-matrix"] = {"result": "skipped"}
                data["clippy"] = {"result": "skipped"}
            self.assert_refused(data, r"'no-std-build': 'skipped while cadence=true'",
                                CADENCE_LANES)

    def test_bare_metal_job_missing_from_the_lane_map_cannot_skip(self):
        data = needs(outputs(core="false"), determinism_matrix="skipped",
                     leverage_lane="success", clippy="skipped", no_std_build="skipped")
        self.assert_refused(data, r"'no-std-build': 'skipped'")

    def test_cadence_output_is_required(self):
        for value in (None, "", "yes"):
            broken = outputs(core="false")
            if value is None:
                del broken["cadence"]
            else:
                broken["cadence"] = value
            data = needs(broken, determinism_matrix="skipped", leverage_lane="success",
                         clippy="skipped", no_std_build="skipped")
            self.assert_refused(data, "missing or not true/false.*cadence", CADENCE_LANES)

    def test_gate_scripts_output_is_still_required(self):
        for value in (None, "", "yes"):
            broken = outputs()
            if value is None:
                del broken["gate_scripts"]
            else:
                broken["gate_scripts"] = value
            data = needs(broken, determinism_matrix="success", leverage_lane="success",
                         clippy="success")
            self.assert_refused(data, "missing or not true/false.*gate_scripts")

    def test_non_object_needs_fails(self):
        for data in ([], [{"result": "success"}], "success", 1, None, True):
            with self.subTest(data=data):
                self.assert_refused(data, "not an object of job results")

    def test_skip_of_unfiltered_job_fails(self):
        data = needs(outputs(), determinism_matrix="success", leverage_lane="success",
                     clippy="success")
        data["docs"] = {"result": "skipped"}
        self.assert_refused(data, r"'docs': 'skipped'")

    def test_failure_and_cancellation_fail_even_when_filtered(self):
        for result in ("failure", "cancelled"):
            data = needs(outputs(core="false"), determinism_matrix=result,
                         leverage_lane="success", clippy="skipped")
            self.assert_refused(data, f"determinism-matrix': '{result}'")

    def test_missing_result_fails(self):
        data = needs(outputs(), determinism_matrix="success", leverage_lane="success",
                     clippy="success")
        data["docs"] = {}
        self.assert_refused(data, "'docs': 'None'")

    def test_failed_classifier_admits_no_skip(self):
        data = needs(outputs(core="false"), determinism_matrix="skipped",
                     leverage_lane="success", clippy="skipped")
        data["changes"]["result"] = "failure"
        self.assert_refused(data, "changes job did not succeed")
        del data["changes"]
        self.assert_refused(data, "changes job did not succeed")

    def test_missing_or_malformed_outputs_fail(self):
        for broken in ({}, {**outputs(), "core": ""}, {**outputs(), "leverage": "False"}):
            data = needs(broken, determinism_matrix="skipped", leverage_lane="skipped",
                         clippy="skipped")
            self.assert_refused(data, "missing or not true/false")

    def test_inconsistent_outputs_fail(self):
        cases = [
            (outputs(core="false", gate_scripts="true"), "gate_scripts=true requires core=true"),
            (outputs(leverage="false"), "core=true requires leverage=true"),
            (outputs(readme="false"), "core=true requires readme=true"),
            (outputs(cadence="false"), "core=true requires cadence=true"),
            (outputs(core="false", leverage="false", cadence="true"),
             "cadence=true requires leverage=true"),
            (outputs(core="false", docs_only="true"), "docs_only=true contradicts"),
            (outputs(core="false", leverage="false", readme="true", docs_only="true"),
             "docs_only=true contradicts"),
        ]
        for lane_outputs, message in cases:
            data = needs(lane_outputs, determinism_matrix="success", leverage_lane="success",
                         clippy="success")
            self.assert_refused(data, message)

    def test_lane_map_must_name_needed_jobs(self):
        data = needs(outputs(), determinism_matrix="success", leverage_lane="success",
                     clippy="success")
        self.assert_refused(data, "names jobs CI OK does not need",
                            {**LANES, "renamed-job": "core"})

    def test_empty_needs_fails(self):
        self.assert_refused({}, "no gating job results reported")


class LaneMap(unittest.TestCase):
    def test_parses_pairs(self):
        self.assertEqual(ci_ok.parse_lanes(" a=core\n b=leverage c=core d=readme "),
                         {"a": "core", "b": "leverage", "c": "core", "d": "readme"})

    def test_refuses_malformed_unknown_duplicate_and_empty(self):
        for text in ("a", "a=", "=core", "a=docs_only", "a=nightly", "a=core a=core", "", "  "):
            with self.assertRaises(ci_ok.CheckError, msg=text):
                ci_ok.parse_lanes(text)

    def test_gate_scripts_is_not_a_filter_lane(self):
        # `gate (light)` was the one job filtered on gate_scripts; with it retired (issue #502) no
        # job may be skipped on that output, so a lane map that names it is refused outright.
        for text in ("gate=gate_scripts", "a=core gate=gate_scripts"):
            with self.assertRaisesRegex(ci_ok.CheckError,
                                        "malformed JOB_LANES entry: 'gate=gate_scripts'"):
                ci_ok.parse_lanes(text)


class RealWorkflow(unittest.TestCase):
    """The real classifier, the real lane map and the result check, composed (issue #503).

    A pull request cannot show its own lane filter working: it changes CI files, so it runs every
    lane. These cases stand in for that run. Each classifies a changed-path list with
    classify-changes.sh, gives every job `CI OK` needs in pr-gate.yml the result GitHub would
    report (`skipped` when its lane output is 'false', `success` otherwise), and runs the check
    with the workflow's own JOB_LANES.
    """

    ROOT = Path(__file__).resolve().parents[2]

    @classmethod
    def setUpClass(cls):
        lines = (cls.ROOT / ".github/workflows/pr-gate.yml").read_text().splitlines()
        start = lines.index("  ci-ok:")
        job = lines[start + 1:]
        needs_at = job.index("    needs:")
        cls.needed = []
        for line in job[needs_at + 1:]:
            if not line.startswith("      - "):
                break
            cls.needed.append(line[len("      - "):].strip())
        lanes_at = job.index("          JOB_LANES: >-")
        pairs = []
        for line in job[lanes_at + 1:]:
            if not line.startswith("            "):
                break
            pairs.append(line.strip())
        cls.lanes = ci_ok.parse_lanes(" ".join(pairs))

    def classify(self, *paths):
        result = subprocess.run(["bash", str(self.ROOT / "scripts/ci/classify-changes.sh")],
                                input="".join(f"{path}\n" for path in paths), text=True,
                                capture_output=True, check=True, cwd=self.ROOT)
        return dict(line.split("=", 1) for line in result.stdout.splitlines())

    def run_for(self, *paths, **overrides):
        """Return (needs, lane-filtered jobs that ran) for a pull request changing `paths`."""
        lane_outputs = self.classify(*paths)
        data = {"changes": {"result": "success", "outputs": lane_outputs}}
        ran = set()
        for job in self.needed:
            if job == "changes":
                continue
            lane = self.lanes.get(job)
            if lane is not None and lane_outputs[lane] == "false":
                data[job] = {"result": "skipped"}
            else:
                data[job] = {"result": "success"}
                if lane is not None:
                    ran.add(job)
        for job, result in overrides.items():
            data[job.replace("_", "-")] = {"result": result}
        return data, ran

    def test_the_workflow_lane_map_is_the_one_under_test(self):
        self.assertIn("facade-contract", self.needed)
        self.assertEqual(self.lanes["facade-contract"], "readme")
        self.assertEqual(self.lanes["leverage-lane"], "leverage")
        self.assertEqual(self.lanes["determinism-matrix"], "core")
        self.assertEqual(
            {job for job, lane in self.lanes.items() if lane == "readme"},
            {"facade-contract"},
        )
        self.assertIn("no-std-build", self.needed)
        self.assertEqual(
            {job for job, lane in self.lanes.items() if lane == "cadence"},
            {"no-std-build"},
        )

    def test_cadence_change_adds_the_bare_metal_job_and_no_determinism_job(self):
        # Issue #1270: oce-cadence stays in the leverage lane, and a change to it runs the
        # bare-metal cell beside that lane; the determinism lane's other jobs stay skipped.
        for paths in (
            ("crates/leverage/oce-cadence/src/cadence.rs",),
            ("crates/leverage/oce-cadence/tests/fixtures/instants.txt", "docs/a.md"),
            ("crates/leverage/oce-cadence/Cargo.toml", "crates/leverage/oce-cli/src/lib.rs"),
        ):
            data, ran = self.run_for(*paths)
            self.assertEqual(ran, {"leverage-lane", "no-std-build", "docs-section"}, paths)
            report = ci_ok.check(data, self.lanes)
            self.assertIn("no-std-build: success", report)
            self.assertIn(
                "determinism-matrix: skipped by the lane filter (core=false)", report
            )
        data, ran = self.run_for("README.md", "crates/leverage/oce-cadence/src/lib.rs")
        self.assertEqual(
            ran, {"leverage-lane", "no-std-build", "facade-contract", "docs-section"}
        )
        ci_ok.check(data, self.lanes)

    def test_other_leverage_changes_skip_the_bare_metal_job(self):
        for path in (
            "crates/leverage/oce-cli/src/lib.rs",
            "crates/leverage/README.md",
            "crates/leverage/oce-cadence-tools/src/lib.rs",
        ):
            data, ran = self.run_for(path)
            self.assertEqual(ran, {"leverage-lane", "docs-section"}, path)
            self.assertIn(
                "no-std-build: skipped by the lane filter (cadence=false)",
                ci_ok.check(data, self.lanes),
            )

    def test_bare_metal_failure_fails_a_cadence_change(self):
        for result in ("failure", "cancelled", "skipped"):
            data, _ = self.run_for(
                "crates/leverage/oce-cadence/src/lib.rs", no_std_build=result
            )
            with self.assertRaisesRegex(ci_ok.CheckError, "'no-std-build'"):
                ci_ok.check(data, self.lanes)

    def test_readme_only_change_runs_quickstart_and_section(self):
        for paths in (
            ("README.md",),
            ("README.md", "docs/ci-and-the-gate.md", "CHANGELOG.md"),
        ):
            data, ran = self.run_for(*paths)
            self.assertEqual(ran, {"facade-contract", "docs-section"}, paths)
            report = ci_ok.check(data, self.lanes)
            self.assertIn("facade-contract: success", report)
            self.assertIn(
                "determinism-matrix: skipped by the lane filter (core=false)", report
            )
            self.assertIn(
                "leverage-lane: skipped by the lane filter (leverage=false)", report
            )

    def test_readme_with_a_leverage_path_adds_the_leverage_lane_only(self):
        data, ran = self.run_for(
            "README.md", "crates/leverage/oce-cli/src/lib.rs", "CHANGELOG.md"
        )
        self.assertEqual(ran, {"facade-contract", "leverage-lane", "docs-section"})
        ci_ok.check(data, self.lanes)

    def test_leverage_without_the_readme_skips_the_readme_job(self):
        data, ran = self.run_for("crates/leverage/oce-cli/src/lib.rs")
        self.assertEqual(ran, {"leverage-lane", "docs-section"})
        self.assertIn(
            "facade-contract: skipped by the lane filter (readme=false)",
            ci_ok.check(data, self.lanes),
        )

    def test_fragment_skips_the_section(self):
        data, ran = self.run_for("changelog.d/change.md")
        self.assertEqual(ran, set())
        ci_ok.check(data, self.lanes)

    def test_documentation_change_waits_for_the_section_and_no_rust_job(self):
        # Issue #1376. The calling job reports the result of the workflow it calls: `failure` for a
        # broken page, `cancelled` for its time limit, and `skipped` if it never started.
        self.assertEqual(self.lanes["docs-section"], "section")
        for paths in (
            ("docs/guide/install.md",),
            ("docs/design/new-note.md", "docs/site.json"),
            ("site/index.md",),
            ("scripts/docs/stage.py",),
        ):
            data, ran = self.run_for(*paths)
            self.assertEqual(ran, {"docs-section"}, paths)
            ci_ok.check(data, self.lanes)
            for job in set(self.needed) - set(self.lanes):
                with self.assertRaises(ci_ok.CheckError, msg=job):
                    ci_ok.check({**data, job: {"result": "skipped"}}, self.lanes)
            for result, message in (
                ("failure", "'docs-section': 'failure'"),
                ("cancelled", "'docs-section': 'cancelled'"),
                ("skipped", "'docs-section': 'skipped while section=true'"),
            ):
                data["docs-section"] = {"result": result}
                with self.assertRaisesRegex(ci_ok.CheckError, message):
                    ci_ok.check(data, self.lanes)
            del data["docs-section"]
            with self.assertRaisesRegex(ci_ok.CheckError, "docs-section"):
                ci_ok.check(data, self.lanes)

    def test_failed_section_fails_every_change_that_runs_it(self):
        for path in ("README.md", "crates/leverage/oce-cli/src/lib.rs", "crates/oce-api/src/lib.rs"):
            data, ran = self.run_for(path, docs_section="failure")
            self.assertIn("docs-section", ran)
            with self.assertRaisesRegex(ci_ok.CheckError, "'docs-section': 'failure'"):
                ci_ok.check(data, self.lanes)

    def test_section_output_cannot_be_missing_malformed_or_deny_a_code_lane(self):
        for value in (None, "yes", "false"):
            data, _ = self.run_for("README.md", docs_section="skipped")
            fields = data["changes"]["outputs"]
            if value is None:
                del fields["section"]
            else:
                fields["section"] = value
            with self.assertRaisesRegex(ci_ok.CheckError, "section"):
                ci_ok.check(data, self.lanes)

    def test_engine_change_runs_every_filtered_job(self):
        for paths in (
            ("website/src/drafts.json",),
            ("docs/site.json", "crates/oce-api/src/lib.rs"),
            ("README.md", "crates/oce-api/src/lib.rs"),
            ("crates/oce-api/README.md",),
            ("README.md", ".github/workflows/pr-gate.yml"),
        ):
            data, ran = self.run_for(*paths)
            self.assertEqual(ran, set(self.lanes), paths)
            ci_ok.check(data, self.lanes)

    def test_broken_quickstart_fails_a_readme_only_change(self):
        data, _ = self.run_for("README.md", facade_contract="failure")
        with self.assertRaisesRegex(ci_ok.CheckError, "'facade-contract': 'failure'"):
            ci_ok.check(data, self.lanes)

    def test_readme_job_that_did_not_start_fails_a_readme_only_change(self):
        data, _ = self.run_for("README.md", facade_contract="skipped")
        with self.assertRaisesRegex(ci_ok.CheckError,
                                    "'facade-contract': 'skipped while readme=true'"):
            ci_ok.check(data, self.lanes)


class Entrypoint(unittest.TestCase):
    def run_script(self, env):
        return subprocess.run([sys.executable, str(Path(ci_ok.__file__))], env=env,
                              capture_output=True, text=True, check=False)

    def test_exit_status_follows_the_check(self):
        import json
        good = needs(outputs(core="false"), determinism_matrix="skipped",
                     leverage_lane="success", clippy="skipped")
        env = {**os.environ, "NEEDS_JSON": json.dumps(good),
               "JOB_LANES": "determinism-matrix=core leverage-lane=leverage clippy=core"}
        self.assertEqual(self.run_script(env).returncode, 0)
        bad = needs(outputs(), determinism_matrix="skipped", leverage_lane="success",
                    clippy="success")
        self.assertEqual(self.run_script({**env, "NEEDS_JSON": json.dumps(bad)}).returncode, 1)
        readme_env = {**env, "JOB_LANES": env["JOB_LANES"] + " facade-contract=readme"}
        readme_only = needs(outputs(core="false", leverage="false", readme="true"),
                            determinism_matrix="skipped", leverage_lane="skipped",
                            clippy="skipped", facade_contract="success")
        self.assertEqual(
            self.run_script({**readme_env, "NEEDS_JSON": json.dumps(readme_only)}).returncode, 0)
        readme_only["facade-contract"] = {"result": "failure"}
        self.assertEqual(
            self.run_script({**readme_env, "NEEDS_JSON": json.dumps(readme_only)}).returncode, 1)
        retired = {**env, "JOB_LANES": env["JOB_LANES"] + " gate=gate_scripts"}
        self.assertEqual(self.run_script(retired).returncode, 1)
        self.assertEqual(self.run_script({**env, "NEEDS_JSON": "not json"}).returncode, 1)
        for text in ("[]", "null", '"success"', "[{\"result\": \"success\"}]"):
            result = self.run_script({**env, "NEEDS_JSON": text})
            self.assertEqual(result.returncode, 1, text)
            self.assertIn("CI OK: FAIL: NEEDS_JSON is not an object", result.stderr, text)
            self.assertNotIn("Traceback", result.stderr, text)
        missing = {k: v for k, v in env.items() if k != "NEEDS_JSON"}
        self.assertEqual(self.run_script(missing).returncode, 1)
        self.assertEqual(self.run_script({**env, "JOB_LANES": ""}).returncode, 1)


if __name__ == "__main__":
    unittest.main()
