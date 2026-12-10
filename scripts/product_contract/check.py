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
from functools import lru_cache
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
RUST_RAW = re.compile(r"r(#*)\"")
RUST_SPECIAL = re.compile(r"[/\"'r]")
SHELL_SPECIAL = re.compile(r"[\n\\#'\"<$]")
# Only these here-document words are parsed; any other word after `<<` blanks to the end of file.
SHELL_HEREDOC = re.compile(r"<<(-?)[ \t]*(['\"]?)([A-Za-z_][A-Za-z0-9_]*)\2(?=[\s;|&)<>]|$)")
RUST_MACRO = re.compile(r"macro_rules\s*!\s*(?:r#)?[A-Za-z_][A-Za-z0-9_]*\s*([{(\[])")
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


@lru_cache(maxsize=1024)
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


def _blank(chars: list[str], start: int, end: int) -> None:
    """Replace a span with spaces, keeping newlines so line numbers survive."""
    for index in range(start, min(end, len(chars))):
        if chars[index] != "\n":
            chars[index] = " "


def _close_bracket(text: str, start: int) -> int:
    """Index of the bracket matching the opener at `start`, or the text's length if unclosed."""
    pairs = {"{": "}", "(": ")", "[": "]"}
    stack = [pairs[text[start]]]
    index = start + 1
    while index < len(text) and stack:
        if text[index] in pairs:
            stack.append(pairs[text[index]])
        elif text[index] == stack[-1]:
            stack.pop()
            if not stack:
                return index
        index += 1
    return len(text)


@lru_cache(maxsize=256)
def rust_code(text: str) -> str:
    """Blank Rust comments, string/char/raw-string literals and macro_rules bodies.

    A small lexer, not a parser: line and nested block comments (doc comments included), plain,
    byte and raw strings with any number of hashes, char literals told apart from lifetimes, then
    the body of every `macro_rules!` (its name stays declarable). Anything left unterminated is
    blanked to the end of the file, so it fails closed. Newlines are kept.
    """
    chars = list(text)
    index, length = 0, len(text)
    ident = re.compile(r"[A-Za-z0-9_]")
    while index < length:
        char = text[index]
        if text.startswith("//", index):
            end = text.find("\n", index)
            end = length if end < 0 else end
            _blank(chars, index, end)
            index = end
        elif text.startswith("/*", index):
            depth, end = 1, index + 2
            while end < length and depth:
                if text.startswith("/*", end):
                    depth, end = depth + 1, end + 2
                elif text.startswith("*/", end):
                    depth, end = depth - 1, end + 2
                else:
                    end += 1
            _blank(chars, index, end)
            index = end
        elif char == "r" and (raw := RUST_RAW.match(text, index)) and (
                index == 0 or not ident.match(text[index - 1])
                or (text[index - 1] in "bc" and (index < 2 or not ident.match(text[index - 2])))):
            closing = '"' + raw[1]
            end = text.find(closing, raw.end())
            if end < 0:  # unterminated: everything after the opener is literal text
                _blank(chars, raw.end(), length)
                break
            _blank(chars, raw.end(), end)
            index = end + len(closing)
        elif char == '"':
            end = index + 1
            while end < length and text[end] != '"':
                end += 2 if text[end] == "\\" else 1
            _blank(chars, index + 1, end)
            index = end + 1
        elif char == "'":
            if text.startswith("\\", index + 1):
                end = text.find("'", index + 3)
                if end < 0 or "\n" in text[index:end]:  # no lifetime starts so: fail closed
                    _blank(chars, index + 1, length)
                    break
                _blank(chars, index + 1, end)
                index = end + 1
            elif index + 2 < length and text[index + 2] == "'" and text[index + 1] != "\n":
                _blank(chars, index + 1, index + 2)
                index += 3
            else:
                index += 1  # a lifetime or label
        else:
            found = RUST_SPECIAL.search(text, index + 1)
            index = found.start() if found else length
    code = "".join(chars)
    for match in RUST_MACRO.finditer(code):
        _blank(chars, match.start(1) + 1, _close_bracket(code, match.start(1)))
    return "".join(chars)


