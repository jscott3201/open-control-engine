#!/usr/bin/env python3
"""Check one prescribed Markdown traceability grammar, not product semantics.

Read-only, standard-library only. Existing evidence is tracked and regular; only
explicitly enumerated contract/transition evidence may be untracked before commit.
No rendering, generation, blessing, compilation or external URL fetch is performed.
"""

from __future__ import annotations

import argparse
import ast
from collections import Counter
from dataclasses import dataclass
import posixpath
from pathlib import Path
import re
import stat
import subprocess
import sys
from urllib.parse import urlsplit


DOCUMENT = "docs/product-contract.md"
PENDING = frozenset((DOCUMENT, "scripts/product_contract/check.py",
                      "scripts/product_contract/test_check.py",
                       "crates/oce-api/tests/frame_assertions.rs",
                       "crates/oce-api/src/admission.rs",
                       "crates/oce-api/src/tests/reload_tests.rs",
                       "crates/oce-api/tests/cxf_admission.rs",
                       "docs/complete-frame-contract.md",
                         "crates/oce-api/tests/frame_refusals.rs",
                         "crates/oce-api/tests/frame_purity.rs",
                         "crates/oce-api/src/observations.rs",
                        "crates/oce-api/src/frame.rs",
                        "crates/oce-api/src/frame_tests.rs",
                        "crates/oce-api/tests/prepare_frame_preservation.rs",
                        "crates/oce-api/src/frame_commit_tests.rs",
                        "crates/oce-api/tests/execute_frame.rs",
                        "crates/oce-api/tests/execute_frame_preservation.rs",
                        "crates/oce-api/tests/frame_observations.rs",
                         "crates/oce-api/src/shared_transition_tests.rs",
                         "crates/oce-api/src/compatibility.rs",
                         "crates/oce-api/src/compatibility_tests.rs",
                          "crates/oce-api/tests/compatibility.rs",
                           "docs/strict-bit-evidence.md",
                           "docs/state-compatibility.md",
                           "crates/oce-api/src/tests/state_manifest_refusal_tests.rs",
                            "crates/oce-api/tests/state_contract.rs",
                            "docs/replay-record.md", "crates/oce-api/src/replay.rs",
                            "crates/oce-api/tests/replay.rs", "crates/oce-api/tests/replay_codec.rs",
                             "crates/oce-api/src/replay_capture_tests.rs",
                             "crates/oce-api/tests/release_fallback.rs"))
POINTERS = ("README.md", "AGENTS.md", "TESTING.md", "docs/architecture.md",
            "docs/host-responsibilities.md", "docs/README.md")
HEADER = "| ID | Status | Actor | Owner | Requirement | Limitation | Grounding | Evidence |"
SEPARATOR = "| --- | --- | --- | --- | --- | --- | --- | --- |"
STATUSES = ("CURRENT", "HOST-OBLIGATION", "FUTURE")
LINK = re.compile(r"\[([^\[\]\n]+)\]\(([^()\s]+)\)")
IDENTIFIER = re.compile(r"\bPC-[0-9]+\b")
OBLIGATION = re.compile(r"\bmust\b", re.IGNORECASE)
ASSIGNMENT = re.compile(r"M[0-9]{2}-PR[0-9]{2}")
# A source-file fragment names one item; a line number is refused because it moves with any edit
# above it (issue #846). Line-number spellings stay recognised only to refuse them by name.
LINE_ANCHOR = re.compile(r"L[0-9]+(?:-L[0-9]+)?")
ITEM_ANCHOR = re.compile(r"[A-Za-z_][A-Za-z0-9_]*")
RETIRED_METHODS = ("tick", "tick_with", "set_input", "simulate", "step_realtime", "outputs",
                   "set_realtime_epoch_unix_nanos", "realtime_epoch_unix_nanos")
RETIRED_TYPES = ("Outputs", "InputSource", "CollectSpec", "SimSpec", "SimMetrics", "StepReport",
                 "OutputTrace")
