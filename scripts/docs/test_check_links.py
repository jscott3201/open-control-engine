"""Regression tests for generated-document link checks."""

from __future__ import annotations

import difflib
import html
import re
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path, PurePosixPath

import stage as docs_stage
from test_forward_book import ForwardingPages  # noqa: F401  The docs job runs this file only.

CHECKER = Path(__file__).with_name("check_links.py")


class GeneratedNavigationTests(unittest.TestCase):
    """Exercise the generated mdBook navigation."""

    def test_guide_anchor_stays_local_but_repository_readme_is_pinned(self) -> None:
        """The documentation map and project README have different published destinations."""
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            (root / "README.md").write_text("# Quickstart\n")
            staged = root / "status-and-roadmap.md"
            staged.write_text(
                "[Guide](README.md#inspect-the-interface)\n"
                "[Project](../README.md#quickstart)\n"
            )
            revision = "a" * 40
            docs_stage.rewrite_staged_links(
                root, staged, PurePosixPath("docs/status-and-roadmap.md"), revision
            )
            self.assertEqual(
                staged.read_text(),
                "[Guide](index.html#inspect-the-interface)\n"
                f"[Project]({docs_stage.REPOSITORY_URL}/blob/{revision}/README.md#quickstart)\n",
            )

    def test_staged_navigation_includes_strict_bit_evidence_exactly_once(self) -> None:
        """A copied Markdown file alone does not produce the linked HTML chapter."""
        with tempfile.TemporaryDirectory() as temporary:
            staged, _, revision = docs_stage.stage_book(Path(temporary) / "book", "a" * 40)
            summary = (staged / "src" / "SUMMARY.md").read_text()
            self.assertEqual(summary.splitlines().count(
                "- [Pinned strict-bit signal evidence](docs/strict-bit-evidence.md)"), 1)
            self.assertEqual(summary.count("(docs/strict-bit-evidence.md)"), 1)
            chapter = (staged / "src" / "docs" / "strict-bit-evidence.md").read_text()
            self.assertIn(f"/blob/{revision}/crates/oce-conformance/tests/fixtures/strict_bits/", chapter)

    def test_staged_navigation_includes_complete_frame_contract_exactly_once(self) -> None:
        """The linked frame contract is staged and has one navigation entry."""

        with tempfile.TemporaryDirectory() as temporary:
            staged, _, _ = docs_stage.stage_book(Path(temporary) / "book", "a" * 40)

            summary = (staged / "src" / "SUMMARY.md").read_text(encoding="utf-8")
            chapter = "- [Complete-frame contract](docs/complete-frame-contract.md)"
            self.assertIn(chapter, summary.splitlines())
            # Count the destination too: a duplicate under a different title is still a duplicate.
            self.assertEqual(summary.count("(docs/complete-frame-contract.md)"), 1)
            self.assertTrue((staged / "src" / "docs" / "complete-frame-contract.md").is_file())

    def test_staged_navigation_includes_state_compatibility_exactly_once(self) -> None:
        """The linked state contract needs a chapter entry, not just a staged copy."""

        with tempfile.TemporaryDirectory() as temporary:
            staged, _, _ = docs_stage.stage_book(Path(temporary) / "book", "a" * 40)

            summary = (staged / "src" / "SUMMARY.md").read_text(encoding="utf-8")
            chapter = "- [State continuation and portability](docs/state-compatibility.md)"
            self.assertEqual(summary.splitlines().count(chapter), 1)
            self.assertEqual(summary.count("(docs/state-compatibility.md)"), 1)
            self.assertTrue((staged / "src" / "docs" / "state-compatibility.md").is_file())

    def test_staged_navigation_includes_replay_record_exactly_once(self) -> None:
        """The replay contract is staged and reachable through one generated chapter."""

        with tempfile.TemporaryDirectory() as temporary:
            staged, _, _ = docs_stage.stage_book(Path(temporary) / "book", "a" * 40)

            summary = (staged / "src" / "SUMMARY.md").read_text(encoding="utf-8")
            chapter = "- [Canonical replay record](docs/replay-record.md)"
            self.assertEqual(summary.splitlines().count(chapter), 1)
            self.assertEqual(summary.count("(docs/replay-record.md)"), 1)
            self.assertTrue((staged / "src" / "docs" / "replay-record.md").is_file())

    def test_staged_navigation_includes_status_and_roadmap_exactly_once(self) -> None:
        """The README's roadmap link lands on a generated chapter, not only a staged copy."""

        with tempfile.TemporaryDirectory() as temporary:
            staged, _, _ = docs_stage.stage_book(Path(temporary) / "book", "a" * 40)

            summary = (staged / "src" / "SUMMARY.md").read_text(encoding="utf-8")
            chapter = "- [Status and roadmap](docs/status-and-roadmap.md)"
            self.assertEqual(summary.splitlines().count(chapter), 1)
            self.assertEqual(summary.count("(docs/status-and-roadmap.md)"), 1)
            self.assertTrue((staged / "src" / "docs" / "status-and-roadmap.md").is_file())

    def test_authority_projection_navigation_and_inert_history(self):
        """Stage the index byte-exactly; history locators must not become links."""
        with tempfile.TemporaryDirectory() as temporary:
            staged, _, revision = docs_stage.stage_book(Path(temporary) / "book", "a" * 40)
            source = staged / "src" / "docs"
            summary = (staged / "src" / "SUMMARY.md").read_text()
            self.assertEqual(summary.splitlines().count(
                "- [Authority claims and supersession](docs/authority-claims.md)"), 1)
            self.assertEqual((source / "authority-claims.json").read_bytes(),
                             (docs_stage.repository_root() / "docs/authority-claims.json").read_bytes())
            projection = (source / "authority-claims.md").read_text()
            self.assertIn(f"/blob/{revision}/scripts/authority_claims/check.py", projection)
            self.assertNotRegex(projection, r"\]\([^)]*(?:_spec/|_research/)")
            self.assertIn("<code>_spec/", html.unescape(projection))

    def test_staged_navigation_includes_design_notes_exactly_once(self) -> None:
        """A design note under docs/design/ is staged and reachable through one chapter."""

        with tempfile.TemporaryDirectory() as temporary:
            staged, _, _ = docs_stage.stage_book(Path(temporary) / "book", "a" * 40)

            summary = (staged / "src" / "SUMMARY.md").read_text(encoding="utf-8")
            chapter = "- [Compiled-schedule blob (OCEB)](docs/design/compiled-schedule-blob.md)"
            self.assertEqual(summary.splitlines().count(chapter), 1)
            self.assertEqual(summary.count("(docs/design/compiled-schedule-blob.md)"), 1)
            self.assertTrue((staged / "src" / "docs" / "design" / "compiled-schedule-blob.md").is_file())

    def test_every_staged_chapter_is_a_tracked_document(self) -> None:
        """mdBook silently creates a missing chapter, so a deleted page must leave the summary too."""

        root = docs_stage.repository_root()
        with tempfile.TemporaryDirectory() as temporary:
            staged, _, _ = docs_stage.stage_book(Path(temporary) / "book", "a" * 40)

            summary = (staged / "src" / "SUMMARY.md").read_text(encoding="utf-8")
            chapters = re.findall(r"\]\((docs/[^)]+\.md)\)", summary)
            self.assertTrue(chapters)
            for chapter in chapters:
                with self.subTest(chapter=chapter):
                    self.assertTrue((root / chapter).is_file())
                    self.assertTrue((staged / "src" / chapter).is_file())