@lru_cache(maxsize=64)
def shell_code(text: str) -> str:
    """Blank shell comments, quoted string contents and here-document bodies.

    A small lexer, not a parser: `#` starts a comment only at the start of a word; single quotes
    are literal, `$'...'` and double quotes honour backslash escapes and may span lines; a
    `<<WORD` or `<<-WORD` redirection, WORD an identifier optionally in matching quotes, blanks
    the lines up to its delimiter, and any other `<<` word blanks to the end of the file (a `<<<`
    here-string or a shift inside `((` on the same line is not a redirection). Not handled: a
    double-quoted string nested inside a `$(...)` within double quotes ends the outer string
    early. Newlines are kept.
    """
    chars = list(text)
    index, length = 0, len(text)
    heredocs: list[tuple[str, bool]] = []
    while index < length:
        char = text[index]
        if char == "\n":
            index += 1
            while heredocs:
                delimiter, tabs = heredocs.pop(0)
                while index < length:
                    end = text.find("\n", index)
                    end = length if end < 0 else end
                    line = text[index:end]
                    if (line.lstrip("\t") if tabs else line) == delimiter:
                        index = end
                        break
                    _blank(chars, index, end)
                    index = end + 1
        elif char == "\\":
            index += 2
        elif char == "#" and (index == 0 or text[index - 1] in " \t\n;|&("):
            end = text.find("\n", index)
            end = length if end < 0 else end
            _blank(chars, index, end)
            index = end
        elif char == "$" and text.startswith("'", index + 1):
            # ANSI-C quoting: backslash escapes, including an escaped quote.
            end = index + 2
            while end < length and text[end] != "'":
                end += 2 if text[end] == "\\" else 1
            _blank(chars, index + 2, end)
            index = end + 1
        elif char == "'":
            end = text.find("'", index + 1)
            end = length if end < 0 else end
            _blank(chars, index + 1, end)
            index = end + 1
        elif char == '"':
            end = index + 1
            while end < length and text[end] != '"':
                end += 2 if text[end] == "\\" else 1
            _blank(chars, index + 1, end)
            index = end + 1
        elif (char == "<" and text.startswith("<", index + 1) and not text.startswith("<<<", index)
              and (index == 0 or text[index - 1] != "<")):
            line_start = text.rfind("\n", 0, index) + 1
            prefix = text[line_start:index]
            if prefix.count("((") > prefix.count("))"):  # an arithmetic shift, not a redirection
                index += 2
            elif here := SHELL_HEREDOC.match(text, index):
                heredocs.append((here[3], here[1] == "-"))
                index = here.end()
            else:  # a here-document word this lexer does not parse: fail closed
                _blank(chars, index, length)
                break
        else:
            found = SHELL_SPECIAL.search(text, index + 1)
            index = found.start() if found else length
    return "".join(chars)


@lru_cache(maxsize=4096)
def parse_python(text: str) -> ast.Module:
    """Parse Python source once per distinct text; a SyntaxError is not cached."""
    return ast.parse(text)


