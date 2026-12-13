#!/usr/bin/env python3
"""Print one CHANGELOG.md section as release notes, or its release title with --title.

    changelog_notes.py --version 0.1.0 [--changelog CHANGELOG.md] [--allow-empty] \
        [--max-chars 120000 --full-url URL]

A section runs from its `## [<name>]` or `## X.Y.Z` heading to the next level-2 heading,
ignoring headings inside fenced code blocks. The heading itself is left out.
The script fails if the section is missing or empty; with --allow-empty (dry
runs), an empty section gives a one-line placeholder instead. Unreleased
entries are fragments in changelog.d/, so a dry run reads a copy that
`scripts/changelog.py assemble --output` wrote.

GitHub refuses release bodies over 125,000 characters. With --max-chars, a
longer section is cut at the last blank line that fits and ends with a link to
the full changelog (--full-url). The result is never longer than --max-chars,
and a code block the cut leaves open is closed. Issue references such as
#23 are left for GitHub to link.
"""

import argparse
import re
import sys
from pathlib import Path

# Engine releases through 0.10.0 have bare version headings. Keep their bytes intact.
HEADING = re.compile(r"^## (?:\[([^\]]+)\]|(\d+\.\d+\.\d+))(?=\s|$)")
FENCE = re.compile(r"^\s*(```|~~~)")
FENCE_RUN = re.compile(r"^\s{0,3}(`{3,}|~{3,})(.*)$")


class NotesError(Exception):
    """The changelog has no usable section for the requested version."""


class EmptySection(NotesError):
    """The section exists but has nothing in it."""


def extract(text, name):
    """Return the named section's body, without its heading."""
    lines = text.splitlines()
    start = None
    in_fence = False
    end = len(lines)
    for i, line in enumerate(lines):
        if FENCE.match(line):
            in_fence = not in_fence
            continue
        if in_fence:
            continue
        if line.startswith("## "):
            if start is not None:
                end = i
                break
            m = HEADING.match(line)
            if m and (m.group(1) or m.group(2)).lower() == name.lower():
                start = i + 1
    if start is None:
        raise NotesError(f"CHANGELOG.md has no '## [{name}]' section")
    body = "\n".join(lines[start:end]).strip("\n")
    if not body.strip():
        raise EmptySection(f"CHANGELOG.md's '## [{name}]' section is empty")
    return body + "\n"


def open_fence(text):
    """The fence that opens a code block text leaves unclosed, or None."""
    opened = None
    for line in text.splitlines():
        m = FENCE_RUN.match(line)
        if not m:
            continue
        run = m.group(1)
        if opened is None:
            opened = run
        elif run[0] == opened[0] and len(run) >= len(opened) and not m.group(2).strip():
            opened = None
    return opened


def cut_at(body, limit):
    """body cut before limit, at a blank line if there is one, else at a line end."""
    for sep in ("\n\n", "\n"):
        cut = body.rfind(sep, 0, limit)
        if cut > 0:
            return body[:cut]
    return body[:limit]


def truncate(body, max_chars, full_url):
    """Cut body to at most max_chars characters, ending with a link to full_url."""
    if len(body) <= max_chars:
        return body
    footer = f"\n_These notes are cut short. The full list is in [CHANGELOG.md]({full_url})._\n"
    limit = max_chars - len(footer)
    while limit > 0:
        kept = cut_at(body, limit).rstrip("\n") + "\n"
        fence = open_fence(kept)
        if fence:
            kept += fence + "\n"
        if len(kept) + len(footer) <= max_chars:
            return kept + footer
        limit -= len(kept) + len(footer) - max_chars
    raise NotesError(f"--max-chars {max_chars} leaves no room for the notes")


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__ and __doc__.splitlines()[0])
    parser.add_argument(
        "--title",
        action="store_true",
        help="print the GitHub release title instead of the body",
    )
    parser.add_argument(
        "--version", required=True, help="release version, for example 0.1.0"
    )
    parser.add_argument("--changelog", default="CHANGELOG.md", type=Path)
    parser.add_argument(
        "--max-chars", type=int, help="cut longer notes to this many characters"
    )
    parser.add_argument(
        "--full-url", help="link to the full changelog, required with --max-chars"
    )
    parser.add_argument(
        "--allow-empty",
        action="store_true",
        help="an empty section gives a placeholder",
    )
    args = parser.parse_args(argv)
    if args.max_chars is not None and not args.full_url:
        parser.error("--max-chars needs --full-url")

    name = args.version.removeprefix("v")
    try:
        try:
            body = extract(args.changelog.read_text(encoding="utf-8"), name)
        except EmptySection:
            if not args.allow_empty:
                raise
            body = f"No changes are listed under {name} yet.\n"
        if args.max_chars is not None:
            body = truncate(body, args.max_chars, args.full_url)
    except (NotesError, OSError) as err:
        print(f"error: {err}", file=sys.stderr)
        return 1
    sys.stdout.write(f"open-control-engine v{name}\n" if args.title else body)
    return 0


if __name__ == "__main__":
    sys.exit(main())