def guide_command_mistakes(root: Path) -> list[str]:
    """Compare the shell blocks of the guide's pages with the files that `guide_commands` runs.

    A block with the word `names` after its language holds a value that the site fills in, such as
    the tag of the release, so no test here can run it.
    """

    # Run elsewhere: the first by every job that tests the CLI, the second by
    # .github/scripts/check-quickstart-runs.sh.
    elsewhere = {
        "install": "cargo build --locked -p oce-cli\ntarget/debug/oce --version\n",
        "rust": "cargo run --locked -p oce-api --example quickstart\n",
    }
    folder = "crates/leverage/oce-cli/tests/fixtures/guide"
    pages = {path.stem: path for path in (root / "docs/guide").glob("*.md")}
    files = {path.stem: path for path in (root / folder).glob("*.sh")}
    mistakes = []
    for name in sorted(pages.keys() | files.keys()):
        page, file = f"docs/guide/{name}.md", f"{folder}/{name}.sh"
        blocks = []
        if name in pages:
            blocks = re.findall(r"^```(?:sh|bash|console)\b(?![^\n]*\bnames\b)[^\n]*\n(.*?)^```$", pages[name].read_text(), re.M | re.S)
        shown = "\n".join(blocks)
        if name in elsewhere:
            if shown != elsewhere[name]:
                mistakes.append(f"{page} has other commands than `elsewhere` in {Path(__file__).name}. "
                                "Find out what runs the new ones before you change them there.")
            continue
        run = files[name].read_text() if name in files else ""
        if shown != run:
            diff = difflib.unified_diff(run.splitlines(), shown.splitlines(), file, page, lineterm="")
            mistakes.append(f"{file} runs other commands than {page} shows. A reader copies the page: "
                            f"change {file} to the same commands, and run\n"
                            "cargo nextest run -p oce-cli --test guide_commands\n" + "\n".join(diff))
    return mistakes


