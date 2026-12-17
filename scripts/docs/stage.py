#!/usr/bin/env python3
"""Stage the documentation corpus without modifying source-file contents.

Version-controlled files and pending, non-ignored additions under ``docs/`` are
copied into an owned, disposable build tree. Including pending additions lets
the pre-commit documentation gate exercise a new chapter before Git records it.
Repository-relative links are rewritten only in those staged copies so source
and test paths resolve to the exact repository revision being built.
"""

from __future__ import annotations

import argparse
import importlib.util
import posixpath
import re
import shutil
import subprocess
import sys
from pathlib import Path, PurePosixPath
from urllib.parse import quote, urlsplit


def _load_product_contract_checker():
    """Load the product-contract checker under its own name; several `check` modules exist."""

    path = Path(__file__).resolve().parents[1] / "product_contract" / "check.py"
    spec = importlib.util.spec_from_file_location("product_contract_check", path)
    if spec is None or spec.loader is None:
        raise ImportError(f"Cannot load product contract checker from {path}")
    module = importlib.util.module_from_spec(spec)
    sys.modules[spec.name] = (
        module  # dataclasses and lru_cache resolve the module by name
    )
    spec.loader.exec_module(module)
    return module


PRODUCT_CONTRACT = _load_product_contract_checker()

STAGE_MARKER = ".open-control-docs-stage"
STAGE_MARKER_CONTENT = "owned disposable docs staging tree\n"
REPOSITORY_URL = "https://github.com/jscott3201/open-control-engine"
LINK = re.compile(
    r"(?P<prefix>!?\[[^\]\n]*\]\()"
    r"(?P<destination>[^)\s]+)"
    r"(?P<suffix>(?:\s+[^)]*)?\))"
)


def repository_root() -> Path:
    """Return the repository root derived from this script's tracked path."""

    return Path(__file__).resolve().parents[2]


def git_output(root: Path, *arguments: str) -> bytes:
    """Run a read-only Git query and return its stdout."""

    result = subprocess.run(
        ["git", *arguments],
        cwd=root,
        check=True,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
    )
    return result.stdout


def resolve_revision(root: Path, requested: str | None) -> str:
    """Resolve and validate the exact revision used for repository links."""

    revision = requested or git_output(root, "rev-parse", "HEAD").decode().strip()
    if re.fullmatch(r"[0-9a-f]{40}", revision) is None:
        raise ValueError(f"repository revision must be a full lowercase SHA, got {revision!r}")
    return revision


def prepare_stage(root: Path, requested: Path) -> Path:
    """Create an owned staging directory without risking source deletion."""

    if requested.is_symlink():
        raise ValueError(f"staging destination must not be a symlink: {requested}")

    stage = requested.resolve()
    docs = (root / "docs").resolve()
    target_root = (root / "target").resolve()
    if stage == root or (root in stage.parents and target_root not in stage.parents):
        raise ValueError(f"refusing unsafe staging destination: {stage}")
    if stage == docs or docs in stage.parents:
        raise ValueError(f"staging destination must stay outside docs/: {stage}")

    if stage.exists():
        marker = stage / STAGE_MARKER
        if not marker.is_file() or marker.read_text(encoding="utf-8") != STAGE_MARKER_CONTENT:
            raise ValueError(f"refusing to replace unowned staging directory: {stage}")
        shutil.rmtree(stage)

    stage.mkdir(parents=True)
    (stage / STAGE_MARKER).write_text(STAGE_MARKER_CONTENT, encoding="utf-8")
    return stage


def documentation_paths(root: Path) -> list[PurePosixPath]:
    """Return every tracked or pending non-ignored docs path deterministically."""

    raw_paths = git_output(
        root,
        "ls-files",
        "-z",
        "--cached",
        "--others",
        "--exclude-standard",
        "--",
        "docs",
    ).split(b"\0")
    paths = [PurePosixPath(raw.decode("utf-8")) for raw in raw_paths if raw]
    paths.sort(key=str)
    if not paths:
        raise ValueError("the documentation corpus is empty")
    for path in paths:
        if path.parts[0] != "docs" or ".." in path.parts:
            raise ValueError(f"unsafe documentation path: {path}")
        source = root.joinpath(*path.parts)
        if source.is_symlink() or not source.is_file():
            raise ValueError(f"documentation source must be a regular file: {path}")
    return paths


