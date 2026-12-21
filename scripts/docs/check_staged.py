"""Check navigation and local destinations in the staged documentation corpus."""

import json
import re
import sys
from pathlib import Path

from check_links import PageParser, agreed_site_prefix, normalized_target

# This source check covers the corpus's ATX headings and inline links. Preview
# checks the parsed, rendered DOM; release also checks mdBook's actual IDs.
CODE = re.compile(r"(?<!`)(`+)(?!`)((?:(?!\n\s*\n).)*?)(?<!`)\1(?!`)", re.DOTALL)
HEADING_INLINE = re.compile(CODE.pattern + r"|\[([^\]]+)\]\([^)]+\)")


def heading_text(title: str) -> str:
    """Keep code and link labels, never a link's destination, in heading IDs."""
    return HEADING_INLINE.sub(lambda match: match[2] or match[3], title)


def chapters(root: Path) -> dict[str, str]:
    """Map published sources (not drafts) to their legacy output names."""
    summary = (root / "SUMMARY.md").read_text()
    paths = re.findall(r"\]\(([^)]+)\)", summary)
    if paths[:2] != ["index.md", "quickstart.md"] or len(set(paths)) != len(paths):
        raise ValueError("missing introductions or duplicate chapter in SUMMARY.md")
    routes = {}
    for path in paths:
        if not path.endswith(".md") or normalized_target("SUMMARY.md", path, "/") != (
            path,
            "",
        ):
            raise ValueError(f"invalid chapter: {path}")
        routes[path] = re.sub(r"/README\.html$", "/index.html", path[:-3] + ".html")
    if len(set(routes.values())) != len(routes):
        raise ValueError("duplicate output route")
    return routes


def check_search(path: Path, published: set[str]) -> None:
    """Check the pinned renderer's actual search documents without running JS."""
    script = path.read_text().strip()
    prefix = "window.search = Object.assign(window.search, JSON.parse('"
    suffix = "'));"
    if not script.startswith(prefix) or not script.endswith(suffix):
        raise ValueError("invalid search index wrapper")
    # Undo the single-quoted JS string's escaping before parsing the JSON.
    payload = script[len(prefix) : -len(suffix)]
    data = json.loads(payload.replace("\\'", "'").replace("\\\\", "\\"))
    urls = data["doc_urls"]
    docs = data["index"]["documentStore"]["docs"]
    if not isinstance(urls, list) or set(docs) != {str(i) for i in range(len(urls))}:
        raise ValueError("search documents do not match URLs")
    indexed = {url.partition("#")[0] for url in urls}
    # Independent of book.toml: even a valid but overly broad exclusion must fail.
    excluded = {
        "docs/design/commissioning.html",
        "docs/design/pulse-event-inputs.html",
        "docs/design/vectors.html",
    }
    if not excluded <= published or indexed != published - excluded:
        raise ValueError(
            f"search coverage: missing {sorted(published - excluded - indexed)}, "
            f"unexpected {sorted(indexed - (published - excluded))}, "
            f"unpublished exclusions {sorted(excluded - published)}"
        )
    print(f"Legacy search: {len(indexed)} chapters, {len(urls)} sections")


def check(book: Path, rendered: bool = False) -> None:
    root = book / "src"
    prefix = agreed_site_prefix(root, "/open-control-engine/")
    routes = chapters(root)
    anchors: dict[str, set[str]] = {}
    links = []
    for path in routes:
        text = (root / path).read_text()
        # Helpers run before Markdown, even in inline and fenced code.
        if re.search(r"(?<!\\)\{\{\s*#", text):
            raise ValueError(f"{path}: active mdBook helper")
        if path == "index.md":
            # This adapter-owned introduction is the only authored HTML page.
            parser = PageParser(path)
            parser.feed(text)
            parser.close()
            anchors[path] = set(parser.identifiers)
            links.extend((path, ref.value) for ref in parser.references)
            continue
        # The staged corpus uses ATX headings, fenced examples, inline links
        # and a hand-authored HTML introduction. Astro checks the parsed DOM.
        text = re.sub(
            r"^(`{3,}|~{3,})[^\n]*\n.*?^\1\s*$",
            "",
            text,
            flags=re.MULTILINE | re.DOTALL,
        )
        ids = set()
        for title in re.findall(r"^#{1,6} +(.+)$", text, re.MULTILINE):
            slug = re.sub(r"[^a-z0-9_ -]", "", heading_text(title).lower()).replace(
                " ", "-"
            )
            key = slug
            suffix = 0
            while key in ids:
                suffix += 1
                key = f"{slug}-{suffix}"
            ids.add(key)
        anchors[path] = ids
        # Code contributes to heading text, but its examples are not links.
        # Match whole delimiter runs so a single backtick can appear inside ``…``.
        text = CODE.sub(" ", text)
        for match in re.finditer(
            r"""\]\(\s*<?([^\s)>]+)|(?:href|src)=["']([^"']+)|^\[[^\]]+\]:\s*(\S+)""",
            text,
            re.MULTILINE,
        ):
            links.append((path, next(value for value in match.groups() if value)))
    if not links or not anchors.get("docs/authority-claims.md"):
        raise ValueError("missing navigation or authority chapter")
    aliases = {route: source for source, route in routes.items()}
    for path, href in links:
        resolved = normalized_target(path, href, prefix)
        if resolved is None:
            continue
        target, fragment = resolved
        target = aliases.get(target, target)
        if target in anchors:
            if fragment and fragment not in anchors[target]:
                raise ValueError(f"{path}: missing anchor: {href}")
        elif target.endswith((".md", ".html")) or not (root / target).is_file():
            raise ValueError(f"{path}: missing target: {href}")
    if rendered:
        output = book / "book"
        expected = [*routes.values(), "print.html", "404.html", "toc.html"]
        for name in expected:
            page = output / name
            if page.is_symlink() or not page.is_file() or not page.stat().st_size:
                raise ValueError(f"missing or empty rendered page: {name}")
        # mdBook loads this asset via JavaScript, not a src/href attribute.
        indexes = re.findall(
            r'window\.path_to_searchindex_js = "(searchindex-[0-9a-f]+\.js)";',
            (output / "index.html").read_text(),
        )
        if (
            len(indexes) != 1
            or not (output / indexes[0]).is_file()
            or not (output / indexes[0]).stat().st_size
        ):
            raise ValueError("missing or empty search index")
        if output.is_symlink() or any(path.is_symlink() for path in output.rglob("*")):
            raise ValueError("symlink in book artifact")
        check_search(output / indexes[0], set(routes.values()))
    print(f"Staged navigation: {len(routes)} chapters, {len(links)} references checked")


if __name__ == "__main__":
    if len(sys.argv) != 2 and sys.argv[2:] != ["--rendered"]:
        raise SystemExit("usage: check_staged.py BOOK [--rendered]")
    check(Path(sys.argv[1]), len(sys.argv) == 3)