RETIRED_VARIANTS = ("RealtimeEpochUnset", "RealtimeInstantUnrepresentable")
FACADE_CONTROLS = "scripts/facade_contract/check.py"
FRAME_EVIDENCE = frozenset((
    ("test_reintroduced_symbol_cannot_pass_by_compiling", "scripts/facade_contract/test_check.py"),
    ("incomplete_reference_inputs_refuse_in_both_cadences", "crates/oce-conformance/tests/driver.rs"),
    ("a_missing_determinant_refuses_and_never_reuses_a_prior_value",
     "crates/oce-api/tests/frame_purity.rs"),
))


class ContractError(ValueError):
    """A deterministic traceability refusal, not a semantic product verdict."""


def require(condition: bool, detail: str) -> None:
    if not condition:
        raise ContractError(detail)


def git(root: Path, *args: str) -> bytes:
    result = subprocess.run(["git", *args], cwd=root, stdout=subprocess.PIPE,
                            stderr=subprocess.PIPE, check=False)
    require(result.returncode == 0, "repository: read-only Git query failed")
    return result.stdout


def local_path(source: str, destination: str) -> str:
    """Resolve the deliberately narrow repository-relative path spelling."""
    require(bool(destination) and not destination.startswith("/")
            and re.fullmatch(r"[A-Za-z0-9_./-]+", destination) is not None,
            "target: unsafe path")
    path = posixpath.normpath(posixpath.join(posixpath.dirname(source), destination))
    require(path != ".." and not path.startswith("../"), "target: escaping path")
    return path


class Repository:
    """Filesystem and clone-visibility checks; no graph completeness assumption."""

    def __init__(self, root: Path):
        self.root = root
        self.tracked = set(git(root, "ls-files", "-z", "--cached").decode().split("\0"))
        self.pending = set(git(root, "ls-files", "-z", "--others", "--exclude-standard",
                               "--", *sorted(PENDING)).decode().split("\0")) & PENDING
        self.cache: dict[str, str] = {}

    def read(self, path: str) -> str:
        if path in self.cache:
            return self.cache[path]
        require(path in self.tracked or path in self.pending,
                f"target: not clone-visible: {path}")
        ignored = subprocess.run(["git", "check-ignore", "--no-index", "--quiet", "--", path],
                                 cwd=self.root, stdout=subprocess.PIPE, stderr=subprocess.PIPE)
        require(ignored.returncode == 1, f"target: ignored or unverifiable: {path}")
        current = self.root
        parts = Path(path).parts
        for index, part in enumerate(parts):
            current = current / part
            try:
                mode = current.lstat().st_mode
            except OSError as error:
                raise ContractError(f"target: missing: {path}") from error
            require(not stat.S_ISLNK(mode), f"target: symlink: {path}")
            require(stat.S_ISREG(mode) if index == len(parts) - 1 else stat.S_ISDIR(mode),
                    f"target: not regular: {path}")
        try:
            text = current.read_bytes().decode("utf-8")
        except (OSError, UnicodeError) as error:
            raise ContractError(f"target: unreadable UTF-8: {path}") from error
        self.cache[path] = text
        return text


def headings(text: str) -> dict[str, str]:
    """ATX heading slugs for the cited documentation, not a Markdown engine."""
    found: dict[str, str] = {}
    counts: Counter[str] = Counter()
    lines = text.splitlines()
    starts = [(index, re.sub(r"^#{1,6} +", "", line)) for index, line in enumerate(lines)
              if re.match(r"^#{1,6} +", line)]
    for position, (start, title) in enumerate(starts):
        slug = re.sub(r"[^\w\- ]", "", title.lower()).replace(" ", "-")
        suffix = counts[slug]
        counts[slug] += 1
        anchor = slug if not suffix else f"{slug}-{suffix}"
        end = starts[position + 1][0] if position + 1 < len(starts) else len(lines)
        found[anchor] = "\n".join(lines[start + 1:end]).strip()
    return found


def link_target(repository: Repository, source: str, destination: str) -> tuple[str, str, str]:
    """Validate local link paths and fragments, returning the selected source text."""
    parsed = urlsplit(destination)
    require(not parsed.scheme and not parsed.netloc and not parsed.query,
            "target: local evidence required")
    require(destination.count("#") <= 1 and not destination.endswith("#"),
            "target: malformed fragment")
    path = local_path(source, parsed.path) if parsed.path else source
    text = repository.read(path)
    fragment = parsed.fragment
    selected = text
    if fragment:
        if path.endswith(".md"):
            anchors = headings(text)
            require(fragment in anchors, f"target: missing heading: {path}#{fragment}")
            selected = anchors[fragment]
        else:
            selected = item_declaration(path, text, fragment)
    return path, fragment, selected