@lru_cache(maxsize=65536)
def item_declarations(path: str, text: str, name: str) -> tuple[int, ...]:
    """Return the 1-based lines declaring `name` in one source file, by the file's own syntax.

    Lexical for Rust and shell over code with comments, literals (and Rust macro_rules bodies,
    shell here-documents) blanked; `ast` for Python. A narrow locator, not a compiler. Rust
    counts fn, struct, enum, union, trait, mod, type, const, static and macro_rules items (never
    impl blocks, which repeat); Python counts every def and class plus module-level assignments;
    shell counts functions in the forms `name()`, `function name` and `function name()` (body
    brace on the same line, one-liners included, or the next line) and column-0 variable
    assignments, optionally after readonly, export or declare.
    """
    escaped = re.escape(name)
    if path.endswith(".rs"):
        text = rust_code(text)
        pattern = (rf"(?m)^[ \t]*(?:pub(?:\([^()\n]*\))?[ \t]+)?"
                   rf"(?:(?:const|async|unsafe|extern[ \t]+\"[^\"\n]*\")[ \t]+)*"
                   rf"(?:fn|struct|enum|union|trait|mod|type|const|static(?:[ \t]+mut)?)[ \t]+"
                   rf"{escaped}\b|^[ \t]*macro_rules[ \t]*![ \t]*(?:r#)?{escaped}\b")
    elif path.endswith(".sh"):
        text = shell_code(text)
        pattern = (rf"(?m)^[ \t]*(?:function[ \t]+{escaped}(?:[ \t]*\(\))?|{escaped}[ \t]*\(\))"
                   rf"[ \t]*(?:[{{(]|$)|"
                   rf"^(?:readonly[ \t]+|export[ \t]+|declare(?:[ \t]+-[A-Za-z]+)*[ \t]+)?"
                   rf"{escaped}=")
    elif path.endswith(".py"):
        try:
            tree = parse_python(text)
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
        return tuple(sorted(found))
    else:
        raise ContractError(f"target: item anchors unsupported for this file type: {path}#{name}")
    return tuple(text.count("\n", 0, match.start()) + 1 for match in re.finditer(pattern, text))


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


def rust_test_attributes(code: str, position: int) -> list[str]:
    """The outer attributes directly above `position` in blanked Rust code, nearest first."""
    attributes = []
    head = code[:position].rstrip()
    while head.endswith("]"):
        depth, index = 0, len(head) - 1
        while index >= 0:
            depth += {"]": 1, "[": -1}.get(head[index], 0)
            if depth == 0:
                break
            index -= 1
        if index < 1 or head[index - 1] != "#":
            break
        attributes.append(re.sub(r"\s+", "", head[index - 1:]))
        head = head[:index - 1].rstrip()
    return attributes


def test_locator(repository: Repository, name: str, destination: str) -> None:
    """Check a test link names one test declaration, located lexically; execution stays separate.

    The fragment is the test's own name, so an edit elsewhere in the file leaves the citation
    valid while a rename, deletion or move to another file refuses it (issue #846). Comments,
    literals and macro bodies are blanked first, so a test commented out or quoted is absent.
    Not distinguished: an ignored or cfg-gated Rust test (an `#[ignore]` or `#[cfg]` among its
    attributes, or on an enclosing module) and a Python test skipped from inside its body.
    """
    require(re.fullmatch(r"[a-z][a-z0-9_]+", name) is not None, "evidence: invalid test name")
    require(urlsplit(destination).fragment == name,
            f"evidence: test anchor must be the test name: {name} at {destination}")
    # Resolves the anchor to exactly one declaration of that name, or refuses.
    path, _, _ = link_target(repository, DOCUMENT, destination)
    text = repository.read(path)
    if path.endswith(".rs"):
        code = rust_code(text)
        functions = list(re.finditer(rf"(?m)^[ \t]*fn[ \t]+{re.escape(name)}[ \t]*\([ \t]*\)", code))
        require(len(functions) == 1 and "#[test]" in rust_test_attributes(code, functions[0].start()),
                f"evidence: unique test declaration required: {path}#{name}")
    elif path.endswith(".py"):
        # A method of a module-level, undecorated class, itself undecorated, taking only self.
        tests = [method for node in parse_python(text).body if isinstance(node, ast.ClassDef)
                 and not node.decorator_list for method in node.body
                 if isinstance(method, ast.FunctionDef) and method.name == name
                 and name.startswith("test_") and not method.decorator_list
                 and [argument.arg for argument in method.args.args] == ["self"]
                 and not (method.args.vararg or method.args.kwarg or method.args.kwonlyargs
                          or method.args.posonlyargs)]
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
    require(revision == "33", "frame-only: document revision must be 33")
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
