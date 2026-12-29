#!/usr/bin/env python3
"""Write the pages that forward every address of the old book to the documentation site.

    python3 scripts/docs/forward_book.py --site https://docs.example/ --output target/forwarding

``site/old-book.json`` holds the addresses of the last book, that of the release it names, and where
each of them leads below the address given with ``--site``. The list is fixed: a later release does not
change it. The files that others may link to, such as the drawings, are written as the release has them,
because they stay at their old address.

Nothing calls this for a publication yet. open-control-docs checks the pages against the built site.
"""

from __future__ import annotations

import argparse
import hashlib
import html
import json
import re
import subprocess
import sys
from pathlib import Path, PurePosixPath
from urllib.parse import urlsplit

ROOT = Path(__file__).resolve().parents[2]
LIST = ROOT / "site/old-book.json"
MAX_LIST_BYTES = 100_000
MAX_ENTRIES = 1_000
MAX_FILE_BYTES = 1_000_000
MAX_SITE_LENGTH = 200
MAX_PATH_LENGTH = 200

COMMIT = re.compile(r"[0-9a-f]{40}")
DIGEST = re.compile(r"[0-9a-f]{64}")
# Letters, digits and - _ . between slashes. No part starts with a dot, so none is . or .. either.
PATH = re.compile(r"[A-Za-z0-9_-][A-Za-z0-9_.-]*(?:/[A-Za-z0-9_-][A-Za-z0-9_.-]*)*")
SITE_PATH = re.compile(r"/(?:[A-Za-z0-9_-][A-Za-z0-9_.-]*/)*")
# A browser reads a last part that starts with a digit as an IP address, and xn-- as an encoded name. It
# refuses many of both, and then nothing forwards. So neither is a host here, apart from the loopback.
LABEL = r"(?!xn--)[a-z0-9](?:[a-z0-9-]*[a-z0-9])?"
HOST = re.compile(rf"(?:(?:{LABEL}\.)*(?=[a-z]){LABEL}|127\.0\.0\.1)(?::(?P<port>[1-9][0-9]{{0,4}}))?")
MAX_PORT = 65_535
LOOPBACK = {"127.0.0.1", "localhost"}

# With scripts, the reader also gets to the heading. What stands behind # goes into the address through
# the browser's own URL parser and nowhere into the page. The refresh does not know the heading. It stands
# in <noscript>, so that a browser never has two navigations to choose from.
PAGE = """<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<title>The documentation has moved</title>
<meta name="viewport" content="width=device-width, initial-scale=1">
<meta name="color-scheme" content="light dark">
<link rel="canonical" href="{target}">
<script>
const target = new URL(document.querySelector('link[rel=canonical]').href);
target.hash = location.hash;
location.replace(target);
</script>
<noscript><meta http-equiv="refresh" content="0; url={target}"></noscript>
</head>
<body>
<h1>The documentation has moved</h1>
<p>This page is now at <a href="{target}">{target}</a>.</p>
</body>
</html>
"""


def require(condition: object, message: str) -> None:
    """Refuse with a message that names what is wrong."""

    if not condition:
        raise ValueError(message)


def site_address(value: str) -> str:
    """Check the address of the new site, which every page gets."""

    require(len(value) <= MAX_SITE_LENGTH, f"--site has more than {MAX_SITE_LENGTH} characters")
    parts = urlsplit(value)
    host = HOST.fullmatch(parts.netloc)
    require(
        host and int(host["port"] or 1) <= MAX_PORT,
        f"--site {value!r} has to name a host in small letters, and a port only up to {MAX_PORT}",
    )
    local = parts.netloc.split(":")[0] in LOOPBACK
    require(
        parts.scheme == "https" or (parts.scheme == "http" and local),
        f"--site {value!r} has to start with https://",
    )
    require(
        SITE_PATH.fullmatch(parts.path) and value == f"{parts.scheme}://{parts.netloc}{parts.path}",
        f"--site {value!r} has to end in / and to have only letters, digits and - _ . in its path",
    )
    return value


def without_duplicates(pairs: list[tuple[str, object]]) -> dict[str, object]:
    """Refuse a field that is there twice, of which JSON would take the last one."""

    result = dict(pairs)
    require(len(result) == len(pairs), "site/old-book.json has a field twice")
    return result