def item_declarations(path: str, text: str, name: str) -> list[int]:
    """Return the 1-based lines declaring `name` in one source file, by the file's own syntax.

    Lexical for Rust and shell, `ast` for Python; a narrow locator, not a compiler. Rust counts
    fn, struct, enum, union, trait, mod, type, const, static and macro_rules items (never impl
    blocks, which repeat); Python counts every def and class plus module-level assignments; shell
    counts function definitions and top-level variable assignments.
    """
    escaped = re.escape(name)
    if path.endswith(".rs"):
        pattern = (rf"(?m)^[ \t]*(?:pub(?:\([^()\n]*\))?[ \t]+)?"
                   rf"(?:(?:const|async|unsafe|extern[ \t]+\"[^\"\n]*\")[ \t]+)*"
                   rf"(?:fn|struct|enum|union|trait|mod|type|const|static(?:[ \t]+mut)?)[ \t]+"
                   rf"{escaped}\b|^[ \t]*macro_rules![ \t]*{escaped}\b")
    elif path.endswith(".sh"):
        pattern = (rf"(?m)^(?:function[ \t]+)?{escaped}[ \t]*\(\)[ \t]*\{{?[ \t]*$|"
                   rf"^(?:readonly[ \t]+|export[ \t]+|declare(?:[ \t]+-[A-Za-z]+)*[ \t]+)?"
                   rf"{escaped}=")
    elif path.endswith(".py"):
        try:
            tree = ast.parse(text)
        except SyntaxError as error:
            raise ContractError(f"target: invalid Python source: {path}") from error
        found = [node.lineno for node in ast.walk(tree)
                 if isinstance(node, (ast.FunctionDef, ast.AsyncFunctionDef, ast.ClassDef))
                 and node.name == name]
        for node in tree.body:
            targets = (node.targets if isinstance(node, ast.Assign)
                       else [node.target] if isinstance(node, ast.AnnAssign) else [])
            found += [node.lineno for target in targets
                      if isinstance(target, ast.Name) and target.id == name]
        return sorted(found)
    else:
        raise ContractError(f"target: item anchors unsupported for this file type: {path}#{name}")
    return [text.count("\n", 0, match.start()) + 1 for match in re.finditer(pattern, text)]


def item_declaration(path: str, text: str, fragment: str) -> str:
    """Resolve a source fragment to exactly one named declaration; fail closed otherwise."""
    require(LINE_ANCHOR.fullmatch(fragment) is None,
            f"target: line anchor refused, cite the item by name: {path}#{fragment}")
    require(ITEM_ANCHOR.fullmatch(fragment) is not None,
            f"target: expected item anchor: {path}#{fragment}")
    lines = item_declarations(path, text, fragment)
    require(bool(lines), f"target: anchor not found: {path}#{fragment}")
    require(len(lines) == 1,
            f"target: ambiguous anchor, {len(lines)} declarations: {path}#{fragment}")
    return text.splitlines()[lines[0] - 1]


def link_list(value: str) -> list[tuple[str, str]]:
    pieces = value.split("; ")
    matches = [LINK.fullmatch(piece) for piece in pieces]
    if any(match is None for match in matches):
        raise ContractError("table: expected link list")
    return [(match[1], match[2]) for match in matches if match is not None]