class GuidePageTests(unittest.TestCase):
    """Hold the guide's pages, which open-control-docs shows, to this repository."""

    def setUp(self) -> None:
        self.root = docs_stage.repository_root()

    def copy(self, folder: str) -> Path:
        """A copy of what the check reads."""
        root = Path(folder)
        for path in [*self.root.glob("docs/guide/*.md"),
                     *self.root.glob("crates/leverage/oce-cli/tests/fixtures/guide/*.sh")]:
            target = root / path.relative_to(self.root)
            target.parent.mkdir(parents=True, exist_ok=True)
            target.write_bytes(path.read_bytes())
        return root

    def test_the_commands_of_the_pages_are_the_ones_that_a_test_runs(self) -> None:
        self.assertEqual(guide_command_mistakes(self.root), [])

    def test_a_command_that_no_test_runs_is_reported(self) -> None:
        run = "crates/leverage/oce-cli/tests/fixtures/guide/sequence.sh"
        for path, old, new, expected in (
            ("docs/guide/sequence.md", "oce check econ", "oce chek econ", f"change {run}"),
            (run, "oce check econ", "oce chek econ", f"{run} runs other commands than docs/guide/sequence.md"),
            ("docs/guide/design.md", "## Build once", "```sh\noce new\n```\n\n## Build once", "guide/design.sh runs other"),
            ("docs/guide/design.md", "## Build once", "```bash title=\"x\"\noce new\n```\n\n## Build once", "guide/design.sh runs other"),
            ("docs/guide/rust.md", "--example quickstart", "--example other", "docs/guide/rust.md has other commands"),
        ):
            with self.subTest(path=path, new=new), tempfile.TemporaryDirectory() as temporary:
                root = self.copy(temporary)
                self.assertEqual(guide_command_mistakes(root), [])
                text = (root / path).read_text()
                self.assertIn(old, text)
                (root / path).write_text(text.replace(old, new))
                found = guide_command_mistakes(root)
                self.assertEqual(len(found), 1, found)
                self.assertIn(expected, found[0])