def repository_link(root: Path, source: PurePosixPath, target: str, revision: str) -> str:
    """Rewrite a staged ``../`` link to an exact GitHub blob URL."""

    parsed = urlsplit(target)
    if parsed.scheme or parsed.netloc or not parsed.path.startswith("../"):
        return target

    normalized = posixpath.normpath(posixpath.join(str(source.parent), parsed.path))
    if normalized == ".." or normalized.startswith("../"):
        raise ValueError(f"link escapes the repository from {source}: {target}")

    repository_path = PurePosixPath(normalized)
    local_target = root.joinpath(*repository_path.parts)
    if not local_target.exists():
        raise ValueError(f"repository link from {source} does not exist: {target}")

    rewritten = f"{REPOSITORY_URL}/blob/{revision}/{quote(str(repository_path), safe='/')}"
    if parsed.query:
        rewritten += f"?{parsed.query}"
    if parsed.fragment:
        rewritten += f"#{item_line_fragment(local_target, parsed.fragment)}"
    return rewritten


def item_line_fragment(local_target: Path, fragment: str) -> str:
    """Return ``L<n>`` for an item name that names one declaration, else the fragment.

    GitHub ignores a fragment that is not a line number, so a link cited by item name would
    open at the top of the file. The blob URL is revision-pinned, so the line cannot drift.
    The declaration rules are the product-contract checker's, not restated here.
    """

    if (local_target.suffix not in (".rs", ".py", ".sh") or not local_target.is_file()
            or PRODUCT_CONTRACT.ITEM_ANCHOR.fullmatch(fragment) is None):
        return fragment
    text = local_target.read_text(encoding="utf-8")
    lines = PRODUCT_CONTRACT.item_declarations(local_target.name, text, fragment)
    return f"L{lines[0]}" if len(lines) == 1 else fragment


def rewrite_staged_links(
    root: Path, staged_path: Path, source: PurePosixPath, revision: str
) -> None:
    """Resolve repository links and the documentation map in the mdBook copy."""

    original = staged_path.read_bytes().decode("utf-8")

    def replace(match: re.Match[str]) -> str:
        destination = repository_link(
            root, source, match.group("destination"), revision
        )
        # mdBook publishes docs/README.md as docs/index.html but rewrites
        # ordinary links to README.html, including in the print edition.
        if source.parent == PurePosixPath("docs"):
            destination = re.sub(
                r"^(?:\./)?README\.md(?=[?#]|$)", "index.html", destination
            )
        return f"{match.group('prefix')}{destination}{match.group('suffix')}"

    rewritten = LINK.sub(replace, original)
    staged_path.write_bytes(rewritten.encode("utf-8"))


def extract_quickstart(root: Path) -> str:
    """Extract the first Rust fence from the guarded repository README."""

    readme = (root / "README.md").read_text(encoding="utf-8")
    opening = "```rust\n"
    start = readme.find(opening)
    if start < 0:
        raise ValueError("README.md has no ```rust Quickstart fence")
    start += len(opening)
    end = readme.find("```", start)
    if end < 0:
        raise ValueError("README.md Quickstart fence is unterminated")
    return readme[start:end]