def test_locator(repository: Repository, name: str, destination: str) -> None:
    """Check a test link names one active test declaration; execution/relevance stay separate.

    The fragment is the test's own name, so an edit elsewhere in the file leaves the citation
    valid while a rename, deletion or move to another file refuses it (issue #846).
    """
    require(re.fullmatch(r"[a-z][a-z0-9_]+", name) is not None, "evidence: invalid test name")
    require(urlsplit(destination).fragment == name,
            f"evidence: test anchor must be the test name: {name} at {destination}")
    # Resolves the anchor to exactly one declaration of that name, or refuses.
    path, _, _ = link_target(repository, DOCUMENT, destination)
    text = repository.read(path)
    if path.endswith(".rs"):
        # Intentionally lexical and narrow: current cited tests use this exact form.
        active = rf"(?m)^\s*#\[test\]\s*\n\s*fn {re.escape(name)}\(\)"
        require(len(re.findall(active, text)) == 1,
                f"evidence: unique test declaration required: {path}#{name}")
    elif path.endswith(".py"):
        require(len(re.findall(rf"(?m)^\s*def {re.escape(name)}\(self\)(?: -> None)?:", text)) == 1,
                f"evidence: unique test declaration required: {path}#{name}")
        tests = [node for node in ast.walk(ast.parse(text)) if isinstance(node, ast.FunctionDef)
                 and node.name == name and name.startswith("test_") and not node.decorator_list]
        require(len(tests) == 1, f"evidence: unique test declaration required: {path}#{name}")
    else:
        raise ContractError(f"evidence: unsupported test source: {path}")


@dataclass(frozen=True)
class Requirement:
    identifier: str
    status: str
    actor: str
    owner: str
    statement: str
    limitation: str
    grounding: str
    evidence: str


def parse_document(text: str) -> tuple[str, str, list[Requirement]]:
    """Read the sole requirement table; refuse unsupported hiding/expansion syntax."""
    require("\r" not in text and "\t" not in text and text.endswith("\n"),
            "grammar: expected LF text with final newline")
    require(not any(token in text for token in ("<", ">", "&", "\\", "{{", "}}", "```", "~~~")),
            "grammar: unsupported markup")
    plain = LINK.sub("", text)
    require("[" not in plain and "]" not in plain, "grammar: unsupported link spelling")
    revisions = re.findall(r"(?m)^Document revision: ([1-9][0-9]*)$", text)
    hashes = re.findall(r"(?m)^Grounding SHA: ([0-9a-f]{40})$", text)
    require(len(revisions) == len(hashes) == 1, "metadata: revision and grounding SHA required once")
    lines = text.splitlines()
    require(lines.count("## Requirements") == 1 and lines.count(HEADER) == 1,
            "table: one Requirements table required")
    start = lines.index(HEADER)
    require(lines[start - 2:start] == ["## Requirements", ""] and
            lines[start + 1:start + 2] == [SEPARATOR], "table: header or separator")
    rows: list[Requirement] = []
    end = start + 2
    while end < len(lines) and lines[end].startswith("|"):
        cells = lines[end].split("|")
        require(len(cells) == 10 and cells[0] == cells[-1] == "", "table: eight cells required")
        values = [cell.strip() for cell in cells[1:-1]]
        require(all(re.search(r"[A-Za-z0-9]", cell) for cell in values), "table: empty field")
        row = Requirement(*values)
        require(re.fullmatch(r"PC-[0-9]{3}", row.identifier) is not None, "table: invalid ID")
        require(row.status in STATUSES, f"table: unknown status: {row.identifier}")
        require(re.fullmatch(r"[A-Za-z][A-Za-z -]*", row.actor) is not None and
                re.fullmatch(r"[A-Za-z][A-Za-z -]*", row.owner) is not None,
                f"table: actor and owner required: {row.identifier}")
        require(row.statement.startswith("MUST ") and len(OBLIGATION.findall(row.statement)) == 1,
                f"table: one obligation required: {row.identifier}")
        unformatted_row = re.sub(r"[`*_]", "", lines[end])
        require(len(OBLIGATION.findall(unformatted_row)) == 1,
                "table: obligation outside Requirement cell")
        require(IDENTIFIER.findall(lines[end]) == [row.identifier], "table: orphan ID in row")
        rows.append(row)
        end += 1
    require(bool(rows), "table: empty requirements")
    ids = [row.identifier for row in rows]
    require(len(ids) == len(set(ids)), "table: duplicate ID")
    require(ids == [f"PC-{index:03}" for index in range(1, len(ids) + 1)],
            "table: omitted or unordered ID")
    outside = "\n".join(lines[:start] + lines[end:])
    # Formatting cannot hide an outside-table keyword by splitting its letters.
    unformatted = re.sub(r"[`*_]", "", outside)
    require(not OBLIGATION.search(unformatted), "table: obligation outside Requirement cell")
    outside_ids = IDENTIFIER.findall(outside)
    require(all(identifier in ids for identifier in outside_ids), "table: orphan ID")
    require({"CURRENT", "HOST-OBLIGATION"} <= set(row.status for row in rows),
            "table: current and host statuses required")
    owner_section = text.split("## Authority and owners\n", 1)
    require(len(owner_section) == 2, "table: owner delegation required")
    owner_text = owner_section[1].split("\n## ", 1)[0]
    owners = re.findall(r"(?m)^\| ([A-Za-z][A-Za-z -]*) \| .+ \|$", owner_text)
    owners = [owner for owner in owners if owner != "Owner role"]
    require(bool(owners) and len(owners) == len(set(owners)), "table: unique owner delegation required")
    require(all(row.owner in owners for row in rows), "table: undelegated owner")
    require("## Change record" in lines, "metadata: change record required")
    record = headings(text).get("change-record", "")
    require(re.search(rf"(?m)^- Revision {revisions[0]}, [0-9]{{4}}-[0-9]{{2}}-[0-9]{{2}}: .+", record)
            is not None, "metadata: current revision change record required")
    return revisions[0], hashes[0], rows