def read_list(path: Path) -> tuple[str, dict[str, str], dict[str, str]]:
    """Read the release, the pages with their new places, and the files with their digests."""

    with path.open("rb") as stream:
        data = stream.read(MAX_LIST_BYTES + 1)
    require(len(data) <= MAX_LIST_BYTES, f"{path.name} has more than {MAX_LIST_BYTES} bytes")
    try:
        book = json.loads(data, object_pairs_hook=without_duplicates)
    except RecursionError:
        raise ValueError(f"{path.name} is nested too deeply") from None
    require(
        isinstance(book, dict) and set(book) == {"release", "pages", "files"},
        f"{path.name} needs exactly the fields release, pages and files",
    )
    release, pages, files = book["release"], book["pages"], book["files"]
    require(isinstance(release, str) and COMMIT.fullmatch(release), "release has to be a full commit")
    for name, entries in (("pages", pages), ("files", files)):
        require(isinstance(entries, dict), f"{name} has to be an object")
        require(len(entries) <= MAX_ENTRIES, f"{name} has more than {MAX_ENTRIES} entries")
        for old, value in entries.items():
            require(
                len(old) <= MAX_PATH_LENGTH and PATH.fullmatch(old),
                f"{name}: {old!r} is no path below the old book of at most {MAX_PATH_LENGTH} characters",
            )
            require(isinstance(value, str), f"{name}: {old!r} needs a text")
            require(old.endswith(".html") == (name == "pages"), f"{name}: {old!r} is of the other kind")
    for required in ("index.html", "404.html"):
        require(required in pages, f"pages needs {required}")
    for old, new in pages.items():
        require(PATH.fullmatch(new.removesuffix("/")), f"pages: {old!r} leads to {new!r}, which is no path")
    for old, digest in files.items():
        require(DIGEST.fullmatch(digest), f"files: {old!r} needs a SHA-256 digest")
    listed = {*pages, *files}
    for path in sorted(listed):
        parent = next((str(folder) for folder in PurePosixPath(path).parents if str(folder) in listed), None)
        require(parent is None, f"{path!r} would stand in {parent!r}, which is a file of the list too")
    return release, pages, files


def released_file(root: Path, release: str, path: str, digest: str) -> bytes:
    """Read a file as the release has it, and compare it with the recorded one."""

    def git(*arguments: str) -> bytes:
        return subprocess.run(["git", *arguments], cwd=root, check=True, capture_output=True).stdout

    name = f"{release}:{path}"
    try:
        size = int(git("cat-file", "-s", name))
        require(size <= MAX_FILE_BYTES, f"{path} has {size} bytes, more than {MAX_FILE_BYTES}")
        content = git("cat-file", "blob", name)
    except subprocess.CalledProcessError:
        raise ValueError(
            f"this checkout has no {path} of the release. Fetch it with: git fetch --depth=1 origin {release}"
        ) from None
    require(hashlib.sha256(content).hexdigest() == digest, f"{path} is not the file that the book had")
    return content


def write_pages(site: str, output: Path, root: Path = ROOT, source: Path = LIST) -> tuple[int, int]:
    """Write everything into a new folder, and nothing if one entry is wrong."""

    site = site_address(site)
    release, pages, files = read_list(source)
    contents = {old: PAGE.format(target=html.escape(site + new)).encode() for old, new in pages.items()}
    contents |= {path: released_file(root, release, path, digest) for path, digest in files.items()}
    require(
        not output.is_symlink() and (not output.exists() or output.is_dir() and not any(output.iterdir())),
        f"{output} is not empty. Name a new folder",
    )
    for path, content in contents.items():
        destination = output / path
        destination.parent.mkdir(parents=True, exist_ok=True)
        destination.write_bytes(content)
    return len(pages), len(files)


def main() -> int:
    """CLI entry point."""

    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--site", required=True, help="address of the new site, with / at its end")
    parser.add_argument("--output", required=True, type=Path, help="a folder that is new or empty")
    arguments = parser.parse_args()
    try:
        pages, files = write_pages(arguments.site, arguments.output)
    except (OSError, ValueError) as error:
        print(f"forwarding pages: FAIL: {error}", file=sys.stderr)
        return 1
    print(f"forwarding pages: {pages} pages and {files} files in {arguments.output}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