NODE_COST_TESTS = "crates/oce-api/tests/cxf_node_cost.rs"
NODE_ROW_PAGE = "docs/host-responsibilities.md"
NODE_ROW_START = "| Nodes of one document's `@graph` "
# Each figure the cost tests hold, and what the row says with it. The figure replaces `{}`.
NODE_ROW_FIGURES = {
    "NODE_BYTES": ("A node is held whole whatever it writes, {} bytes (",
                   "at most (2^15 + 2^16) × {} bytes, "),
    "NODE_ARRAY_PEAK": (" bytes, {}. The bounds of a read below",),
    "BUDGET_READ_CEILING": ("loads, and its read peaks at no more than {} bytes (",),
    "EMPTY_BUDGET_READ_CEILING": ("each refused for its missing `@id`, peaks at no more than {} bytes (",),
    "BARE_NODE_CEILING": ("at most {} bytes a node for `{{}}` (",),
    "BLOCK_NODE_CEILING": ("at most {} bytes a node for `AddParameter` blocks of four nodes (",),
    "ATTRIBUTED_BLOCK_NODE_CEILING": ("at most {} bytes a node with a `unit`, `quantity`, `min` and `max` ",),
    "LOAD_ABOVE_READ_CEILING": ("the facade's load peaks no more than {} bytes above the reader's",),
    "REFUSAL_CEILING": ("A refused document costs the pass and the one diagnostic: at most {} bytes,",),
}


def node_row_mistakes(source: str, page: str) -> list[str]:
    """Where the row on a document's nodes and the figures of its cost tests differ (issue #1471).

    A change of the page alone runs no Rust test, so the two are compared here. Every `u64`
    constant of the tests is a published figure and is written as a plain number.
    """
    rows = [line for line in page.splitlines() if line.startswith(NODE_ROW_START)]
    if len(rows) != 1:
        return [f"{NODE_ROW_PAGE} has {len(rows)} rows that start with {NODE_ROW_START!r}"]
    declared = re.findall(r"^\s*(?:pub\S* )?const (\w+): u64\s*=\s*([^;]+);", source, re.MULTILINE)
    names = [name for name, _ in declared]
    mistakes = [f"{NODE_COST_TESTS} declares {name} {names.count(name)} times"
                for name in NODE_ROW_FIGURES if names.count(name) != 1]
    for name, value in declared:
        if name not in NODE_ROW_FIGURES:
            mistakes.append(f"{name} of {NODE_COST_TESTS} has no place in the row (NODE_ROW_FIGURES)")
        elif not re.fullmatch(r"[0-9][0-9_]*", value):
            mistakes.append(f"{name} of {NODE_COST_TESTS} is not a plain number: {value}")
        else:
            for text in NODE_ROW_FIGURES[name]:
                expected = text.format(f"{int(value):,}")
                if rows[0].count(expected) != 1:
                    mistakes.append(f"{name} is {int(value):,} in {NODE_COST_TESTS}, but the row of "
                                    f"{NODE_ROW_PAGE} does not say once: {expected}")
    return mistakes