def validate(repository: Repository) -> str:
    """Return a deterministic report after structural traceability validation."""
    text = repository.read(DOCUMENT)
    revision, grounding, rows = parse_document(text)
    for match in LINK.finditer(text):
        parsed = urlsplit(match[2])
        if parsed.scheme:
            require(parsed.scheme == "https" and bool(parsed.netloc), "target: unsupported external URL")
        else:
            link_target(repository, DOCUMENT, match[2])
    future_headings = headings(text)
    assignments: set[str] = set()
    for row in rows:
        for _, destination in link_list(row.grounding):
            link_target(repository, DOCUMENT, destination)
        if row.evidence.startswith("test "):
            require(row.status != "FUTURE", "evidence: future outcome assignment required")
            for name, destination in link_list(row.evidence[5:]):
                test_locator(repository, name, destination)
        elif row.evidence.startswith("future "):
            require(row.status == "FUTURE", "evidence: current obligations require tests")
            links = link_list(row.evidence[7:])
            require(len(links) == 1 and ASSIGNMENT.fullmatch(links[0][0]) is not None,
                    "evidence: one named future assignment required")
            name, destination = links[0]
            require(destination.startswith("#"), "evidence: future outcome must be in this document")
            _, fragment, outcome = link_target(repository, DOCUMENT, destination)
            require(fragment in future_headings and outcome.startswith(f"{name}: "),
                    "evidence: missing future description")
            require(len(outcome[len(name) + 2:].split()) >= 12,
                    "evidence: missing future description")
            assignments.add(name)
        else:
            raise ContractError(f"evidence: test or future assignment required: {row.identifier}")
    outcomes = re.findall(r"(?m)^(M[0-9]{2}-PR[0-9]{2}): ", text)
    require(len(outcomes) == len(set(outcomes)) and set(outcomes) == assignments,
            "evidence: duplicate or orphan future outcome")
    validate_frame_boundary(repository, revision, rows)
    validate_release_boundary(rows)
    for source in POINTERS:
        pointer_text = repository.read(source)
        destinations = [match[2] for match in LINK.finditer(pointer_text)]
        expected = posixpath.relpath(DOCUMENT, posixpath.dirname(source) or ".")
        require(expected in destinations, f"pointer: missing product contract in {source}")
        link_target(repository, source, expected)
        if source == "README.md":
            validate_readme_facade(pointer_text)
    counts = Counter(row.status for row in rows)
    status_lines = "\n".join(f"{status}: {counts[status]}" for status in STATUSES)
    return (f"product contract: OK\nDocument revision: {revision}\nGrounding SHA: {grounding}\n"
            f"Requirements: {len(rows)}\n{status_lines}\nFuture outcomes: {len(assignments)}\n"
            f"Integration pointers: {len(POINTERS)}\n"
            "Scope: traceability only; semantics and host compliance are not proven.\n")


