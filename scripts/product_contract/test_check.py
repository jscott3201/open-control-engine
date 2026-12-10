#!/usr/bin/env python3
"""Hostile traceability controls; mutations touch temporary fixture copies only.

The expected report is hand-written, not obtained from the checker or blessed.
There is no standards oracle for this repository-specific grammar. Explicit
accept/refuse cases are its independent specification; engine semantics remain
covered by their existing tests, not by this lexical checker.
"""

from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
from types import SimpleNamespace
import unittest
from unittest.mock import patch

import check


ROOT = Path(__file__).resolve().parents[2]
GOLDEN = (
    "product contract: OK\n"
    "Document revision: 34\n"
    "Grounding SHA: 23eb92d4fee8f8c16a344107a9ca6cdc89bf212a\n"
    "Requirements: 41\n"
    "CURRENT: 36\n"
    "HOST-OBLIGATION: 5\n"
    "FUTURE: 0\n"
    "Future outcomes: 0\n"
    "Integration pointers: 6\n"
    "Scope: traceability only; semantics and host compliance are not proven.\n"
)


class TraceabilityTests(unittest.TestCase):
    def setUp(self):
        self.temporary = tempfile.TemporaryDirectory()
        self.addCleanup(self.temporary.cleanup)
        self.root = Path(self.temporary.name)
        self.document = (ROOT / check.DOCUMENT).read_text()
        paths: set[str] = set(check.POINTERS) | set(check.PENDING) | {"crates/oce-cxf/src/lib.rs"}
        for match in check.LINK.finditer(self.document):
            parsed = check.urlsplit(match[2])
            if not parsed.scheme and parsed.path:
                paths.add(check.local_path(check.DOCUMENT, parsed.path))
        for path in sorted(paths):
            destination = self.root / path
            destination.parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(ROOT / path, destination)
        self.tracked = paths - check.PENDING
        self.pending: set[str] = set(check.PENDING)
        self.ignored = set()

    def repository(self):
        # Inventory protocol is isolated here; actual Git integration is tested below.
        def inventory(_root, *arguments):
            paths = self.pending if "--others" in arguments else self.tracked
            return ("\0".join(sorted(paths)) + "\0").encode()

        with patch.object(check, "git", side_effect=inventory):
            return check.Repository(self.root)

    def run_fixture(self):
        repository = self.repository()

        def ignore_query(command, **_kwargs):
            self.assertEqual(command[:4], ["git", "check-ignore", "--no-index", "--quiet"])
            return SimpleNamespace(returncode=0 if command[-1] in self.ignored else 1)

        with patch.object(check.subprocess, "run", side_effect=ignore_query):
            return check.validate(repository)

    def write_document(self, text):
        (self.root / check.DOCUMENT).write_bytes(text.encode())

    def change_cell(self, identifier, column, value):
        lines = self.document.splitlines()
        matches = [index for index, line in enumerate(lines) if line.startswith(f"| {identifier} |")]
        self.assertEqual(len(matches), 1, "mutation must apply exactly once")
        index = matches[0]
        cells = lines[index].split("|")
        cells[column + 1] = f" {value} "
        lines[index] = "|".join(cells)
        changed = "\n".join(lines) + "\n"
        self.assertNotEqual(changed, self.document, "mutation must change bytes")
        self.write_document(changed)

    def rejects(self, message):
        with self.assertRaisesRegex(check.ContractError, message):
            self.run_fixture()

    def test_report_is_an_independent_byte_golden(self):
        before = {p.relative_to(self.root): p.read_bytes() for p in self.root.rglob("*") if p.is_file()}
        self.assertEqual(self.run_fixture().encode(), GOLDEN.encode())
        self.assertEqual(self.run_fixture().encode(), GOLDEN.encode())
        after = {p.relative_to(self.root): p.read_bytes() for p in self.root.rglob("*") if p.is_file()}
        self.assertEqual(before, after, "checking never rewrites sources")

    def test_real_checkout_and_cli_match_the_golden(self):
        self.assertEqual(check.validate(check.Repository(ROOT)), GOLDEN)
        command = [sys.executable, str(ROOT / "scripts/product_contract/check.py")]
        for _ in range(2):
            result = subprocess.run(command, cwd=self.root, capture_output=True)
            self.assertEqual(result.returncode, 0, result.stderr)
            self.assertEqual(result.stdout, GOLDEN.encode())
            self.assertEqual(result.stderr, b"")

    def test_no_op_checker_cannot_satisfy_refusal_controls(self):
        self.assertEqual(self.run_fixture(), GOLDEN)
        self.change_cell("PC-006", 1, "SHIPPED")
        self.rejects("unknown status")
        with patch.object(check, "validate", return_value=GOLDEN):
            with self.assertRaises(AssertionError):
                self.rejects("unknown status")

    def test_all_cells_are_required(self):
        for column in range(8):
            for empty in ("", "   ", "-", "..."):
                with self.subTest(column=column, empty=empty):
                    self.change_cell("PC-006", column, empty)
                    self.rejects("empty field")

    def test_status_vocabulary_is_closed(self):
        for value in ("current", "STABLE", "IMPLEMENTED", "HOST", "FUTURE-ish"):
            with self.subTest(value=value):
                self.change_cell("PC-006", 1, value)
                self.rejects("unknown status")

    def test_actor_and_owner_are_named_roles(self):
        for column in (2, 3):
            for value in ("123", "`role`", "[role](#change-record)", "N/A"):
                with self.subTest(column=column, value=value):
                    self.change_cell("PC-006", column, value)
                    self.rejects("actor and owner required")
        self.change_cell("PC-006", 3, "UNKNOWN")
        self.rejects("undelegated owner")

    def test_ids_are_unique_ordered_and_without_gaps(self):
        for value, message in (("PC-005", "duplicate ID"), ("PC-099", "omitted or unordered ID"),
                               ("PC-6", "invalid ID"), ("PC-000", "omitted or unordered ID")):
            with self.subTest(value=value):
                self.change_cell("PC-006", 0, value)
                self.rejects(message)
        rows = self.document.splitlines(keepends=True)
        changed = "".join(row for row in rows if not row.startswith("| PC-006 |"))
        self.assertNotEqual(changed, self.document)
        self.write_document(changed)
        self.rejects("omitted or unordered ID")

    def test_orphan_ids_cannot_hide_in_prose_or_cells(self):
        self.write_document(self.document + "\nPC-999 is missing.\n")
        self.rejects("orphan ID")
        self.change_cell("PC-006", 5, "See PC-999 for an unstated limitation.")
        self.rejects("orphan ID")

    def test_each_row_has_exactly_one_obligation(self):
        for value in ("May evaluate once.", "must evaluate once.", "MUST evaluate and MUST update."):
            with self.subTest(value=value):
                self.change_cell("PC-006", 4, value)
                self.rejects("one obligation required")

    def test_obligations_cannot_hide_outside_the_requirement_cell(self):
        for suffix in ("MUST execute.", "MUST NOT execute.", "must execute.", "M**UST execute.",
                       "`MUST` execute.", "MUST\nNOT execute."):
            with self.subTest(suffix=suffix):
                self.write_document(self.document + "\n" + suffix + "\n")
                self.rejects("obligation outside Requirement cell")
        for value in ("Host MUST qualify this.", "Host M**UST qualify this."):
            self.change_cell("PC-006", 5, value)
            self.rejects("obligation outside Requirement cell")

    def test_hidden_markup_and_expansions_are_not_a_second_grammar(self):
        for text in ("<!-- MUST execute -->", "M&#85;ST execute", "{{#include absent.rs}}",
                     "```\nMUST execute\n```", "~~~\nMUST execute\n~~~", "M\\UST execute",
                     "[reference][target]", "[target]: #change-record", "<a href='absent'>link</a>"):
            with self.subTest(text=text):
                self.write_document(self.document + "\n" + text + "\n")
                self.rejects("unsupported markup|unsupported link spelling")

    def test_table_boundary_header_and_column_damage_refuse(self):
        for old, new, message in (
            (check.HEADER, check.HEADER + "\n" + check.HEADER, "one Requirements table"),
            (check.HEADER, check.HEADER.replace("Limitation", "Notes"), "one Requirements table"),
            (check.SEPARATOR, "| --- |", "header or separator"),
            ("## Requirements", "## Claims", "one Requirements table"),
            ("| PC-006 |", "| spare | PC-006 |", "eight cells"),
        ):
            with self.subTest(new=new):
                self.assertIn(old, self.document)
                self.write_document(self.document.replace(old, new, 1))
                self.rejects(message)

    def test_empty_table_and_deleted_status_group_refuse(self):
        for omitted, message in (("| PC-", "empty requirements"),
                                 ("| PC-0", "empty requirements")):
            self.write_document("\n".join(line for line in self.document.splitlines()
                                          if not line.startswith(omitted)) + "\n")
            self.rejects(message)
        self.write_document(self.document.replace("| HOST-OBLIGATION |", "| CURRENT |"))
        self.rejects("current and host statuses required")

    def test_revision_grounding_and_change_record_are_required(self):
        for old, new, message in (
            ("Document revision: 34", "Document revision: 0", "metadata:"),
            ("Document revision: 34", "Document revision: 35", "current revision change record"),
            ("Document revision: 34", "Document revision: 34\nDocument revision: 34", "metadata:"),
            ("Grounding SHA: 23eb92d4fee8f8c16a344107a9ca6cdc89bf212a", "Grounding SHA: d2111be", "metadata:"),
            ("## Change record", "## History", "change record required"),
        ):
            with self.subTest(new=new):
                self.write_document(self.document.replace(old, new, 1))
                self.rejects(message)

    def test_line_endings_and_final_newline_are_explicit(self):
        for text in (self.document.replace("\n", "\r\n"), self.document.rstrip("\n"),
                     self.document + "\ttext\n"):
            self.write_document(text)
            self.rejects("expected LF text")

    def test_missing_test_wrong_fragment_and_non_test_declaration_refuse(self):
        path = "../crates/oce-api/src/tests/pre_execution_profile_tests.rs"
        seed = "parameter_seed_is_first_call_output_and_equal_time_calls_advance_memory"
        for value, message in (
            (f"test [absent_test]({path}#absent_test)",
             f"anchor not found: crates/oce-api/src/tests/pre_execution_profile_tests.rs#absent_test"),
            (f"test [{seed}]({path}#L100-L128)", "line anchor refused, cite the item by name"),
            (f"test [{seed}]({path}#snapshot_restores_next_pre_output_at_same_timestamp)",
             "test anchor must be the test name"),
            (f"test [a_test]({path})", "test anchor must be the test name"),
            ("test [load_cxf](../crates/oce-api/src/engine.rs#load_cxf)",
             "unique test declaration required: crates/oce-api/src/engine.rs#load_cxf"),
            ("test [parse_document](../crates/oce-cxf/src/lib.rs#parse_document)",
             "unique test declaration required"),
            (f"test [{seed}](../crates/oce-api/src/tests/state_tests.rs#{seed})",
             f"anchor not found: crates/oce-api/src/tests/state_tests.rs#{seed}"),
        ):
            with self.subTest(value=value):
                self.change_cell("PC-006", 7, value)
                self.rejects(message)

    SEED = "parameter_seed_is_first_call_output_and_equal_time_calls_advance_memory"
    SEED_PATH = "crates/oce-api/src/tests/pre_execution_profile_tests.rs"
    SEED_NEEDLE = f"#[test]\nfn {SEED}()"
    PY_TEST = "test_report_is_an_independent_byte_golden"
    PY_NEEDLE = f"    def {PY_TEST}(self):\n"

    def rust_seed(self):
        path = self.root / self.SEED_PATH
        original = path.read_text()
        self.assertEqual(original.count(self.SEED_NEEDLE), 1)
        return path, original

    def test_removed_and_duplicate_rust_test_declarations_refuse(self):
        path, original = self.rust_seed()
        for replacement in (self.SEED_NEEDLE.replace("#[test]", "// test removed"),
                            self.SEED_NEEDLE.replace("#[test]", "#[cfg_attr(test, test)]"),
                            self.SEED_NEEDLE.replace("#[test]", "#[test]\nconst MARK: u8 = 0;")):
            with self.subTest(replacement=replacement):
                path.write_text(original.replace(self.SEED_NEEDLE, replacement))
                self.rejects(f"unique test declaration required: {self.SEED_PATH}#{self.SEED}")
        path.write_text(original + "\n" + self.SEED_NEEDLE + " {}\n")
        self.rejects(f"ambiguous anchor, 2 declarations: {self.SEED_PATH}#{self.SEED}")

    def test_rust_test_hidden_in_comments_literals_or_macro_bodies_is_absent(self):
        # Rename the real test, then leave a lexically perfect copy where no compiler sees a test.
        path, original = self.rust_seed()
        renamed = original.replace(f"fn {self.SEED}()", f"fn {self.SEED}_renamed()")
        copy = f"#[test]\nfn {self.SEED}() {{}}\n"
        for hiding in (
            "".join(f"// {line}\n" for line in copy.splitlines()),
            f"/* outer /* nested */\n{copy}*/\n",
            f"const HIDDEN: &str = \"\n{copy}\";\n",
            f"const HIDDEN: &str = r##\"\n\"#\n{copy}\"##;\n",
            f"const HIDDEN: &[u8] = br#\"\n{copy}\"#;\n",
            f"macro_rules! hidden {{\n    () => {{\n        {copy}    }};\n}}\n",
        ):
            with self.subTest(hiding=hiding):
                path.write_text(renamed + "\n" + hiding)
                self.rejects(f"anchor not found: {self.SEED_PATH}#{self.SEED}")
        # The same hidden copies beside the real test are not a second declaration.
        for hiding in (f"/* {copy} */\n", f"const C: char = '\"';\nconst S: &str = \"\n{copy}\";\n"):
            with self.subTest(beside=hiding):
                path.write_text(original + "\n" + hiding)
                self.assertEqual(self.run_fixture(), GOLDEN)

    def test_rust_test_attributes_doc_comments_and_comments_are_accepted_in_any_order(self):
        path, original = self.rust_seed()
        fn = f"fn {self.SEED}()"
        for form in (f"#[test]\n#[should_panic]\n{fn}", f"#[test]\n/// A doc line.\n{fn}",
                     f"#[test] // a trailing note\n{fn}", f"#[allow(clippy::float_cmp)]\n#[test]\n{fn}",
                     f"/// Doc first.\n#[test]\n// note\n#[cfg_attr(miri, allow(unused))]\n{fn}",
                     f"#[test]\n#[should_panic(expected = \"a ] in a string\")]\n{fn}"):
            with self.subTest(form=form):
                path.write_text(original.replace(self.SEED_NEEDLE, form))
                self.assertEqual(self.run_fixture(), GOLDEN)

    def test_accepted_gaps_still_pass(self):
        # Recorded gaps, not endorsements: the locator is lexical and does not tell an ignored or
        # cfg-gated test, one skipped from its body, a test_ method of a non-TestCase class or a
        # test fn nested in another fn from a running one, and its shell lexer ends a double-quoted
        # string at a quote nested in $(...). PC-037 cites an
        # #[ignore]d test that the strict-bit fan-in runs. Tightening this is a deliberate change.
        path, original = self.rust_seed()
        fn = f"fn {self.SEED}()"
        for form in (f"#[ignore]\n#[test]\n{fn}", f"#[test]\n#[ignore = \"by design\"]\n{fn}",
                     f"#[cfg(any())]\n#[test]\n{fn}"):
            with self.subTest(form=form):
                path.write_text(original.replace(self.SEED_NEEDLE, form))
                self.assertEqual(self.run_fixture(), GOLDEN)
        path.write_text(original)
        source = self.root / "scripts/product_contract/test_check.py"
        text = source.read_text()
        source.write_text(text.replace(self.PY_NEEDLE,
                                       self.PY_NEEDLE + "        self.skipTest('body skip')\n", 1))
        self.assertEqual(self.run_fixture(), GOLDEN)
        source.write_text(text.replace("\nclass TraceabilityTests(unittest.TestCase):",
                                       "\nclass TraceabilityTests:", 1))
        self.assertEqual(self.run_fixture(), GOLDEN)  # a test_ method of a non-TestCase class
        source.write_text(text)
        # A #[test] fn nested in another fn's body, which libtest would not collect.
        renamed = original.replace(f"fn {self.SEED}()", f"fn {self.SEED}_renamed()")
        path.write_text(renamed + f"\nfn outer() {{\n    #[test]\n    fn {self.SEED}() {{}}\n}}\n")
        self.assertEqual(self.run_fixture(), GOLDEN)
        path.write_text(original)
        # A double-quoted string nested in "$(...)": the inner quote ends the outer string early.
        shell = self.root / ".github/scripts/check-default-no-db.sh"
        script = shell.read_text()
        shell.write_text(script.replace("\nFACADE_STORAGE=", "\nFACADE_STORAGE_RENAMED=")
                         + 'echo "$(echo "\nFACADE_STORAGE=x\n")"\n')
        self.assertEqual(self.run_fixture(), GOLDEN)

    def test_unterminated_rust_literals_comments_and_macro_bodies_fail_closed(self):
        path, original = self.rust_seed()
        renamed = original.replace(f"fn {self.SEED}()", f"fn {self.SEED}_renamed()")
        copy = f"\n#[test]\nfn {self.SEED}() {{}}\n"
        for opener in ('const S: &str = "', "const S: &str = r" + "#" * 20 + '"', 'const B: &[u8] = br#"',
                       "/* /* closed once */", "const C: char = '\\", "macro_rules! hidden {"):
            with self.subTest(opener=opener):
                path.write_text(renamed + "\n" + opener + copy)
                self.rejects(f"anchor not found: {self.SEED_PATH}#{self.SEED}")
                # Below the real test an unterminated tail hides nothing that is cited.
                path.write_text(original + "\n" + opener + copy)
                self.assertEqual(self.run_fixture(), GOLDEN)

    def test_every_macro_rules_header_spelling_blanks_its_body(self):
        path, original = self.rust_seed()
        renamed = original.replace(f"fn {self.SEED}()", f"fn {self.SEED}_renamed()")
        body = f"\n    () => {{\n        #[test]\n        fn {self.SEED}() {{}}\n    }};\n"
        for header in ("macro_rules! hidden {", "macro_rules ! hidden {", "macro_rules!\nhidden {",
                       "macro_rules! r#hidden {", "macro_rules! hidden\n(", "macro_rules! hidden ["):
            closer = {"{": "}", "(": ");", "[": "];"}[header[-1]]
            with self.subTest(header=header):
                path.write_text(renamed + "\n" + header + body + closer + "\n")
                self.rejects(f"anchor not found: {self.SEED_PATH}#{self.SEED}")

    def test_unparsed_heredoc_words_and_ansi_c_quotes_fail_closed(self):
        path = self.root / ".github/scripts/check-default-no-db.sh"
        original = path.read_text()
        renamed = original.replace("\nFACADE_STORAGE=", "\nFACADE_STORAGE_RENAMED=")
        hidden = "\nFACADE_STORAGE='x'\n"
        for opener in ("cat <<\\EOF", "cat <<'END OF'", "cat <<'EOF!'", "cat <<EOF!", "cat <<123",
                       "cat <<$'EOF'", "cat <<\"$word\"", "echo $'\\'", "echo $'it\\'s \\\\"):
            with self.subTest(opener=opener):
                path.write_text(renamed + opener + hidden + "EOF\n")
                self.rejects("anchor not found: .github/scripts/check-default-no-db.sh#FACADE_STORAGE")
        # A shift inside (( on the same line, and a here-string, are not here-documents.
        path.write_text(original + "x=$(( 1 << 2 ))\ny=$((x<<1))\ngrep -c x <<< \"$x\"\n"
                        "form_after() { :; }\n")
        self.change_cell("PC-006", 6, "[source](../.github/scripts/check-default-no-db.sh#form_after)")
        self.assertEqual(self.run_fixture(), GOLDEN)

    def test_python_test_declaration_is_not_just_a_label(self):
        path = self.root / "scripts/product_contract/test_check.py"
        original = path.read_text()
        self.assertIn(self.PY_NEEDLE, original)
        path.write_text(original.replace(self.PY_NEEDLE, "    def renamed_property(self):\n", 1))
        self.rejects(f"anchor not found: scripts/product_contract/test_check.py#{self.PY_TEST}")
        renamed = original.replace(self.PY_NEEDLE, "    def renamed_property(self):\n", 1)
        for value, message in (
            (original.replace(self.PY_NEEDLE, "    @unittest.skip('hidden')\n" + self.PY_NEEDLE, 1),
             "unique test declaration required"),
            (original.replace("\nclass TraceabilityTests(", "\n@unittest.skip('hidden')\nclass TraceabilityTests(", 1),
             "unique test declaration required"),
            (original.replace(self.PY_NEEDLE, "    if False:\n    " + self.PY_NEEDLE.replace("\n", "\n    "), 1),
             "unique test declaration required"),
            (original.replace(self.PY_NEEDLE, f"    def {self.PY_TEST}(self, extra):\n", 1),
             "unique test declaration required"),
            (renamed + f"\n'''\nclass Hidden:\n{self.PY_NEEDLE}        pass\n'''\n", "anchor not found"),
            (renamed + f"\n# class Hidden:\n#{self.PY_NEEDLE}", "anchor not found"),
        ):
            with self.subTest(message=message, value=value[-80:]):
                path.write_text(value)
                self.rejects(message)

    def test_shell_declarations_hidden_in_comments_strings_or_heredocs_are_absent(self):
        path = self.root / ".github/scripts/check-default-no-db.sh"
        original = path.read_text()
        self.assertEqual(original.count("\nFACADE_STORAGE="), 1)
        renamed = original.replace("\nFACADE_STORAGE=", "\nFACADE_STORAGE_RENAMED=")
        for hiding in ("# FACADE_STORAGE='x'\n", "cat <<EOF\nFACADE_STORAGE='x'\nEOF\n",
                       "cat <<-'END'\n\tFACADE_STORAGE='x'\n\tEND\n",
                       "echo \"\nFACADE_STORAGE=x\n\"\n", "echo '\nFACADE_STORAGE=x\n'\n"):
            with self.subTest(hiding=hiding):
                path.write_text(renamed + hiding)
                self.rejects("anchor not found: .github/scripts/check-default-no-db.sh#FACADE_STORAGE")
                path.write_text(original + hiding + "grep -c x <<< \"$FACADE_STORAGE\"\n")
                self.assertEqual(self.run_fixture(), GOLDEN)

    def test_shell_function_forms_resolve(self):
        path = self.root / ".github/scripts/check-default-no-db.sh"
        original = path.read_text()
        path.write_text(original + "function form_bare {\n  :\n}\nform_one_liner() { :; }\n"
                        "function form_parens() {\n  :\n}\nform_next_line ()\n{\n  :\n}\n")
        for name in ("form_bare", "form_one_liner", "form_parens", "form_next_line"):
            with self.subTest(name=name):
                self.change_cell("PC-006", 6, f"[source](../.github/scripts/check-default-no-db.sh#{name})")
                self.assertEqual(self.run_fixture(), GOLDEN)
        self.change_cell("PC-006", 6, "[source](../.github/scripts/check-default-no-db.sh#form)")
        self.rejects("anchor not found")

    def cited_source_paths(self):
        """Every non-Markdown file the contract cites through a named anchor."""
        found = set()
        for match in check.LINK.finditer(self.document):
            parsed = check.urlsplit(match[2])
            if (not parsed.scheme and parsed.path and parsed.fragment
                    and not parsed.path.endswith(".md")):
                found.add(check.local_path(check.DOCUMENT, parsed.path))
        return sorted(found)

    def test_every_cited_anchor_is_a_name_never_a_line_number(self):
        self.assertNotRegex(self.document, r"\]\([^()\s]*#L[0-9]")
        paths = self.cited_source_paths()
        self.assertEqual({Path(path).suffix for path in paths}, {".rs", ".py", ".sh"})

    def test_named_anchor_resolves_in_each_supported_source_type(self):
        for target, expected in (
            ("../crates/oce-api/src/engine.rs#load_cxf", "pub fn load_cxf("),
            ("../crates/oce-blocks/src/logical_timing.rs#TrueHoldWithReset", "pub struct TrueHoldWithReset"),
            ("../scripts/facade_contract/check.py#CASES", "CASES = ("),
            ("../scripts/product_contract/test_check.py#TraceabilityTests", "class TraceabilityTests("),
            ("../.github/scripts/check-default-no-db.sh#check_facade_storage_edges",
             "check_facade_storage_edges() {"),
            ("../.github/scripts/check-default-no-db.sh#FACADE_STORAGE", "FACADE_STORAGE="),
        ):
            with self.subTest(target=target):
                repository = self.repository()
                with patch.object(check.subprocess, "run", return_value=SimpleNamespace(returncode=1)):
                    _, fragment, selected = check.link_target(repository, check.DOCUMENT, target)
                self.assertEqual(fragment, target.rsplit("#", 1)[1])
                self.assertIn(expected, selected)
                self.change_cell("PC-006", 6, f"[source]({target})")
                self.assertEqual(self.run_fixture(), GOLDEN)

    def test_missing_anchor_refuses_with_the_citation(self):
        for target, message in (
            ("../crates/oce-api/src/engine.rs#load_modelica",
             "anchor not found: crates/oce-api/src/engine.rs#load_modelica"),
            ("../scripts/facade_contract/check.py#RETIRED_CASES",
             "anchor not found: scripts/facade_contract/check.py#RETIRED_CASES"),
            ("../.github/scripts/check-default-no-db.sh#check_storage",
             "anchor not found: .github/scripts/check-default-no-db.sh#check_storage"),
            # A name that appears only in a comment, a call or a string is not a declaration.
            ("../crates/oce-api/src/engine.rs#OcError", "anchor not found"),
            ("../.github/scripts/check-default-no-db.sh#tree_for_missing", "anchor not found"),
        ):
            with self.subTest(target=target):
                self.change_cell("PC-006", 6, f"[source]({target})")
                self.rejects(message)

    def test_renamed_or_deleted_grounding_item_refuses_with_the_citation(self):
        path = self.root / "crates/oce-graph/src/tick.rs"
        original = path.read_text()
        self.assertEqual(original.count("pub fn eval_tick("), 1)
        path.write_text(original.replace("pub fn eval_tick(", "pub fn evaluate_tick("))
        self.rejects("anchor not found: crates/oce-graph/src/tick.rs#eval_tick")

    def test_ambiguous_anchor_refuses_with_the_citation(self):
        for relative, addition, message in (
            ("crates/oce-graph/src/tick.rs", "\nmod shadow {\n    pub fn eval_tick() {}\n}\n",
             "ambiguous anchor, 2 declarations: crates/oce-graph/src/tick.rs#eval_tick"),
            ("scripts/facade_contract/check.py", "\nCASES = ()\n",
             "ambiguous anchor, 2 declarations: scripts/facade_contract/check.py#CASES"),
            (".github/scripts/check-default-no-db.sh", "\nFACADE_STORAGE='again'\n",
             "ambiguous anchor, 2 declarations: .github/scripts/check-default-no-db.sh#FACADE_STORAGE"),
            (".github/scripts/check-default-no-db.sh", "\ncheck_facade_storage_edges() {\n  :\n}\n",
             "ambiguous anchor, 2 declarations"),
            ("crates/oce-api/tests/frame_purity.rs",
             "\n#[cfg(test)]\nmod again {\n    #[test]\n    fn a_missing_determinant_refuses_and_never_reuses_a_prior_value() {}\n}\n",
             "ambiguous anchor, 2 declarations: crates/oce-api/tests/frame_purity.rs"
             "#a_missing_determinant_refuses_and_never_reuses_a_prior_value"),
        ):
            with self.subTest(relative=relative, addition=addition):
                path = self.root / relative
                original = path.read_text()
                path.write_text(original + addition)
                self.rejects(message)
                path.write_text(original)
        self.assertEqual(self.run_fixture(), GOLDEN)

    def test_cited_file_missing_refuses_with_its_path(self):
        for relative in ("crates/oce-graph/src/tick.rs", "crates/oce-api/tests/frame_purity.rs",
                         "scripts/facade_contract/check.py", ".github/scripts/check-default-no-db.sh"):
            with self.subTest(relative=relative):
                path = self.root / relative
                original = path.read_bytes()
                path.unlink()
                self.rejects(f"target: missing: {relative}")
                path.write_bytes(original)
        self.change_cell("PC-006", 6, "[source](../crates/oce-graph/src/absent.rs#eval_tick)")
        self.rejects("not clone-visible: crates/oce-graph/src/absent.rs")

    def test_edits_above_every_cited_anchor_leave_the_report_unchanged(self):
        # The failure mode of issue #846: lines added or removed above a cited test moved its pin.
        self.assertEqual(self.run_fixture(), GOLDEN)
        paths = self.cited_source_paths()
        self.assertGreater(len(paths), 40)
        for relative in paths:
            path = self.root / relative
            lines = path.read_text().splitlines(keepends=True)
            comment = "// " if relative.endswith(".rs") else "# "
            # Keep a shebang or a crate attribute first; insert a block of comment lines after it.
            head = 1 if lines and lines[0].startswith(("#!", "#![")) else 0
            inserted = [f"{comment}unrelated edit {index}\n" for index in range(37)]
            path.write_text("".join(lines[:head] + inserted + lines[head:]))
        self.assertEqual(self.run_fixture(), GOLDEN)
        # Removing lines above moves every anchor again, by a different amount.
        for relative in paths:
            path = self.root / relative
            text = path.read_text()
            for index in range(0, 37, 3):
                text = text.replace(("// " if relative.endswith(".rs") else "# ")
                                    + f"unrelated edit {index}\n", "", 1)
            path.write_text(text)
        self.assertEqual(self.run_fixture(), GOLDEN)

    def test_line_number_and_malformed_fragments_refuse(self):
        for fragment, message in (("L0", "line anchor refused"), ("L99999", "line anchor refused"),
                                  ("L50-L20", "line anchor refused"), ("L264-L308", "line anchor refused"),
                                  ("load-cxf", "expected item anchor"),
                                  ("Engine::load_cxf", "expected item anchor"),
                                  ("9load", "expected item anchor")):
            with self.subTest(fragment=fragment):
                self.change_cell("PC-006", 6, f"[source](../crates/oce-api/src/engine.rs#{fragment})")
                self.rejects(message)
        manifest = "crates/oce-api/Cargo.toml"
        shutil.copyfile(ROOT / manifest, self.root / manifest)
        self.tracked.add(manifest)
        self.change_cell("PC-006", 6, f"[source](../{manifest}#package)")
        self.rejects(f"item anchors unsupported for this file type: {manifest}#package")

    def test_future_rows_require_assignments_not_existing_test_promises(self):
        self.document = self.future_probe()
        self.change_cell("PC-040", 7,
                         "test [test_reintroduced_symbol_cannot_pass_by_compiling]"
                         "(../scripts/facade_contract/test_check.py#test_reintroduced_symbol_cannot_pass_by_compiling)")
        self.rejects("future outcome assignment required")
        self.change_cell("PC-006", 7, "source [load_cxf](../crates/oce-api/src/engine.rs#load_cxf)")
        self.rejects("test or future assignment required")

    def test_future_assignment_requires_named_local_outcome_and_description(self):
        self.document = self.future_probe()
        for value, message in (
            ("future [later](#strict-bit-evidence)", "one named future assignment"),
              ("future [M03-PR05](#canonical-replay)", "missing future description"),
              ("future [M03-PR05](facade-contracts.md)", "future outcome must be in this document"),
              ("future [M03-PR05](#absent)", "missing heading"),
        ):
            with self.subTest(value=value):
                self.change_cell("PC-040", 7, value)
                self.rejects(message)
        self.write_document(self.document.replace("M03-PR05:", "M03-PR09:"))
        self.rejects("missing future description")
        section = check.headings(self.document)["future-probe"]
        self.write_document(self.document.replace(section, "M03-PR05: Later."))
        self.rejects("missing future description")

    def test_duplicate_and_orphan_future_outcomes_refuse(self):
        for suffix in ("M03-PR05: Duplicated outcome.", "M09-PR99: Orphan outcome."):
            self.write_document(self.document + "\n" + suffix + "\n")
            self.rejects("duplicate or orphan future outcome")

    def future_probe(self):
        # No live FUTURE rows remain. Keep the future grammar hostile controls using a synthetic
        # pending assignment rather than inventing an unimplemented product requirement.
        lines = self.document.splitlines()
        for index, line in enumerate(lines):
            if line.startswith("| PC-040 |"):
                cells = line.split("|")
                cells[2] = " FUTURE "
                cells[8] = " future [M03-PR05](#future-probe) "
                lines[index] = "|".join(cells)
        return "\n".join(lines) + "\n\n## Future probe\n\nM03-PR05: A synthetic future outcome with enough words to exercise the prescribed traceability grammar only.\n"

    def test_grounding_is_required_to_be_a_local_link_list(self):
        for value, message in (("some source", "expected link list"),
                               ("[source](https://example.org/source)", "local evidence required"),
                               ("[source](../crates/oce-api/src/engine.rs), notes", "expected link list")):
            with self.subTest(value=value):
                self.change_cell("PC-006", 6, value)
                self.rejects(message)

    def test_broken_paths_and_fragments_refuse(self):
        for target, message in (
            ("absent.md", "not clone-visible"),
            ("execution-profile.md#missing", "missing heading"),
            ("execution-profile.md#", "malformed fragment"),
            ("execution-profile.md#hosttick-v1#other", "malformed fragment"),
            ("../crates/oce-api/src/engine.rs#", "malformed fragment"),
            ("../crates/oce-api/src/engine.rs#load_cxf#other", "malformed fragment"),
            ("../crates/oce-api/src/engine.rs#tick_with", "anchor not found"),
        ):
            with self.subTest(target=target):
                self.change_cell("PC-006", 6, f"[source]({target})")
                self.rejects(message)

    def test_absolute_escaping_encoded_and_platform_paths_refuse(self):
        for target in ("/tmp/source", "../../source", "file:///tmp/source", "C:/source",
                       "//example.org/source", "..%2fsource", "..\\source", "execution-profile.md?raw=1"):
            with self.subTest(target=target):
                self.change_cell("PC-006", 6, f"[source]({target})")
                self.rejects("unsafe path|escaping path|local evidence required|unsupported external URL|unsupported markup")

    def test_missing_directory_and_symlink_targets_refuse(self):
        path = self.root / "crates/oce-api/src/engine.rs"
        original = path.read_bytes()
        path.unlink()
        self.rejects("target: missing")
        path.mkdir()
        self.rejects("target: not regular")
        path.rmdir()
        target = self.root / "regular.rs"
        target.write_bytes(original)
        path.symlink_to(target)
        self.rejects("target: symlink")

    def test_symlinked_parent_is_rejected_even_for_internal_targets(self):
        parent = self.root / "crates/oce-api/src/tests"
        destination = self.root / "regular-tests"
        parent.rename(destination)
        parent.symlink_to(destination, target_is_directory=True)
        self.rejects("target: symlink")

    def test_only_explicit_pending_files_are_eligible(self):
        self.assertEqual(self.run_fixture(), GOLDEN)
        path = "crates/oce-api/src/engine.rs"
        self.tracked.remove(path)
        self.pending.add(path)
        self.rejects("not clone-visible")

    def test_committed_contract_is_equivalent_to_pending_contract(self):
        self.tracked.update(self.pending)
        self.pending.clear()
        self.assertEqual(self.run_fixture(), GOLDEN)

    def test_ignored_targets_refuse_even_if_forced_into_inventory(self):
        for path in (check.DOCUMENT, "crates/oce-api/src/engine.rs"):
            with self.subTest(path=path):
                self.ignored = {path}
                self.rejects("ignored or unverifiable")

    def test_real_git_ignore_boundary_rejects_local_spec(self):
        repository = check.Repository(ROOT)
        path = "_spec/product-contract-hidden.md"
        repository.tracked.add(path)  # Model a forced tracked entry, without any source write.
        with self.assertRaisesRegex(check.ContractError, "ignored or unverifiable"):
            repository.read(path)

    def test_each_integration_pointer_is_required(self):
        for pointer in check.POINTERS:
            with self.subTest(pointer=pointer):
                path = self.root / pointer
                original = path.read_text()
                self.assertIn("product-contract.md", original)
                path.write_text(original.replace("product-contract.md", "absent-contract.md"))
                self.rejects("pointer: missing product contract")
                path.write_text(original)

    def test_invalid_encoding_and_cli_options_fail_without_writes(self):
        (self.root / check.DOCUMENT).write_bytes(b"\xff")
        self.rejects("unreadable UTF-8")
        result = subprocess.run([sys.executable, str(ROOT / "scripts/product_contract/check.py"),
                                 "--bless"], capture_output=True)
        self.assertEqual(result.returncode, 2)
        self.assertIn(b"unrecognized arguments", result.stderr)

    def test_refusal_output_is_deterministic_and_nonzero(self):
        self.change_cell("PC-006", 1, "SHIPPED")
        # Exercise the CLI entry point; mock only repository inventory/ignore queries.
        for _ in range(2):
            with patch.object(check, "Repository", return_value=self.repository()):
                with patch.object(check.subprocess, "run", return_value=SimpleNamespace(returncode=1)):
                    with patch.object(sys, "argv", ["check.py"]):
                        with patch("sys.stderr") as stderr:
                            self.assertEqual(check.main(), 1)
            self.assertEqual("".join(call.args[0] for call in stderr.write.call_args_list),
                             "product contract: FAIL: table: unknown status: PC-006\n")

    def test_fulfilled_outcome_cannot_be_reintroduced_as_an_orphan_assignment(self):
        for assignment in ("M01-PR02", "M02-PR01", "M02-PR02", "M02-PR03", "M02-PR04", "M02-PR05", "M03-PR01", "M03-PR02", "M03-PR03", "M03-PR04", "M03-PR05"):
            self.write_document(self.document + f"\n{assignment}: Retired assignment reintroduced.\n")
            self.rejects("duplicate or orphan future outcome")

    def test_pending_transition_paths_are_exact_and_still_require_regular_nonignored_files(self):
        self.assertEqual(check.PENDING, frozenset((
            "docs/product-contract.md", "scripts/product_contract/check.py",
            "scripts/product_contract/test_check.py",
            "crates/oce-api/tests/frame_assertions.rs",
            "crates/oce-api/src/admission.rs", "crates/oce-api/src/tests/reload_tests.rs",
            "crates/oce-api/tests/cxf_admission.rs",
            "docs/complete-frame-contract.md", "crates/oce-api/tests/frame_refusals.rs",
            "crates/oce-api/tests/frame_purity.rs", "crates/oce-api/src/observations.rs",
            "crates/oce-api/src/frame.rs", "crates/oce-api/src/frame_tests.rs",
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
            "crates/oce-api/tests/release_fallback.rs",
        )))
        for path in ("crates/oce-api/tests/frame_assertions.rs",
                     "crates/oce-api/src/admission.rs", "crates/oce-api/src/tests/reload_tests.rs",
                     "crates/oce-api/tests/cxf_admission.rs", "docs/complete-frame-contract.md",
                     "crates/oce-api/tests/frame_refusals.rs", "crates/oce-api/src/frame.rs",
                     "crates/oce-api/tests/frame_purity.rs", "crates/oce-api/src/observations.rs",
                     "crates/oce-api/src/frame_tests.rs", "crates/oce-api/tests/prepare_frame_preservation.rs",
                     "crates/oce-api/src/shared_transition_tests.rs",
                     "crates/oce-api/src/compatibility.rs",
                     "crates/oce-api/src/compatibility_tests.rs",
                     "crates/oce-api/tests/compatibility.rs", "docs/strict-bit-evidence.md",
                     "docs/state-compatibility.md", "crates/oce-api/src/tests/state_manifest_refusal_tests.rs",
                     "crates/oce-api/tests/state_contract.rs", "docs/replay-record.md",
                     "crates/oce-api/src/replay.rs", "crates/oce-api/tests/replay.rs",
                     "crates/oce-api/tests/replay_codec.rs", "crates/oce-api/src/replay_capture_tests.rs"):
            with self.subTest(path=path):
                self.ignored = {path}
                self.rejects("ignored or unverifiable")
        self.ignored.clear()
        path = self.root / "crates/oce-api/tests/frame_assertions.rs"
        path.unlink()
        path.symlink_to(self.root / "crates/oce-api/src/engine.rs")
        self.rejects("target: symlink")

    def assert_readme_claim_boundary(self, stale, corrected, historical, error):
        # Mutate the real public-document fixture, never the live README or API source.
        path = self.root / "README.md"
        original = path.read_text()
        self.assertEqual(original.count(stale) + original.count(corrected), 1)
        valid = original.replace(stale, corrected)
        for suffix in ("", historical, historical + historical):
            positive = valid + "\n" + suffix
            path.write_text(positive)
            for _ in range(2):
                self.assertEqual(self.run_fixture(), GOLDEN)
                self.assertEqual(path.read_text(), positive, "validation is read-only")
        for statement in (stale, stale.replace("\n  ", " "), stale.upper()):
            mutated = valid.replace(corrected, statement)
            self.assertNotEqual(mutated, valid)
            path.write_text(mutated)
            for _ in range(2):
                self.rejects(error)
                self.assertEqual(path.read_text(), mutated, "refusal is read-only")

    def test_readme_refuses_callable_removed_loaders_but_accepts_migration_history(self):
        self.assert_readme_claim_boundary(
            "- **Two stable loader signatures are placeholders.** `load_from_semantic` and `load_modelica`\n"
            "  always return `OcError::Load`; use `load_cxf` for working ingest today.\n",
            "- **It loads CXF only.** It does not parse or flatten Modelica `.mo` source, and it has no "
            "Modelica or semantic-model loader ([details](docs/cdl-coverage.md#the-engine-does-not-read-modelica)).\n",
            "\n## Migration history\n\n"
            "- Previously, `load_from_semantic` and `load_modelica` always returned `OcError::Load`.\n"
            "  Both placeholder signatures have been removed; `load_cxf` remains available.\n",
            "facade: callable removed loaders in README.md",
        )

    def test_readme_refuses_public_error_severity_but_accepts_warning_default_history(self):
        self.assert_readme_claim_boundary(
            "- **Assertion events are warning-only today.** Although `AssertLevel::Error` is public for surface\n"
            "  stability, the engine never produces it; hosts must not build escalation logic on that variant.\n",
            "- **Assertions are warnings.** A failed CDL assertion is reported on the frame and never stops "
            "or escalates execution ([product contract](docs/product-contract.md#requirements)).\n",
            "\n## Migration history\n\n"
            "- Previously, `AssertLevel::Error` was public but never emitted; its removal intentionally\n"
            "  changes `AssertLevel::default()` from Error to Warning. No escalation is added.\n",
            "facade: removed assertion severity advertised as public in README.md",
        )

    def test_retired_execution_cannot_return_in_executable_quickstart(self):
        path = self.root / "README.md"
        original = path.read_text()
        for statement in ("engine.tick(0.0);", "engine.tick_with(0.0, sink);",
                          'engine.set_input("u", value);', "engine.simulate(spec);",
                          "engine.step_realtime(0.0);", "engine.outputs();",
                          "let _: oce_api::SimSpec;", "let _: oce_api::Outputs;",
                          "let _: oce_api::InputSource;", "let _: oce_api::OutputTrace;",
                          "let _: oce_api::CollectSpec;", "let _: oce_api::StepReport;",
                          "let _: oce_api::SimMetrics;"):
            with self.subTest(statement=statement):
                path.write_text(original + f"\n```rust\n{statement}\n```\n")
                self.rejects("facade: retired execution in README")
        path.write_text(original + "\nMigration history: tick and SimSpec were removed.\n")
        self.assertEqual(self.run_fixture(), GOLDEN)

    def test_every_retired_name_requires_a_negative_compiler_control(self):
        path = self.root / "scripts/facade_contract/check.py"
        original = path.read_text()
        for symbol in check.RETIRED_METHODS + check.RETIRED_TYPES + check.RETIRED_VARIANTS:
            with self.subTest(symbol=symbol):
                quoted = f'"{symbol}"'
                self.assertIn(quoted, original)
                path.write_text(original.replace(quoted, '"renamed_control"'))
                self.rejects("frame-only: retired name lacks a compiler control")
        path.write_text(original)
        self.assertEqual(self.run_fixture(), GOLDEN)

    def test_contraction_evidence_cannot_be_replaced_by_an_existing_unrelated_test(self):
        self.change_cell("PC-035", 7, "test [test_report_is_an_independent_byte_golden]"
                         "(../scripts/product_contract/test_check.py#test_report_is_an_independent_byte_golden)")
        self.rejects("frame-only: contraction evidence")

    def test_contraction_is_current_at_the_accepted_document_revision(self):
        self.change_cell("PC-035", 1, "HOST-OBLIGATION")
        self.rejects("frame-only: contraction is current")
        self.write_document(self.document.replace("Document revision: 34", "Document revision: 33"))
        self.rejects("frame-only: document revision")

    def test_retired_current_claims_are_not_hidden_by_valid_evidence_links(self):
        for claim in ("MUST retain sparse input staging.", "MUST hold a bound input's current connector value.",
                      "MUST attempt store write-back after execution."):
            self.change_cell("PC-007", 4, claim)
            self.rejects("frame-only: retired current claim")

    def test_release_promotion_cannot_drop_limitations_or_substitute_unrelated_evidence(self):
        self.change_cell("PC-040", 1, "HOST-OBLIGATION")
        self.rejects("release: fail-closed policy is current")
        self.change_cell("PC-040", 5, "No limitations.")
        self.rejects("release: no-N-1 and host-owned limitations")
        self.change_cell("PC-040", 7, "test [test_report_is_an_independent_byte_golden]"
                         "(../scripts/product_contract/test_check.py#test_report_is_an_independent_byte_golden)")
        self.rejects("release: host refusal")

    def test_native_exactness_is_current_with_retained_mutation_and_platform_evidence(self):
        _, _, rows = check.parse_document(self.document)
        row = next(row for row in rows if row.identifier == "PC-037")
        self.assertEqual(row.status, "CURRENT")
        self.assertEqual({name for name, _ in check.link_list(row.evidence[5:])}, {
            "native_linux_matrix_is_complete_and_exact",
            "every_signal_and_cell_reports_the_exact_finite_mutation",
            "one_flipped_bit_in_a_cell_or_only_its_repeat_fails_the_cross_cell_comparison",
            "every_corpus_sample_uses_exact_facade_comparison_and_rejects_mutations",
            "qualified_linux_signals_are_exact_and_other_targets_keep_the_aligned_band",
        })
        for boundary in ("macOS", "unqualified", "1e-12", "arbitrary-input", "Sim"):
            self.assertIn(boundary, row.limitation)


if __name__ == "__main__":
    unittest.main()