class NodeCostRowTests(unittest.TestCase):
    """The row on the nodes of a document publishes the figures that the cost tests hold."""

    def setUp(self) -> None:
        root = docs_stage.repository_root()
        self.source = (root / NODE_COST_TESTS).read_text(encoding="utf-8")
        self.page = (root / NODE_ROW_PAGE).read_text(encoding="utf-8")

    def test_the_row_says_what_the_tests_hold(self) -> None:
        self.assertEqual(node_row_mistakes(self.source, self.page), [])

    def require_agreement(self) -> None:
        """The controls change one side of an agreeing pair; a real difference fails the test above."""
        if node_row_mistakes(self.source, self.page):
            self.skipTest("the row and the tests differ already")

    def test_a_figure_changed_on_one_side_is_reported(self) -> None:
        self.require_agreement()
        for name, texts in NODE_ROW_FIGURES.items():
            declaration = re.search(rf"const {name}: u64 = ([0-9_]+);", self.source)
            value = int(declaration[1])
            raised = self.source.replace(declaration[0], f"const {name}: u64 = {value + 1};")
            with self.subTest(name=name, side="tests"):
                found = node_row_mistakes(raised, self.page)
                self.assertEqual(len(found), len(texts), found)
                self.assertIn(f"{name} is {value + 1:,} in ", found[0])
            for text in texts:
                row = self.page.replace(text.format(f"{value:,}"), text.format(f"{value + 1:,}"))
                with self.subTest(name=name, side="row", text=text):
                    found = node_row_mistakes(self.source, row)
                    self.assertTrue(any(line.startswith(f"{name} is {value:,} in ") for line in found), found)

    def test_a_figure_the_check_cannot_compare_is_reported(self) -> None:
        self.require_agreement()
        declaration = "const REFUSAL_CEILING: u64 = 1_024;"
        self.assertIn(declaration, self.source)
        for source, page, want in (
            (self.source.replace(declaration, ""), self.page, "declares REFUSAL_CEILING 0 times"),
            (self.source.replace(declaration, declaration.replace("1_024", "2 * 512")), self.page,
             "is not a plain number: 2 * 512"),
            (self.source + "const NEW_CEILING: u64 = 1;\n", self.page, "NEW_CEILING of "),
            (self.source, self.page.replace(NODE_ROW_START, "| Nodes "), "has 0 rows"),
        ):
            with self.subTest(want=want):
                found = node_row_mistakes(source, page)
                self.assertEqual(len(found), 1, found)
                self.assertIn(want, found[0])