def validate_frame_boundary(repository: Repository, revision: str, rows: list[Requirement]) -> None:
    """Bounded contraction sentinels, not a compiler or proof of behavioral test relevance."""
    require(revision == "30", "frame-only: document revision must be 30")
    contraction = next((row for row in rows if row.identifier == "PC-035"), None)
    require(contraction is not None and contraction.status == "CURRENT",
            "frame-only: contraction is current")
    assert contraction is not None
    require(contraction.evidence.startswith("test "), "frame-only: contraction evidence")
    evidence = [(name, local_path(DOCUMENT, urlsplit(destination).path))
                for name, destination in link_list(contraction.evidence[5:])]
    require(len(evidence) == len(FRAME_EVIDENCE) and set(evidence) == FRAME_EVIDENCE,
            "frame-only: contraction evidence requires absence, driver refusal and purity controls")
    # Every retired name keeps a negative compiler control; the controls themselves prove absence.
    controls = repository.read(FACADE_CONTROLS)
    for symbol in RETIRED_METHODS + RETIRED_TYPES + RETIRED_VARIANTS:
        require(f'"{symbol}"' in controls, f"frame-only: retired name lacks a compiler control: {symbol}")
    for row in rows:
        if row.status != "FUTURE":
            statement = re.sub(r"[`*_]", "", row.statement).casefold()
            require(not any(claim in statement for claim in (
                "retain sparse input staging", "hold a bound input's current connector value",
                "attempt store write-back")), f"frame-only: retired current claim: {row.identifier}")


def validate_release_boundary(rows: list[Requirement]) -> None:
    """Keep PC-040's promotion bounded to retained refusal evidence, not new support."""
    release = next((row for row in rows if row.identifier == "PC-040"), None)
    require(release is not None and release.status == "CURRENT", "release: fail-closed policy is current")
    assert release is not None
    evidence = {(name, local_path(DOCUMENT, urlsplit(destination).path))
                for name, destination in link_list(release.evidence[5:])}
    require(evidence == {
        ("cross_candidate_envelopes_refuse_before_decode_or_engine_mutation", "crates/oce-api/tests/release_fallback.rs"),
        ("absent_or_unauthenticated_envelopes_never_reach_the_decoder", "crates/oce-api/tests/release_fallback.rs"),
        ("rollback_handoff_retains_prior_qualified_identity_and_opaque_state_outside_oce", "crates/oce-api/tests/release_fallback.rs"),
    }, "release: host refusal, unauthenticated-envelope and external-rollback evidence required")
    require(all(text in release.limitation for text in (
        "No N-1 support, migration, release, publication or downstream qualification",
        "Producer absence is not decoder refusal", "rollback stays external",
    )), "release: no-N-1 and host-owned limitations required")


def validate_readme_facade(text: str) -> None:
    """Reject known obsolete current-claim bullets, not historical API mentions.

    These are narrow lexical sentinels over public guidance, not a semantic proof
    or a ban on spelling removed names in migration/history accounts.
    """
    methods = "|".join(name for name in RETIRED_METHODS if name != "outputs")
    types = "|".join(RETIRED_TYPES)
    for block in re.findall(r"```rust\n(.*?)```", text, re.DOTALL):
        require(re.search(rf"(?:\.|::)\s*(?:{methods})\s*\(|\b(?:{types})\b|"
                          r"\b(?:engine\s*\.|Engine\s*::)\s*outputs\s*\(", block) is None,
                "facade: retired execution in README Rust example")
    for bullet in re.findall(r"(?m)^- .+(?:\n[ \t]+.+)*", text):
        normalized = " ".join(re.sub(r"[`*]", "", bullet).split()).casefold()
        require(not normalized.startswith("- two stable loader signatures are placeholders."),
                "facade: callable removed loaders in README.md")
        require(not normalized.startswith("- assertion events are warning-only today. "
                                          "although assertlevel::error is public for surface stability"),
                "facade: removed assertion severity advertised as public in README.md")


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.parse_args()
    try:
        report = validate(Repository(Path(__file__).resolve().parents[2]))
    except (ContractError, OSError, UnicodeError, ValueError) as error:
        print(f"product contract: FAIL: {error}", file=sys.stderr)
        return 1
    print(report, end="")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
