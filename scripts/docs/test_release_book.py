"""Exercise the event policy, failure propagation and staged destination checks."""

import json
import os
import re
import subprocess
import tempfile
import unittest
from pathlib import Path

import check_staged
import stage

SCRIPT = Path(__file__).with_name("release-book.sh").resolve()


class ReleaseBook(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)
        binary = self.root / "target/mdbook-bin/mdbook"
        binary.parent.mkdir(parents=True)
        binary.write_text(
            '#!/bin/sh\necho "render $*" >> calls\n'
            'if [ "$FAIL" = warning ]; then echo WARN >&2; fi\n'
            '[ "$FAIL" != render ]\n'
        )
        binary.chmod(0o755)
        (self.root / "target/docs-book").mkdir()
        (self.root / "stubs").write_text("""
git() { echo revision; }
record() { echo "$*" >> calls; [[ "$*" != "$FAIL" ]]; }
bash() { record "$@"; }
python3() { record "$@"; }
""")

    def invoke(self, mode, event, ref, base="", failure="", sha="revision"):
        calls = self.root / "calls"
        calls.write_text("")
        result = subprocess.run(
            ["bash", str(SCRIPT), mode],
            cwd=self.root,
            check=False,
            capture_output=True,
            env=dict(
                os.environ,
                GITHUB_EVENT_NAME=event,
                GITHUB_REF=ref,
                GITHUB_BASE_REF=base,
                GITHUB_SHA=sha,
                FAIL=failure,
                BASH_ENV=str(self.root / "stubs"),
            ),
        )
        return result.returncode, calls.read_text().splitlines()

    def test_event_matrix_and_required_commands(self):
        main = "refs/heads/main"
        dev = "refs/heads/development"
        commands = [
            "scripts/docs/install-mdbook.sh target/mdbook-bin",
            "scripts/authority_claims/check.py --check",
            "scripts/docs/test_authority_literals.py --mdbook target/mdbook-bin/mdbook",
            "scripts/docs/check_integrity.py --output target/docs-book --revision revision",
            "render build target/docs-book",
            "scripts/docs/check_staged.py target/docs-book --rendered",
            "scripts/docs/check_links.py target/docs-book/book --site-prefix /open-control-engine/",
        ]
        for event, ref, base, expected in (
            ("pull_request", "refs/pull/1/merge", "main", commands),
            ("push", main, "", commands),
            ("workflow_dispatch", main, "", commands),
            ("schedule", dev, "", commands),
            ("workflow_dispatch", dev, "", commands),
            ("workflow_dispatch", "refs/heads/ci/some-branch", "", commands),
        ):
            with self.subTest(event=event, ref=ref):
                self.assertEqual(
                    self.invoke("release", event, ref, base), (0, expected)
                )
                status, calls = self.invoke("pages", event, ref, base)
                publish = event in ("push", "workflow_dispatch") and ref == main
                self.assertEqual(status == 0, publish)
                self.assertEqual(calls, commands if publish else [])
        for event in ("other", ""):
            status, calls = self.invoke("release", event, main)
            self.assertNotEqual(status, 0)
            self.assertEqual(calls, [])
        # The checkout is the commit of the event, except on a schedule, which names a branch.
        for mode, event, ref in (
            ("release", "pull_request", "refs/pull/1/merge"),
            ("release", "push", main),
            ("release", "workflow_dispatch", dev),
            ("pages", "push", main),
            ("pages", "workflow_dispatch", main),
        ):
            with self.subTest(mode=mode, event=event, checkout="another commit"):
                status, calls = self.invoke(mode, event, ref, "main", sha="wrong")
                self.assertNotEqual(status, 0)
                self.assertEqual(calls, [])
        self.assertEqual(
            self.invoke("release", "schedule", dev, sha="wrong"), (0, commands)
        )
        for command in [*commands, "warning"]:
            with self.subTest(failure=command):
                failure = "render" if command.startswith("render ") else command
                status, calls = self.invoke(
                    "release", "schedule", dev, failure=failure
                )
                self.assertNotEqual(status, 0)
                self.assertEqual(
                    calls[-1], commands[4] if failure == "warning" else command
                )

    def test_staged_links_and_required_artifact(self):
        book, _, _ = stage.stage_book(self.root / "stage", "a" * 40)
        page = book / "src/quickstart.md"
        original = page.read_text()
        page.write_text(
            original + "\n## Use `code`\n\n[Jump](#use-code) `[example](absent.md)` "
            "`` `x` [example](absent.md) ``\n"
            "## Read [the `code`](docs/architecture.md)\n\n[Jump](#read-the-code)\n"
            "[Proof](docs/design/restored-clock.md#independent-proof-for-the-implementation-1051)\n"
            r"\{{#include missing.rs}}"
            "\n"
        )
        check_staged.check(book)
        for example in (
            "{{#include missing.rs}}",
            "`{{#playground file}}`",
            "```\n{{#rustdoc_include file}}\n```",
        ):
            page.write_text(original + "\n" + example)
            with self.assertRaisesRegex(ValueError, "active mdBook helper"):
                check_staged.check(book)
        for href, reason in (
            ("absent.md", "missing target"),
            ("#absent", "missing anchor"),
            ("docs/architecture.md#absent", "missing anchor"),
            ("../escape", "escapes"),
        ):
            page.write_text(
                original + f'\n`id="absent"` [**broken** `link`]({href}) `example`\n'
            )
            with self.assertRaisesRegex(ValueError, reason):
                check_staged.check(book)
        page.write_text(original)
        with self.assertRaisesRegex(ValueError, "missing or empty rendered page"):
            check_staged.check(book, rendered=True)
        output = book / "book"
        routes = set(check_staged.chapters(book / "src").values())
        for name in [*routes, "print.html", "404.html", "toc.html"]:
            destination = output / name
            destination.parent.mkdir(parents=True, exist_ok=True)
            destination.write_text("<main></main>")
        (output / "index.html").write_text(
            'window.path_to_searchindex_js = "searchindex-abcd.js";'
        )
        with self.assertRaisesRegex(ValueError, "missing or empty search index"):
            check_staged.check(book, rendered=True)
        index = output / "searchindex-abcd.js"
        index.write_text("index")
        with self.assertRaisesRegex(ValueError, "invalid search index wrapper"):
            check_staged.check(book, rendered=True)

        def write_index(paths: set[str]) -> None:
            urls = [name + "#title" for name in sorted(paths)]
            docs = {str(i): {"title": "Engine's guide"} for i in range(len(urls))}
            data = {"doc_urls": urls, "index": {"documentStore": {"docs": docs}}}
            payload = json.dumps(data).replace("'", "\\'")
            index.write_text(
                f"window.search = Object.assign(window.search, JSON.parse('{payload}'));"
            )

        historical = [
            "docs/design/commissioning.html",
            "docs/design/pulse-event-inputs.html",
            "docs/design/vectors.html",
        ]
        searchable = routes - set(historical)
        write_index(searchable - {"docs/architecture.html"})
        with self.assertRaisesRegex(ValueError, "missing .*docs/architecture.html"):
            check_staged.check(book, rendered=True)
        # Each note left out of search must stay out: indexing any one of them fails.
        for note in historical:
            write_index(searchable | {note})
            with self.assertRaisesRegex(ValueError, re.escape(f"unexpected {[note]}")):
                check_staged.check(book, rendered=True)
        write_index(searchable)
        check_staged.check(book, rendered=True)
        # Left out of search, still rendered for navigation and print.
        for note in historical:
            (output / note).unlink()
            with self.assertRaisesRegex(
                ValueError, "missing or empty rendered page: " + note
            ):
                check_staged.check(book, rendered=True)
            (output / note).write_text("<main></main>")
        (output / "untrusted").symlink_to(page)
        with self.assertRaisesRegex(ValueError, "symlink in book artifact"):
            check_staged.check(book, rendered=True)


if __name__ == "__main__":
    unittest.main()