class VerificationSummaryTests(unittest.TestCase):
    """Narrow sentinels for the strict-bit comparison and PR-coverage summaries."""

    def assert_numeric_boundary(self, text):
        text = " ".join(text.lower().split())
        for fact in ("qualified linux", "unqualified", "21", "1e-12", "strict-bit-evidence.md"):
            self.assertIn(fact, text)

    def assert_ci_boundary(self, text):
        text = " ".join(text.lower().split())
        for fact in ("scoped", "strict-bit", "per-pr", "remainder", "release"):
            self.assertIn(fact, text)

    # Words that make a README sentence an exactness or a frequency claim.
    EXACTNESS_WORDS = ("bit for bit", "bit-for-bit", "bit-identical", "bit-exact", "exact")
    FREQUENCY_WORDS = ("strict-bit", "every pull request", "per pull request", "per-pr",
                       "every engine change")
    # Words that make it a numeric tolerance claim, which needs the evidence page's full boundary.
    NUMERIC_WORDS = ("1e-12", "tolerance", "aligned band")

    def assert_readme_verification_summary(self, text):
        """The README's plain summary links the evidence page and bounds every claim it makes.

        The README states no counts. An exactness or frequency claim must name the qualified
        platform ("Linux") and say where the rest of the comparison runs ("nightly" or "release
        gate"), so "every pull request compares every output bit for bit" cannot pass. A numeric
        tolerance detail must carry the whole qualified/unqualified and per-PR/release boundary, as
        the evidence page's summary does.
        """
        self.assertIn("docs/verification-evidence.md", text)
        normalized = " ".join(text.lower().split())
        if any(word in normalized for word in self.EXACTNESS_WORDS + self.FREQUENCY_WORDS):
            self.assertIn("linux", normalized)
            self.assertTrue("nightly" in normalized or "release gate" in normalized,
                            "an exactness or frequency claim must say where the rest runs")
        if any(word in normalized for word in self.NUMERIC_WORDS):
            self.assert_numeric_boundary(text)
            self.assert_ci_boundary(text)

    def assert_readme_opening_claims(self, opening):
        """Each paragraph or bullet of the opening that claims exactness names Linux and links its evidence."""
        for chunk in re.split(r"\n(?=- )|\n\n", opening):
            normalized = " ".join(chunk.lower().split())
            if any(word in normalized for word in self.EXACTNESS_WORDS):
                self.assertIn("linux", normalized, chunk[:60])
                self.assertTrue("strict-bit-evidence.md" in normalized
                                or "verification-evidence.md" in normalized,
                                "an exactness claim on the first screen must link its evidence")

    def test_public_numeric_and_ci_summaries_distinguish_the_scoped_subset(self):
        root = docs_stage.repository_root()
        text = (root / "README.md").read_text()
        readme = text.split("## How it is verified\n", 1)[1].split("\n## ", 1)[0]
        self.assert_readme_verification_summary(readme)
        self.assert_readme_opening_claims(text.split("\n## ", 1)[0])
        evidence = (root / "docs/verification-evidence.md").read_text()
        summary = evidence.split("## What this adds up to\n", 1)[1]
        self.assert_numeric_boundary(summary)
        self.assert_ci_boundary(summary)
        row = next(line for line in evidence.splitlines() if line.startswith("| Tier-1 per-block"))
        for fact in ("296", "275", "21", "qualified Linux", "unqualified"):
            self.assertIn(fact, row)
        ci = evidence.split("### The CI split, read in the dangerous direction\n", 1)[1].split("\n###", 1)[0]
        self.assert_ci_boundary(ci)
        ci_page = (root / "docs/ci-and-the-gate.md").read_text().split("## Dev-light, release-heavy\n", 1)[1].split("\n##", 1)[0]
        self.assert_ci_boundary(ci_page)

    def test_historical_tolerance_only_and_no_conformance_pr_claims_are_not_accepted(self):
        for stale in (
            (
                "389 are compared bit-exactly and the 21 transcendental, psychrometric, and solar "
                "Real goldens use a documented 1e-12 aligned-tolerance band."
            ),
            "390 oracle comparisons (369 bit-exact, 21 under the documented 1e-12 aligned-tolerance band)",
        ):
            with self.assertRaises(AssertionError):
                self.assert_numeric_boundary(stale)
        with self.assertRaises(AssertionError):
            self.assert_ci_boundary("The oce-api comparison tests run per PR, but oce-conformance/tests/ "
                                    "does not; the complete set runs only on release PRs.")

    def test_readme_summary_cannot_give_a_partial_exactness_claim(self):
        linked = "See [Verification and evidence](docs/verification-evidence.md)."
        self.assert_readme_verification_summary("The traces catch drift, not wrongness. " + linked)
        with self.assertRaises(AssertionError):
            self.assert_readme_verification_summary("The traces catch drift, not wrongness.")
        self.assert_readme_verification_summary(
            "Every engine change runs the determinism subset in four native Linux cells; the full "
            "reference comparison runs nightly. " + linked)
        for partial in (
            "The 21 transcendental Real goldens use a documented 1e-12 aligned-tolerance band. " + linked,
            "The scoped strict-bit subset runs per-PR. " + linked,
            # Two summaries a review accepted before the rule covered exactness and frequency words.
            "Every pull request compares every output bit for bit with the independent reference "
            "results on x86_64 and arm64. " + linked,
            "Every engine change is compared bit for bit with the committed results on x86_64 and "
            "arm64. " + linked,
            "Every engine change is compared bit for bit on Linux x86_64 and aarch64. " + linked,
        ):
            with self.subTest(partial=partial), self.assertRaises(AssertionError):
                self.assert_readme_verification_summary(partial)

    def test_readme_opening_cannot_claim_unscoped_exactness(self):
        bounded = ("- **Deterministic.** Bit-identical outputs across Linux x86_64 and aarch64 "
                   "([strict-bit evidence](docs/strict-bit-evidence.md)).")
        self.assert_readme_opening_claims("# Title\n\nIntro.\n\n" + bounded + "\n- **Other.** No claim.")
        for unbounded in (
            "- **Deterministic.** The same inputs give bit-identical outputs on x86_64 and arm64.",
            "- **Deterministic.** Bit-identical outputs across Linux x86_64 and aarch64.",
        ):
            with self.subTest(unbounded=unbounded), self.assertRaises(AssertionError):
                self.assert_readme_opening_claims("# Title\n\nIntro.\n\n" + unbounded)