def write_generated_chapters(stage: Path, quickstart: str) -> None:
    """Write adapter-owned landing, Quickstart, and navigation chapters."""

    source = stage / "src"
    source.mkdir(parents=True, exist_ok=True)
    shutil.copyfile(repository_root() / "site" / "index.md", source / "index.md")

    quickstart_page = (
        "# Embed the engine\n\n"
        "This is the repository Quickstart, extracted mechanically from the first Rust block in "
        "`README.md`. That block is byte-compared with the compiled "
        "`crates/oce-api/examples/quickstart.rs` example.\n\n"
        "> Before connecting real equipment, read [Host responsibilities]"
        "(docs/host-responsibilities.md). The host owns sample quality, missing-data, timing, "
        "fault, and safe-state policy.\n\n"
        "```rust\n"
        f"{quickstart}"
        "```\n\n"
        "Continue with [Architecture](docs/architecture.md) and "
        "[CDL coverage](docs/cdl-coverage.md).\n"
    )
    (source / "quickstart.md").write_text(quickstart_page, encoding="utf-8")

    summary = """# Summary

[Open Control Engine](index.md)
[Embed the engine](quickstart.md)

# Reference

- [Documentation map](docs/README.md)
- [Status and roadmap](docs/status-and-roadmap.md)
- [Product contract](docs/product-contract.md)
- [Complete-frame contract](docs/complete-frame-contract.md)
- [State continuation and portability](docs/state-compatibility.md)
- [Compiled-schedule blob](docs/compiled-schedule-blob.md)
- [Canonical replay record](docs/replay-record.md)
- [Authority claims and supersession](docs/authority-claims.md)
- [Versioned facade contracts](docs/facade-contracts.md)
- [Architecture](docs/architecture.md)
- [Execution profile](docs/execution-profile.md)
- [Verification and evidence](docs/verification-evidence.md)
- [Pinned strict-bit signal evidence](docs/strict-bit-evidence.md)
- [CDL coverage](docs/cdl-coverage.md)
- [CXF round trip](docs/cxf-round-trip.md)
- [CXF composite subset](docs/cxf-composite-subset.md)
- [Host responsibilities](docs/host-responsibilities.md)
- [CI and the gate](docs/ci-and-the-gate.md)
- [Benchmarks](docs/benchmarks.md)

# Design notes

- [Names of vector and matrix port elements](docs/design/port-names.md)
- [Compiled-schedule blob (OCEB)](docs/design/compiled-schedule-blob.md)
- [Authoring layer (M2)](docs/design/authoring-layer.md)
- [The `oce check` load report](docs/design/check.md)
- [Historical replay API](docs/design/replay.md)
- [Commissioning verifier (OBC §12)](docs/design/commissioning.md)
- [The funnel on window-relative time](docs/design/funnel-window-time.md)
- [Structural diff (oce-diff)](docs/design/diff.md)
- [Canonical content id](docs/design/content-id.md)
- [Importer (oce-author)](docs/design/importer.md)
- [Authoring conditional instances and block-port bounds](docs/design/conditional-instances.md)
- [Vocabulary v1](docs/design/vocabulary.md)
- [Vectors, the verify replayer and receipts](docs/design/vectors.md)
- [Conformance kit for external CXF emitters](docs/design/conformance-kit.md)
- [Bounding a vector run's work](docs/design/vector-work-budget.md)
- [Load each vector document once](docs/design/vector-document-reuse.md)
- [Unit spellings](docs/design/unit-spellings.md)
- [Reset timing at the event](docs/design/reset-timing.md)
- [Event inputs fed by one-frame pulses](docs/design/pulse-event-inputs.md)
- [Relations between two ports of one composite](docs/design/same-composite-relations.md)
- [`SampleTrigger` before `t = 0`](docs/design/sample-trigger-negative-start.md)
- [`Stage` stores its settled state](docs/design/stage-settled-state.md)
- [`Stage` continuation at a restored clock](docs/design/restored-clock.md)
- [`Stage` frame clock admission](docs/design/stage-clock-policy.md)
- [One tolerant expiry rule for the dwell-time classes](docs/design/dwell-expiry-tolerance.md)
- [Periodic sample boundaries](docs/design/periodic-sample-index.md)
- [Run-time warning codes and instance paths](docs/design/runtime-warnings.md)
- [The registry index and `oce fetch`](docs/design/registry-index.md)
- [When a block produces a non-finite Real](docs/design/internal-nonfinite.md)
"""
    (source / "SUMMARY.md").write_text(summary, encoding="utf-8")


def stage_book(output: Path, requested_revision: str | None) -> tuple[Path, int, str]:
    """Create the complete disposable mdBook input tree."""

    root = repository_root()
    revision = resolve_revision(root, requested_revision)
    stage = prepare_stage(root, output)
    source_root = stage / "src"
    source_root.mkdir()

    paths = documentation_paths(root)
    for source_path in paths:
        source = root.joinpath(*source_path.parts)
        destination = source_root.joinpath(*source_path.parts)
        destination.parent.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(source, destination)
        if destination.suffix == ".md":
            rewrite_staged_links(root, destination, source_path, revision)

    shutil.copyfile(root / "site" / "book.toml", stage / "book.toml")
    shutil.copyfile(root / "site" / "custom.css", stage / "custom.css")
    write_generated_chapters(stage, extract_quickstart(root))
    (stage / "source-revision.txt").write_text(f"{revision}\n", encoding="utf-8")

    if any(path.name == ".DS_Store" for path in stage.rglob("*")):
        raise ValueError("ignored .DS_Store debris reached the staging tree")
    return stage, len(paths), revision


def main() -> int:
    """CLI entry point."""

    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--output", required=True, type=Path, help="owned disposable book root")
    parser.add_argument("--revision", help="full Git revision for repository-only links")
    arguments = parser.parse_args()

    try:
        stage, count, revision = stage_book(arguments.output, arguments.revision)
    except (OSError, subprocess.CalledProcessError, UnicodeError, ValueError) as error:
        print(f"docs staging: FAIL: {error}", file=sys.stderr)
        return 1

    print(f"docs staging: PASS ({count} corpus files, revision {revision}, output {stage})")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
