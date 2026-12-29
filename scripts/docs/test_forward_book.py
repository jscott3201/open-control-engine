"""Exercise the forwarding pages of the old book: what they say, and every refusal.

test_check_links.py imports this class, so the documentation checks of each pull request run it.
"""

import contextlib
import hashlib
import io
import json
import subprocess
import tempfile
import unittest
from pathlib import Path
from unittest import mock

import forward_book

SITE = "https://docs.example/open-control-docs/"
DRAWING = b"<svg/>\n"

# The whole page, as it was reviewed. open-control-docs compares each page with a copy of its own, in
# tests/forwarding.mjs, so a change here needs the same change there.
REVIEWED_PAGE = """<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<title>The documentation has moved</title>
<meta name="viewport" content="width=device-width, initial-scale=1">
<meta name="color-scheme" content="light dark">
<link rel="canonical" href="ADDRESS">
<script>
const target = new URL(document.querySelector('link[rel=canonical]').href);
target.hash = location.hash;
location.replace(target);
</script>
<noscript><meta http-equiv="refresh" content="0; url=ADDRESS"></noscript>
</head>
<body>
<h1>The documentation has moved</h1>
<p>This page is now at <a href="ADDRESS">ADDRESS</a>.</p>
</body>
</html>
"""


class ForwardingPages(unittest.TestCase):
    """Write the pages of a small book whose release is a commit made here."""

    def setUp(self) -> None:
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.root = Path(temporary.name) / "engine"
        self.output = Path(temporary.name) / "pages"
        (self.root / "docs").mkdir(parents=True)
        (self.root / "docs/drawing.svg").write_bytes(DRAWING)
        self.git("init", "--quiet")
        self.git("add", ".")
        self.git("-c", "user.name=t", "-c", "user.email=t@t.example", "-c", "commit.gpgsign=false",
                 "-c", "core.hooksPath=/dev/null", "commit", "--quiet", "-m", "release")
        self.book = {
            "release": self.git("rev-parse", "HEAD"),
            "pages": {"index.html": "engine/", "404.html": "404.html", "docs/a.html": "engine/docs/a.html"},
            "files": {"docs/drawing.svg": hashlib.sha256(DRAWING).hexdigest()},
        }

    def git(self, *arguments: str) -> str:
        return subprocess.run(["git", *arguments], cwd=self.root, check=True, capture_output=True, text=True).stdout.strip()

    def write(self, site: str = SITE, text: str | None = None) -> tuple[int, int]:
        source = self.root / "old-book.json"
        source.write_text(json.dumps(self.book) if text is None else text)
        return forward_book.write_pages(site, self.output, self.root, source)

    def refused(self, reason: str, **arguments: str) -> None:
        with self.assertRaisesRegex(ValueError, reason):
            self.write(**arguments)
        self.assertFalse(self.output.exists(), "a refused list must write nothing")

    def test_each_page_is_the_reviewed_one_with_its_new_address(self) -> None:
        self.assertEqual(self.write(), (3, 1))
        written = {path.relative_to(self.output).as_posix() for path in self.output.rglob("*") if path.is_file()}
        self.assertEqual(written, {*self.book["pages"], *self.book["files"]})
        for old, new in self.book["pages"].items():
            with self.subTest(old=old):
                self.assertEqual((self.output / old).read_text(), REVIEWED_PAGE.replace("ADDRESS", SITE + new))

    def test_a_file_stays_as_the_release_had_it(self) -> None:
        (self.root / "docs/drawing.svg").write_text("a later release")
        self.write()
        self.assertEqual((self.output / "docs/drawing.svg").read_bytes(), DRAWING)

    def test_a_file_that_the_release_does_not_have_as_recorded_is_refused(self) -> None:
        self.book["files"]["docs/drawing.svg"] = "0" * 64
        self.refused("docs/drawing.svg is not the file that the book had")
        self.book["files"] = {"docs/other.svg": "0" * 64}
        self.refused("no docs/other.svg of the release. Fetch it with: git fetch")
        self.book["files"] = {"docs/drawing.svg": hashlib.sha256(DRAWING).hexdigest()}
        with mock.patch.object(forward_book, "MAX_FILE_BYTES", len(DRAWING) - 1):
            self.refused("more than 6")
        self.book["release"] = "f" * 40
        self.refused("Fetch it with: git fetch --depth=1 origin f{40}")

    def test_a_wrong_site_address_is_refused(self) -> None:
        for site in (
            "", "docs.example/", "http://docs.example/", "javascript:alert(1)/", "//docs.example/",
            "https://docs.example", "https://docs.example/a", "https:///", "https://user@docs.example/",
            "https://docs.example/?a=/", "https://docs.example/#/", "https://docs.example/a//",
            "https://docs.example/../", 'https://docs.example/"><script>/', "https://docs.example/ /",
            "https://docs.example/\n/", " https://docs.example/", "https://docs.example\\@other.example/",
            "http://localhost.docs.example/", "https://docs.example/" + "a" * 200 + "/",
            # A browser refuses these too, so a page with one would forward nobody.
            "https://docs.example:99999/", "https://docs.example:65536/", "https://docs.example:0/",
            "https://docs.example:/", "https://a..b/", "https://.docs.example/", "https://docs.example./",
            "https://docs.-example/", "https://docs-.example/", "https://docs.1/", "https://256.1.1.1/",
            "https://docs.0x1/", "https://xn--a/", "https://docs.xn--a.example/",
        ):
            with self.subTest(site=site):
                self.refused("--site", site=site)
        for number, site in enumerate((
            "http://127.0.0.1:4321/open-control-docs/", "http://localhost:4321/", "https://docs.example:65535/",
            "https://a-b.3d.docs.example/open-control-docs/",
        )):
            with self.subTest(site=site):
                self.output = self.output.with_name(f"accepted-{number}")
                self.write(site=site)

    def test_a_wrong_list_is_refused(self) -> None:
        good = json.dumps(self.book)
        for changed, reason in (
            ({"release": "v0.14.0"}, "full commit"),
            ({"release": 1}, "full commit"),
            ({"pages": []}, "has to be an object"),
            ({"pages": {"index.html": "engine/"}}, "needs 404.html"),
            ({"pages": {**self.book["pages"], "../x.html": "engine/"}}, "no path below the old book"),
            ({"pages": {**self.book["pages"], "/x.html": "engine/"}}, "no path below the old book"),
            ({"pages": {**self.book["pages"], "a/.x.html": "engine/"}}, "no path below the old book"),
            ({"pages": {**self.book["pages"], "x.svg": "engine/"}}, "of the other kind"),
            ({"pages": {**self.book["pages"], "a" * 300 + ".html": "engine/"}}, "at most 200 characters"),
            # Every other entry could be written, and the folder of the last one is a file.
            ({"pages": {**self.book["pages"], "index.html/b.html": "engine/"}}, "would stand in 'index.html'"),
            ({"pages": {**self.book["pages"], "docs/drawing.svg/a/b.html": "engine/"}}, "would stand in 'docs/drawing.svg'"),
            ({"pages": {**self.book["pages"], "x.html": '"><script>'}}, "which is no path"),
            ({"pages": {**self.book["pages"], "x.html": "//other.example/"}}, "which is no path"),
            ({"pages": {**self.book["pages"], "x.html": "engine//"}}, "which is no path"),
            ({"pages": {**self.book["pages"], "x.html": None}}, "needs a text"),
            ({"files": {"docs/x.html": "0" * 64}}, "of the other kind"),
            ({"files": {"docs/x.svg": "0"}}, "SHA-256"),
            ({"files": {f"docs/{i}.svg": "0" * 64 for i in range(1_001)}}, "more than 1000 entries"),
            ({"more": {}}, "exactly the fields"),
        ):
            with self.subTest(changed=changed if len(str(changed)) < 200 else reason):
                self.refused(reason, text=json.dumps({**self.book, **changed}))
        self.refused("a field twice", text=good.replace('"index.html"', '"404.html"', 1))
        # How deep the parser goes, and so which of its two refusals comes first, depends on the Python version.
        self.refused("nested too deeply|Expecting value", text="[" * 90_000)
        self.refused("nested too deeply|exactly the fields", text="[" * 45_000 + "]" * 45_000)
        self.refused("more than 100000 bytes", text=good + " " * 100_000)
        self.refused("Expecting", text=good[:-1])

    def test_nothing_is_written_over(self) -> None:
        self.output.mkdir()
        (self.output / "kept").write_text("kept")
        with self.assertRaisesRegex(ValueError, "is not empty"):
            self.write()
        self.assertEqual([path.name for path in self.output.iterdir()], ["kept"])
        link = self.output.with_name("link")
        link.symlink_to(self.output.with_name("elsewhere"))
        self.output = link
        with self.assertRaisesRegex(ValueError, "is not empty"):
            self.write()

    def test_the_command_needs_an_address_and_reports_a_refusal(self) -> None:
        errors = io.StringIO()
        with contextlib.redirect_stderr(errors):
            with mock.patch("sys.argv", ["forward_book.py", "--output", str(self.output)]):
                with self.assertRaises(SystemExit):
                    forward_book.main()
            with mock.patch("sys.argv", ["forward_book.py", "--site", "x", "--output", str(self.output)]):
                self.assertEqual(forward_book.main(), 1)
        self.assertIn("the following arguments are required: --site", errors.getvalue())
        self.assertIn("forwarding pages: FAIL: --site 'x'", errors.getvalue())

    def test_the_recorded_book_is_a_list_that_the_command_takes(self) -> None:
        _, pages, files = forward_book.read_list(forward_book.LIST)
        self.assertEqual((len(pages), len(files)), (53, 16))


if __name__ == "__main__":
    unittest.main()