class SitePrefixAgreementTests(unittest.TestCase):
    """Exercise agreement between the CLI and staged mdBook configuration."""

    def run_checker(self, site_prefix: str) -> subprocess.CompletedProcess[str]:
        """Run the checker against a minimal staged book."""

        with tempfile.TemporaryDirectory() as temporary:
            stage = Path(temporary)
            output = stage / "book"
            output.mkdir()
            (stage / "book.toml").write_text(
                '[output.html]\nsite-url = "/configured/"\n',
                encoding="utf-8",
            )
            (output / "index.html").write_text(
                '<!doctype html><html><body><h1 id="landing">Landing</h1></body></html>',
                encoding="utf-8",
            )
            return subprocess.run(
                [sys.executable, str(CHECKER), str(output), "--site-prefix", site_prefix],
                check=False,
                capture_output=True,
                text=True,
            )

    def test_disagreement_fails_loudly(self) -> None:
        """A CLI prefix cannot disagree with the configuration used by mdBook."""

        checked = self.run_checker("/supplied/")

        self.assertEqual(checked.returncode, 1, checked.stdout + checked.stderr)
        self.assertIn(
            "--site-prefix '/supplied/' disagrees with",
            checked.stderr,
        )
        self.assertIn("[output.html].site-url '/configured/'", checked.stderr)

    def test_agreement_reaches_link_validation(self) -> None:
        """Matching prefixes permit the generated-document checks to run."""

        checked = self.run_checker("/configured/")

        self.assertEqual(checked.returncode, 0, checked.stdout + checked.stderr)
        self.assertIn(
            "generated link check: PASS (1 HTML files, 0 internal references, 1 anchors)",
            checked.stdout,
        )


class ItemLinkTests(unittest.TestCase):
    """A repository link cited by item name opens at that item's line in the published book."""

    SOURCE = PurePosixPath("docs/product-contract.md")

    def link(self, root: Path, target: str) -> str:
        return docs_stage.repository_link(root, self.SOURCE, target, "a" * 40)

    def test_item_name_becomes_the_line_of_its_one_declaration(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            (root / "src").mkdir()
            (root / "src/lib.rs").write_text("// head\n\npub fn only() {}\n\nfn twice() {}\nmod x {\n    fn twice() {}\n}\n")
            (root / "tool.py").write_text("import os\n\n\ndef run():\n    pass\n")
            (root / "tool.sh").write_text("#!/bin/sh\n\nrun_it() {\n  :\n}\n")
            (root / "note.md").write_text("# note\n")
            base = f"{docs_stage.REPOSITORY_URL}/blob/{'a' * 40}"
            self.assertEqual(self.link(root, "../src/lib.rs#only"), f"{base}/src/lib.rs#L3")
            self.assertEqual(self.link(root, "../tool.py#run"), f"{base}/tool.py#L4")
            self.assertEqual(self.link(root, "../tool.sh#run_it"), f"{base}/tool.sh#L3")
            # Two declarations, none, a line anchor and a non-code target stay as written.
            self.assertEqual(self.link(root, "../src/lib.rs#twice"), f"{base}/src/lib.rs#twice")
            self.assertEqual(self.link(root, "../src/lib.rs#absent"), f"{base}/src/lib.rs#absent")
            self.assertEqual(self.link(root, "../src/lib.rs#L12"), f"{base}/src/lib.rs#L12")
            self.assertEqual(self.link(root, "../note.md#note"), f"{base}/note.md#note")


if __name__ == "__main__":
    unittest.main()
