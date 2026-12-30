"""Hold what the documentation says the nodes of a document, and a run state, cost to what the cost tests hold.

test_check_links.py imports the test class, so the documentation checks of each pull request run it.
A change of the page alone runs no Rust test, so the two are compared here (issue #1471).

The comparison reads from the tests their constants, each call of `assert_at_most` with what it
measures, that no figure is compared in another way, and that each test with such a call is a plain
`#[test]` that runs from its first line to its last. So a figure of the page is one that a named call
holds, and a ceiling cannot move, or a call lose it, on one side alone. A measured figure is at most 5%
under its ceiling, or one of EXACT. The table of the calls at a full run state is held in the same way to
the calls of `assert_arenas`. Both files must be modules of a test binary that the crate declares. The
sentences that keep a reader from taking a figure for a maximum are held word for word.

What it cannot see: whether a function the tests call builds or measures what its name says (a lighter
builder that keeps its published sizes passes), whether a label tells the truth about its document or
its call, a measured figure that is wrong by less than its room, a figure that another file holds or that
was measured by hand, and a sentence that contradicts the page without a new figure under the heading.
"""

from __future__ import annotations

import re
import tomllib
import unittest
from collections import Counter
from typing import NamedTuple

import stage as docs_stage

TESTS = "crates/oce-api/tests/cxf_node_cost.rs"
RUN_STATE = "crates/oce-api/tests/run_state_cost.rs"
BINARY = "crates/oce-api/tests/facade_allocation_census.rs"
MANIFEST = "crates/oce-api/Cargo.toml"
PAGE = "docs/host-responsibilities.md"

HEADING = "### What the nodes of a document cost"
TABLE_HEAD = ["| Document | Nodes | Cost | At most, bytes | Measured, bytes |",
              "| --- | --- | --- | ---: | ---: |"]


class Line(NamedTuple):
    """One line of the table; a name in braces is a constant of the tests."""

    document: str
    counts: str
    cost: str
    ceiling: str
    calls: tuple[str, ...]


EACH = "the read, for each node"
RELATIVE = "only a relative `@id`, refused"
EMPTY = "`{}`, refused for its missing `@id`"
BARE = "a small model, and nodes with only an `@id`"
BLOCKS = "`AddParameter` blocks of four nodes, in a chain"
ATTRIBUTED = "the same with a `unit`, `quantity`, `min` and `max` on each port"
BOXED = ("a small model, three empty terms, a `max` and a key no field models on each other node, and one "
         "`min` of {BOXED_MEMBERS_ZEROS} zeros")
LISTS = ("{REPEATED_LISTS[0]} lists of {REPEATED_LISTS[1]} `\"0\"`, which one block lists twice, refused in the "
         "resolver")
GAIN = ("a `TriggeredMovingMean` that fills the run state, a written {WIDE_GAIN[0]} × {WIDE_GAIN[1]} "
        "`MatrixGain` and {WIDE_GAIN_BLOCKS} `AddParameter` blocks, their inputs driven by one output with long "
        "labels")

LINES = (
    Line(EMPTY, "{NODE_COUNTS}", EACH, "BARE_NODE_CEILING",
         ('assert_at_most("{}", node_peak(empty_nodes, &NODE_COUNTS, false), BARE_NODE_CEILING)',)),
    Line(RELATIVE, "{NODE_COUNTS}", EACH, "BARE_NODE_CEILING",
         ('assert_at_most("a relative @id", node_peak(relative_ids, &NODE_COUNTS, false), BARE_NODE_CEILING)',)),
    Line(BARE, "{NODE_COUNTS}", EACH, "BARE_NODE_CEILING",
         ('assert_at_most("only an @id", node_peak(orphans, &NODE_COUNTS, true), BARE_NODE_CEILING)',)),
    Line(BLOCKS, "{CHAIN_COUNTS}", EACH, "BLOCK_NODE_CEILING",
         ('assert_at_most("blocks", node_peak(|n| chain(n, false), &CHAIN_COUNTS, true), BLOCK_NODE_CEILING)',)),
    Line(ATTRIBUTED, "{CHAIN_COUNTS}", EACH, "ATTRIBUTED_BLOCK_NODE_CEILING",
         ('assert_at_most("blocks with port attributes", node_peak(|n| chain(n, true), &CHAIN_COUNTS, true), '
          'ATTRIBUTED_BLOCK_NODE_CEILING)',)),
    Line(EMPTY, "{NODE_COUNTS_PAST_DOUBLING}", EACH, "BARE_NODE_PAST_DOUBLING_CEILING",
         ('assert_at_most("{}, past a doubling", node_peak(empty_nodes, &NODE_COUNTS_PAST_DOUBLING, false), '
          'BARE_NODE_PAST_DOUBLING_CEILING)',)),
    Line(RELATIVE, "{NODE_COUNTS_PAST_DOUBLING}", EACH, "BARE_NODE_PAST_DOUBLING_CEILING",
         ('assert_at_most("a relative @id, past a doubling", node_peak(relative_ids, '
          '&NODE_COUNTS_PAST_DOUBLING, false), BARE_NODE_PAST_DOUBLING_CEILING)',)),
    Line(BARE, "{NODE_COUNTS_PAST_DOUBLING}", EACH, "BARE_NODE_PAST_DOUBLING_CEILING",
         ('assert_at_most("only an @id, past a doubling", node_peak(orphans, &NODE_COUNTS_PAST_DOUBLING, true), '
          'BARE_NODE_PAST_DOUBLING_CEILING)',)),
    Line(BLOCKS, "{CHAIN_COUNTS_PAST_DOUBLING}", EACH, "BLOCK_NODE_PAST_DOUBLING_CEILING",
         ('assert_at_most("blocks, past a doubling", node_peak(|n| chain(n, false), '
          '&CHAIN_COUNTS_PAST_DOUBLING, true), BLOCK_NODE_PAST_DOUBLING_CEILING)',)),
    Line(ATTRIBUTED, "{CHAIN_COUNTS_PAST_DOUBLING}", EACH, "ATTRIBUTED_BLOCK_NODE_PAST_DOUBLING_CEILING",
         ('assert_at_most("blocks with port attributes, past a doubling", node_peak(|n| chain(n, true), '
          '&CHAIN_COUNTS_PAST_DOUBLING, true), ATTRIBUTED_BLOCK_NODE_PAST_DOUBLING_CEILING)',)),
    Line(BARE + ", or with only a relative one, refused", "{NODE_COUNTS[2]}", "the read, above its parse",
         "READ_ABOVE_PARSE_CEILING",
         ('assert_at_most("only an @id, the read above the parse", read_above_parse(&orphans(NODE_COUNTS[2])), '
          'READ_ABOVE_PARSE_CEILING)',
          'assert_at_most("a relative @id, the read above the parse", '
          'read_above_parse(&relative_ids(NODE_COUNTS[2])), READ_ABOVE_PARSE_CEILING)')),
    Line(BARE, "{BUDGET_NODES}", "the read", "BARE_BUDGET_READ_CEILING",
         ('assert_at_most("a budget of nodes with only an @id, read", read_peak(&orphans(BUDGET_NODES)), '
          'BARE_BUDGET_READ_CEILING)',)),
    Line(EMPTY, "{BUDGET_NODES}", "the read", "EMPTY_BUDGET_READ_CEILING",
         ('assert_at_most("a budget of {} nodes, refused", late_refusal_peak(&empty_nodes(BUDGET_NODES), '
          'DiagCode::MissingConnectorId), EMPTY_BUDGET_READ_CEILING)',)),
    Line("each per-node line above, and the small model at the node budget",
         "as in each line", "the load, above its read", "LOAD_ABOVE_READ_CEILING",
         ('assert_at_most("the load above the read", facade.bytes_max.saturating_sub(reader.bytes_max), '
          'LOAD_ABOVE_READ_CEILING)',
          'assert_at_most("a budget of nodes with only an @id, the load above the read", '
          'load_above_read(&orphans(BUDGET_NODES)), LOAD_ABOVE_READ_CEILING)')),
    Line(BOXED, "{BUDGET_NODES}", "the read, and the load", "BOXED_MEMBERS_CEILING",
         ('assert_at_most("boxed members, read", read_peak(&boxed_members()), BOXED_MEMBERS_CEILING)',
          'assert_at_most("boxed members, loaded", load_peak(&boxed_members()), BOXED_MEMBERS_CEILING)')),
    Line(LISTS, "{BUDGET_NODES}", "the read", "REPEATED_LISTS_CEILING",
         ('assert_at_most("repeated lists, refused", late_refusal_peak(&repeated_lists(), '
          'DiagCode::ResourceLimitExceeded), REPEATED_LISTS_CEILING)',)),
    Line(GAIN, "{BUDGET_NODES}", "the load", "WIDE_GAIN_CEILING",
         ('assert_at_most("a wide gain, loaded", load_peak(&wide_gain()), WIDE_GAIN_CEILING)',)),
    Line("past the budget by one node with only an `@id`, or 8 MiB of `{}`", "more than {BUDGET_NODES}",
         "the refusal", "REFUSAL_CEILING",
         ('assert_at_most("a node past the budget, refused", refusal_peak(&orphans(BUDGET_NODES + 1)), '
          'REFUSAL_CEILING)',
          'assert_at_most("8 MiB of {} nodes, refused", '
          'refusal_peak(&empty_nodes(oce_api::MAX_CXF_BYTES / 3 - 40)), REFUSAL_CEILING)')),
    Line("8 MiB of `{}` after one key that fills the rest, or one text under a key no field models, with an "
         "escape at each end", "more than {BUDGET_NODES}", "the refusal", "ESCAPED_REFUSAL_CEILING",
         ('assert_at_most("an escaped key, refused", refusal_peak(&filled(r#"{"\\u0041"#, "a", '
          '&then_past_the_budget(r#"\\u0041":0}"#))), ESCAPED_REFUSAL_CEILING)',
          'assert_at_most("an escaped text under a key no field models, refused", '
          'refusal_peak(&filled(r#"{"k":"\\u0041"#, "a", &then_past_the_budget(r#"\\u0041"}"#))), '
          'ESCAPED_REFUSAL_CEILING)')),
    Line("8 MiB of one key with an escape at each end, then a list of {LISTED_PAST} in a `min`", "1",
         "the refusal", "ESCAPED_LIST_REFUSAL_CEILING",
         ('assert_at_most("an escaped key, refused for the list budget", refusal_peak(&filled(r#"{"\\u0041"#, '
          '"a", &then_a_list(r#"\\u0041":0"#, "S231:min", LISTED_PAST))), ESCAPED_LIST_REFUSAL_CEILING)',)),
    Line("8 MiB of one key with an escape at each end, then a list of {JSON_PAST} under a key no field models",
         "1", "the refusal", "ESCAPED_REFUSAL_CEILING",
         ('assert_at_most("an escaped key, refused for the plain-JSON budget", '
          'refusal_peak(&filled(r#"{"\\u0041"#, "a", &then_a_list(r#"\\u0041":0"#, "k", JSON_PAST))), '
          'ESCAPED_REFUSAL_CEILING)',)),
    Line("8 MiB of `{}` after one number that fills the rest, under a key no field models",
         "more than {BUDGET_NODES}", "the refusal", "LONG_NUMBER_REFUSAL_CEILING",
         ('assert_at_most("a long number, refused", refusal_peak(&filled(r#"{"k":1."#, "1", '
          '&then_past_the_budget("}"))), LONG_NUMBER_REFUSAL_CEILING)',)),
    Line("{NESTED_LISTS} lists nested in each other as an `@id`, then `{}`", "more than {BUDGET_NODES}",
         "the refusal", "NESTED_REFUSAL_CEILING",
         ('assert_at_most("nested lists in an @id, refused", refusal_peak(&nested_id()), '
          'NESTED_REFUSAL_CEILING)',)),
)

# The other lines that say what the tests hold, each whole.
NODES_TERM = ("| Nodes | {NODE_ARRAY_PEAK} bytes while the node array grows to the node budget, {NODES_HELD} once read "
              "(66,060,288 and 44,040,192 before issue #875) | measured at the budget |")

# The start of the row on the node budget, and every figure of it and of the text around the table
# that is no constant of the tests. A new figure there is a claim: hold it with a test and publish it
# in the table, or, when it is history or a fact of another kind, add it here.
ROW_START = ("| Nodes of one document's `@graph` (`oce_cxf::import_cxf`, so both facade load entry points) | "
             "{BUDGET_NODES} (`oce_cxf::MAX_DOCUMENT_NODES`, issue #808).")
ROW_TEXT = ("A node is held whole whatever it writes, {NODE_BYTES} bytes (",
            "at most (2^15 + 2^16) × {NODE_BYTES} bytes, {NODE_ARRAY_PEAK}, ")
ROW_OTHERS = "672 1,120 1,082 114 200 353 684 140 8 59,500 128 8 2.8 3.1 7.8 8 127"
TEXT_OTHERS = ("64 2026 12 30 32 200 8 2026 12 30 214,081,621 292,943,618 64 201,059,411 "
               "292,943,618 499,881,747 206,938,129 2026 12 30")
# The measured figures that are not close under their ceiling, each exact.
EXACT = {"READ_ABOVE_PARSE_CEILING": 0, "LOAD_ABOVE_READ_CEILING": 0, "REFUSAL_CEILING": 424}
# The sentences that say what the table is not, and what a refusal can cost.
SENTENCES = (
    "These lines are examples and no maximum: no test holds an upper bound for every document that the "
    "budgets admit.",
    "Three budgets are counted before the parse: the nodes, the elements of the lists in modeled properties, "
    "and the values held as plain JSON. A document past one of these three is refused before a node is built.",
    "The count fills that buffer in three cases: a key or a text with an escape (such as `\\u0041`), a number too "
    "long for 64 bits, and the nesting of a value it skips.",
    "The buffer grows by doubling, so such a refusal can cost up to about three times the longest text, number "
    "or nesting run. Any later refusal costs what the read or the load reached before it:",
    "A read is `oce_cxf::import_cxf` and a load is `Engine::load_cxf`, which includes the read, into an engine "
    "that holds no program.",
    "The owner's target of 200 MB for a peak (issue #864) is not met.",
    "**What to plan by.** Give the process that loads documents a memory limit of its own, and accept no larger "
    "documents than your models need (`Engine::set_cxf_byte_limit`).",
    "no test holds it. Set the memory limit of the process for both programs.",
)
# The sentences elsewhere on the page that say the same.
PAGE_SENTENCES = (
    "It stands, and it is not met: later searches saw [higher peaks](#what-the-nodes-of-a-document-cost).",
    "| No test holds an upper bound for every document. [What the nodes of a document cost]",
)

# The table of the calls at a full run state: a line for each call of `assert_arenas`, in their order.
STATE_HEAD = ["| Call | Checked: adds | in all | Reference: adds | in all |",
              "| --- | ---: | ---: | ---: | ---: |"]
FIRST_LOAD = "a load into an engine that holds no program"
ARENA_MIB = 32
ARENAS = re.compile(r'assert_arenas\(mode, "([^"]+)", \w+\.bytes_max, \[(\d), (\d)\]\);')
STATE_HELPER = (
    "const ARENA: u64 = oce_graph::MAX_STATE_WORDS as u64 * 8;",
    'fn assert_arenas(mode: ExecutionMode, call: &str, peak: u64, arenas: [u64; 2]) { '
    'let wanted = ARENA * arenas[usize::from(mode == ExecutionMode::Reference)]; '
    'println!("measured: {mode:?}, {call}: {peak}"); '
    'let about = wanted.saturating_sub(1_024)..=wanted + 256 * 1_024; '
    'assert!(about.contains(&peak), "{mode:?}, {call}: {peak}, not about {wanted}"); }',
    # What the first load keeps is what it peaked at, and a dropped engine keeps nothing.
    'let held = u64::try_from(first.bytes_current).expect("held"); '
    'assert!(first.bytes_max - held < 64 * 1_024, "held {held}");',
    'let left = held.saturating_add_signed(dropped.bytes_current); assert!(left < 64 * 1_024, "{left} left");',
)
STATE_TESTS = tuple(
    f"#[test] fn the_calls_that_{what}_cost_their_arenas_in_{mode.lower()}_execution() "
    f"{{ {function}(ExecutionMode::{mode}); }}"
    for what, function in (("build_a_program", "assert_program_costs"), ("copy_the_state", "assert_state_costs"))
    for mode in ("Checked", "Reference"))

HELPER = ('fn assert_at_most(what: &str, measured: u64, ceiling: u64) { '
          'println!("measured: {what}: {measured} of {ceiling}"); '
          'assert!(measured <= ceiling, "{what}: {measured}, past {ceiling}"); }')
NODE_SIZE = ('#[test] #[cfg(target_pointer_width = "64")] fn a_node_is_held_in_496_bytes() { '
             'assert_eq!(std::mem::size_of::<oce_cxf::Node>() as u64, NODE_BYTES); }')
DERIVATIONS = (
    "BUDGET_NODES == MAX_DOCUMENT_NODES",
    "NODES_HELD == BUDGET_NODES as u64 * NODE_BYTES",
    "NODE_ARRAY_PEAK == NODES_HELD / 2 + NODES_HELD",
    "BARE_BUDGET_READ_CEILING == NODE_ARRAY_PEAK + 1_024 * 1_024",
    "EMPTY_BUDGET_READ_CEILING == NODES_HELD + 22 * 1_024 * 1_024",
    "BOXED_MEMBERS_ZEROS == oce_cxf::MAX_DOCUMENT_LIST_ELEMENTS - 100",
    "LISTED_PAST == oce_cxf::MAX_DOCUMENT_LIST_ELEMENTS + 1",
    "JSON_PAST == oce_cxf::MAX_DOCUMENT_JSON_VALUES + 1",
    "ESCAPED_REFUSAL_CEILING == 3 * oce_api::MAX_CXF_BYTES as u64 + REFUSAL_CEILING",
)
# Constants of the tests that are no figure of the page.
UNPUBLISHED = {"CONTEXT", "MODEL_NODES"}

COMMENT_OR_STRING = re.compile(r'r(#*)".*?"\1|"(?:\\.|[^"\\])*"|//[^\n]*|/\*.*?\*/', re.DOTALL)
CONSTANT = re.compile(r"\b(?:const|static)\s+(?:mut\s+)?(\w+)\s*:\s*([^=]+?)\s*=\s*([^;]*);")
COMPARISON = re.compile(r" (?:<=|>=|<|>) |\.\.=|\.(?:contains|min|clamp|cmp|partial_cmp|lt|le|gt|ge)\(")
FIGURE = re.compile(r"(?<![#\w])\d(?:[\d,]*\d)?(?:\.\d+)?")


def squash(text: str) -> str:
    """`text` on one line, without the line breaks and the trailing commas of a wrapped call."""
    text = re.sub(r"\s+", " ", text)
    return re.sub(r",? \)", ")", text.replace("( ", "("))


def calls_of(code: str, name: str) -> list[str]:
    """Each call of `name`, with its arguments."""
    found = []
    for match in re.finditer(rf"\b{name}\(", code):
        depth, end = 1, match.end()
        while depth and end < len(code):
            depth += {"(": 1, ")": -1}.get(code[end], 0)
            end += 1
        found.append(code[match.start():end])
    return found


def held_test_mistakes(code: str) -> list[str]:
    """Where a test that holds a figure may not run, or not to its end. `code` has no strings."""
    mistakes = [f"{TESTS} has {found[0]}, so a test may not run" for found in
                re.finditer(r"\b(?:ignore|cfg|cfg_attr|should_panic)\b", code)]
    functions = list(re.finditer(r"((?:#\[[^\]]*\] )*)(?:\w+ )?fn (\w+)", code))
    for at, function in enumerate(functions):
        end = functions[at + 1].start() if at + 1 < len(functions) else len(code)
        body = code[function.end():end]
        # node_peak asserts for the tests that call it.
        if "assert_at_most(" not in body or function[2] == "node_peak":
            continue
        if function[1] != "#[test] ":
            mistakes.append(f"{TESTS} does not run {function[2]} as a plain #[test]: {function[1]}")
        for found in re.finditer(r"\b(?:if|match|while|for|loop|return)\b|\?|#\[|\|\|", body):
            mistakes.append(f"{TESTS} may leave {function[2]} before its end: {found[0]}")
    return mistakes


def in_words(figures: list[int]) -> str:
    """`[1, 2, 3000]` as "1, 2 and 3,000"."""
    texts = [f"{figure:,}" for figure in figures]
    return " and ".join([", ".join(texts[:-1]), texts[-1]] if len(texts) > 1 else texts)


def read_tests(source: str) -> tuple[dict[str, list[int]], list[str]]:
    """The published constants of the tests, and what is wrong with how the tests hold them."""
    mistakes = []
    code = COMMENT_OR_STRING.sub(lambda found: " " if found[0].startswith("/") else found[0], source)
    values: dict[str, list[int]] = {}
    for name, kind, value in CONSTANT.findall(code):
        if name in UNPUBLISHED or name == "_":
            continue
        numbers = re.fullmatch(r"\[?([0-9][0-9_]*(?:, [0-9][0-9_]*)*)\]?", value.strip())
        if name in values:
            mistakes.append(f"{TESTS} declares {name} twice")
        elif not numbers:
            mistakes.append(f"{name} of {TESTS} is not written as plain numbers: {value.strip()}")
        values[name] = [int(number) for number in numbers[1].split(", ")] if numbers else [0]
    code = squash(code)
    for text in DERIVATIONS:
        if code.count(f"const _: () = assert!({text});") != 1:
            mistakes.append(f"{TESTS} does not check once, as a constant: {text}")
    for text in (HELPER, NODE_SIZE):
        if code.count(text) != 1:
            mistakes.append(f"{TESTS} does not say once: {text}")
        code = code.replace(text, " ")
    code = CONSTANT.sub(" ", code)
    mistakes += held_test_mistakes(re.sub(r'r(#*)".*?"\1|"(?:\\.|[^"\\])*"', '""', code))
    expected = Counter(call for line in LINES for call in line.calls)
    found = Counter(calls_of(code, "assert_at_most"))
    mistakes += [f"{TESTS} has {found[call]} of {expected[call]} calls: {call}"
                 for call in expected if found[call] != expected[call]]
    mistakes += [f"{TESTS} has a call the page does not publish (LINES of {__name__}): {call}"
                 for call in found if call not in expected]
    for call in found:
        code = code.replace(call, " ")
    code = re.sub(r'r(#*)".*?"\1|"(?:\\.|[^"\\])*"', '""', code)
    ceilings = "|".join(name for name in values if name.endswith(("CEILING", "PEAK", "HELD")))
    for left in re.finditer(rf"\b(?:{ceilings or 'NONE'})\b", code):
        mistakes.append(f"{TESTS} uses {left[0]} outside a call of assert_at_most")
    for left in COMPARISON.finditer(code):
        around = code[max(0, left.start() - 40):left.end() + 40]
        mistakes.append(f"{TESTS} compares outside assert_at_most: {around.strip()}")
    return values, mistakes


def without_comments(source: str) -> str:
    """`source` without its comments, on one line."""
    return squash(COMMENT_OR_STRING.sub(lambda found: " " if found[0].startswith("/") else found[0], source))


def binary_mistakes(binary: str, manifest: str) -> list[str]:
    """Where the test binary may not hold the two files of cost tests. The crate has `autotests = false`."""
    name = BINARY.rpartition("/")[2].removesuffix(".rs")
    declared = [test for test in tomllib.loads(manifest).get("test", []) if test.get("name") == name]
    mistakes = []
    if declared != [{"name": name, "path": f"tests/{name}.rs"}]:
        mistakes.append(f"{MANIFEST} does not declare the test {name} once, with its name and path alone")
    code = without_comments(binary)
    if "#![" in code:
        mistakes.append(f"{BINARY} has an attribute for the whole file")
    for module in (path.rpartition("/")[2].removesuffix(".rs") for path in (TESTS, RUN_STATE)):
        # The item before ends in `;` or `}`, so the module has no attribute.
        if len(re.findall(rf"\bmod {module}\b", code)) != 1 or not re.search(rf"[;}}] mod {module};", code):
            mistakes.append(f"{BINARY} does not have the plain line once: mod {module};")
    return mistakes


def run_state_mistakes(source: str, page: str) -> list[str]:
    """Where the page, without what a reader does not see, and the tests of a full run state differ."""
    code = without_comments(source)
    calls = [(call, int(checked), int(reference)) for call, checked, reference in ARENAS.findall(code)]
    held = next(((checked, reference) for call, checked, reference in calls if call == FIRST_LOAD), (0, 0))
    mistakes = [f"{RUN_STATE} does not say once: {text}" for text in (*STATE_HELPER, *STATE_TESTS)
                if code.count(text) != 1]
    for text in (*STATE_HELPER, *STATE_TESTS):
        code = code.replace(text, " ")
    if len(calls) != len(calls_of(code, "assert_arenas")) or len({call for call, *_ in calls}) != len(calls):
        mistakes.append(f"{RUN_STATE} has a call of assert_arenas that is not written as {ARENAS.pattern}, or twice")
    code = re.sub(r'r(#*)".*?"\1|"(?:\\.|[^"\\])*"', '""', code)
    for found in re.finditer(r"\b(?:if|match|while|for|loop|return|cfg|ignore|should_panic)\b|\?|#\[", code):
        mistakes.append(f"{RUN_STATE} may leave a test out, or before its end: {found[0]}")

    def mib(arenas: int) -> str:
        return f"{arenas * ARENA_MIB} MiB"

    wanted = [*STATE_HEAD]
    most = 0
    for call, *arenas in calls:
        in_all = [adds if call == FIRST_LOAD else adds + kept for adds, kept in zip(arenas, held)]
        most = max(most, in_all[0])
        wanted.append(f"| {call} | {mib(arenas[0])} | {mib(in_all[0])} | {mib(arenas[1])} | {mib(in_all[1])} |")
    lines = page.splitlines()
    start = lines.index(STATE_HEAD[0]) if lines.count(STATE_HEAD[0]) == 1 else len(lines)
    shown = [line for line in lines[start:start + len(wanted) + 1] if line.startswith("|")]
    if shown != wanted:
        mistakes.append(f"{PAGE} does not have this table of calls once, alone:\n" + "\n".join(wanted))
    text = " ".join(page.split())
    for sentence in (
        f"So a loaded program holds up to 32 MiB of constructed words and {mib(held[0])} of state words, or "
        f"{mib(held[1])} of state words in Reference execution.",
        "So a host that restores a state from before the first frame and still has the snapshot in hand reaches "
        f"{mib(most + 1)} of state words in checked execution.",
        "`run_state_cost.rs` holds each line, to within 256 KiB.",
        "These are bounds from the budgets, not measurements of the calls (issue #722).",
    ):
        if text.count(sentence) != 1:
            mistakes.append(f"{PAGE} does not say once: {sentence}")
    return mistakes


def read(path: str) -> str:
    return (docs_stage.repository_root() / path).read_text(encoding="utf-8")


def node_cost_mistakes(source: str, page: str, run_state: str | None = None, binary: str | None = None,
                       manifest: str | None = None) -> list[str]:
    """Where the page and the cost tests differ. A file that is not given is read from the repository."""
    values, mistakes = read_tests(source)
    mistakes += binary_mistakes(read(BINARY) if binary is None else binary,
                                read(MANIFEST) if manifest is None else manifest)
    used = {"BUDGET_NODES"}

    def fill(text: str) -> str:
        def value(match: re.Match[str]) -> str:
            used.add(match[1])
            figures = values.get(match[1], [0])
            return in_words([figures[int(match[2])]] if match[2] else figures)
        return re.sub(r"\{([A-Z_]+)(?:\[(\d)\])?\}", value, text)

    # What a reader does not see is not published.
    page = re.sub(r"<!--.*?(?:-->|\Z)", "", page, flags=re.DOTALL)
    page = re.sub(r"^(```|~~~).*?^\1\s*$", "", page, flags=re.DOTALL | re.MULTILINE)
    lines = page.splitlines()
    mistakes += run_state_mistakes(read(RUN_STATE) if run_state is None else run_state, page)
    whole = " ".join(page.split())
    mistakes += [f"{PAGE} does not say once: {sentence}" for sentence in PAGE_SENTENCES if whole.count(sentence) != 1]

    if lines.count(HEADING) != 1:
        return [*mistakes, f"{PAGE} does not have the heading once: {HEADING}"]
    start = lines.index(HEADING) + 1
    end = next((at for at in range(start, len(lines)) if re.match(r"#{1,3} ", lines[at])), len(lines))
    table = [line for line in lines[start:end] if line.lstrip().startswith("|")]
    text = " ".join(line for line in lines[start:end] if not line.lstrip().startswith("|"))

    wanted = []
    for line in LINES:
        ceiling = values.get(line.ceiling, [0])[0]
        least = EXACT.get(line.ceiling, -(-ceiling * 95 // 100))
        most = EXACT.get(line.ceiling, ceiling)
        wanted.append((fill(f"| {line.document} | {line.counts} | {line.cost} | {{{line.ceiling}}} | "), least, most))
    if table[:2] != TABLE_HEAD or len(table) != len(wanted) + 2:
        mistakes.append(f"the table of {PAGE} has not its two head lines and {len(wanted)} lines, one for each of LINES")
    for (beginning, least, most), shown in zip(wanted, table[2:]):
        measured = re.fullmatch(r"([\d,]+) \|", shown.removeprefix(beginning))
        if not shown.startswith(beginning) or not measured:
            mistakes.append(f"{PAGE} says: {shown}\nthe tests hold: {beginning}")
        elif not least <= int(measured[1].replace(",", "")) <= most:
            mistakes.append(f"{PAGE} gives a measured figure that is not from {least:,} to {most:,}: {shown}")

    mistakes += [f"the text under {HEADING!r} of {PAGE} does not say once: {sentence}"
                 for sentence in SENTENCES if text.count(sentence) != 1]
    rows = [line for line in lines if line.startswith(ROW_START.partition(" | ")[0])]
    row = rows[0] if len(rows) == 1 else ""
    for expected in (ROW_START, *ROW_TEXT):
        if row.count(fill(expected)) != 1:
            mistakes.append(f"the row of {PAGE} on the node budget does not say once: {fill(expected)}")
    if lines.count(fill(NODES_TERM)) != 1:
        mistakes.append(f"{PAGE} does not have the line once: {fill(NODES_TERM)}")
    for where, shown, others in (
        ("the row on the node budget", row, " ".join(fill(part) for part in (ROW_START, *ROW_TEXT)) + " " + ROW_OTHERS),
        (f"the text under {HEADING!r}", text, fill("{BUDGET_NODES} ") + TEXT_OTHERS),
    ):
        # The figures inside the pinned sentences count once, from the sentences.
        known, seen = Counter(FIGURE.findall(others)), Counter(FIGURE.findall(shown))
        for figure in sorted((seen - known) + (known - seen)):
            mistakes.append(f"{where} of {PAGE} has the figure {figure} {seen[figure]} times, not {known[figure]}: "
                            f"see ROW_OTHERS and TEXT_OTHERS in {__name__}")

    mistakes += [f"{name} of {TESTS} is not published by {PAGE}" for name in values if name not in used]
    mistakes += [f"{TESTS} does not declare {name}" for name in sorted(used - values.keys())]
    return mistakes


class NodeCostFigures(unittest.TestCase):
    """The page publishes what the tests hold, and the comparison sees each side move."""

    def setUp(self) -> None:
        self.source = read(TESTS)
        self.page = read(PAGE)

    def test_the_page_says_what_the_tests_hold(self) -> None:
        found = node_cost_mistakes(self.source, self.page)
        self.assertFalse(found, "\n" + "\n".join(found))

    def require_agreement(self) -> None:
        """The controls change one side of an agreeing pair; a real difference fails the test above."""
        if node_cost_mistakes(self.source, self.page):
            self.skipTest("the page and the tests differ already")

    def test_each_constant_changed_in_the_tests_is_reported(self) -> None:
        self.require_agreement()
        values, _ = read_tests(self.source)
        for name in values:
            changed, count = re.subn(rf"(const {name}: [^=]+= \[?)([0-9_]+)", r"\g<1>9_\2", self.source)
            with self.subTest(name=name):
                self.assertEqual(count, 1)
                self.assertTrue(node_cost_mistakes(changed, self.page))

    def test_each_figure_changed_on_the_page_is_reported(self) -> None:
        self.require_agreement()
        lines = self.page.splitlines()
        for at, line in enumerate(lines):
            if not any(line.startswith(f"| {spec.document} | ") for spec in LINES):
                continue
            for cell, text in enumerate(line.split("|")):
                if FIGURE.search(text):
                    cells = line.split("|")
                    cells[cell] = FIGURE.sub("7", text, count=1)
                    changed = "\n".join([*lines[:at], "|".join(cells), *lines[at + 1:]])
                    with self.subTest(line=line[:60], cell=cell):
                        self.assertTrue(node_cost_mistakes(self.source, changed))

    def test_a_test_that_stops_holding_its_ceiling_is_reported(self) -> None:
        self.require_agreement()
        budget = "        BARE_BUDGET_READ_CEILING,"
        held = "#[test]\nfn the_load_of_a_model_that_outweighs_its_document_stays_under_its_ceiling() {\n"
        name_of = held.removeprefix("#[test]\n")
        end = self.source + "\n"
        for name, changed in {
            "an inline number": self.source.replace(budget, "        60_000_000,"),
            "a ceiling and more": self.source.replace("        BARE_NODE_CEILING,", "        BARE_NODE_CEILING + 300,", 1),
            "a ceiling times four": self.source.replace("        REFUSAL_CEILING,", "        REFUSAL_CEILING * 4,", 1),
            "twice a ceiling": self.source.replace("            LOAD_ABOVE_READ_CEILING,",
                                                   "            2 * LOAD_ABOVE_READ_CEILING,"),
            "a weaker helper": self.source.replace("assert!(measured <= ceiling,", "assert!(measured <= 2 * ceiling,"),
            "a call in a comment": self.source.replace("    assert_at_most(\n        \"a wide gain, loaded\",",
                                                       "    // assert_at_most(\n        \"a wide gain, loaded\","),
            "a load measured by the read": self.source.replace("load_peak(&wide_gain())", "read_peak(&wide_gain())"),
            "smaller counts": self.source.replace("node_peak(empty_nodes, &NODE_COUNTS, false)",
                                                  "node_peak(empty_nodes, &[100, 200], false)"),
            "a comparison of its own": end + "fn f(x: u64) { assert!(x <= 60_000_000); }\n",
            "a range": end + "fn f(x: u64) { assert!(matches!(x, 0..=9_000)); }\n",
            "a new `u64`": end + "const NEW_CEILING: u64 = 9;\n",
            "a new `usize`": end + "const NEW_CEILING: usize = 9;\n",
            "a `static`": end + "static NEW_CEILING: u64 = 9;\n",
            "an expression": self.source.replace("u64 = 1_260;", "u64 = 1_200 + 60;"),
            "a derivation dropped": self.source.replace("const _: () = assert!(BUDGET_NODES == MAX_DOCUMENT_NODES);", ""),
            "an ignored test": self.source.replace(held, "#[test]\n#[ignore]\n" + name_of),
            "a test ignored for a reason": self.source.replace(held, '#[test]\n#[ignore = "slow"]\n' + name_of),
            "a test ignored in debug": self.source.replace(
                held, "#[test]\n#[cfg_attr(debug_assertions, ignore)]\n" + name_of),
            "a test compiled in release": self.source.replace(
                held, "#[test]\n#[cfg(not(debug_assertions))]\n" + name_of),
            "a test that must panic": self.source.replace(held, "#[test]\n#[should_panic]\n" + name_of),
            "a test without its attribute": self.source.replace(held, "#[allow(dead_code)]\n" + name_of),
            "a file compiled out": "#![cfg(any())]\n" + self.source,
            "a call compiled out": self.source.replace(held, held + "    #[cfg(any())]\n"),
            "an early return": self.source.replace(held, held + "    if true {\n        return;\n    }\n"),
        }.items():
            with self.subTest(name=name):
                self.assertNotEqual(changed, self.source)
                self.assertTrue(node_cost_mistakes(changed, self.page))

    def test_a_claim_the_tests_do_not_hold_is_reported(self) -> None:
        self.require_agreement()
        table = self.page[self.page.index(TABLE_HEAD[0]):]
        table = table[:table.index("\n\n")]
        last = table.splitlines()[-1]
        row = next(line for line in self.page.splitlines() if line.startswith("| Nodes of one document's"))
        for name, old, new in (
            ("another figure in the row", "A node is held whole", "A node costs at most 900 bytes. A node is held whole"),
            ("another figure under the heading", HEADING + "\n", HEADING + "\n\nA node costs 900 bytes.\n"),
            ("another line of the table", last, last + "\n| any | 1 | the read | 9 | 9 |"),
            ("examples said to be a maximum", "examples and no maximum", "the maximum"),
            ("no bound said to be one", "no test holds an\nupper bound", "a test holds an\nupper bound"),
            ("a measured figure far under its ceiling", "296,000,000 | 292,943,618", "296,000,000 | 92,943,618"),
            ("three budgets said to be all", "Three budgets are counted", "All budgets are counted"),
            ("three cases said to be two", "in three cases", "in two cases"),
            ("the target said to be met", "(issue #864) is not met", "(issue #864) is met"),
            ("the target said to be met elsewhere", "It stands, and it is not met", "It stands, and it is met"),
            ("a figure of the reload", "499,881,747", "299,881,747"),
            ("three times said to be twice", "about three times the longest", "about twice the longest"),
            ("a line removed", last + "\n", ""),
            ("the table in a comment", table, f"<!--\n{table}\n-->"),
            ("the row in a comment", row, f"<!--\n{row}\n-->"),
            ("the row in a comment on its line", row, f"<!-- {row} -->"),
            ("the table in a code block", table, f"```text\n{table}\n```"),
            ("the row's limit", "| 65,536 (`oce_cxf::MAX_DOCUMENT_NODES`", "| 99,999 (`oce_cxf::MAX_DOCUMENT_NODES`"),
            ("the term's figure", "| Nodes | 48,758,784 bytes", "| Nodes | 1 bytes"),
            ("the term's other figure", "32,505,856 once read", "32,505,857 once read"),
        ):
            with self.subTest(name=name):
                self.assertEqual(self.page.count(old), 1, old[:80])
                self.assertTrue(node_cost_mistakes(self.source, self.page.replace(old, new)))

    def test_a_change_of_the_run_state_or_of_the_binary_is_reported(self) -> None:
        self.require_agreement()
        files = {"page": self.page, "run_state": read(RUN_STATE), "binary": read(BINARY), "manifest": read(MANIFEST)}
        changes = [
            ("page", "constructed words and 64 MiB of state words", "constructed words and 32 MiB of state words"),
            ("page", "reaches 160 MiB of state words", "reaches 96 MiB of state words"),
            ("page", STATE_HEAD[0], STATE_HEAD[0].replace("adds", "in all")),
            ("run_state", "ARENA: u64 = ", "ARENA: u64 = 2 * "),
            ("run_state", "..=wanted + 256", "..=wanted + 256_000"),
            ("run_state", "first.bytes_max - held < 64", "first.bytes_max - held < 64_000_000"),
            ("run_state", " assert_state_costs(ExecutionMode::Reference);", " assert_state_costs(ExecutionMode::Checked);"),
            ("run_state", "#[test]\nfn the_calls_that_copy_the_state_cost_their_arenas_in_checked",
             "#[test]\n#[ignore]\nfn the_calls_that_copy_the_state_cost_their_arenas_in_checked"),
            ("run_state", "    load(&mut engine);\n    let unstarted", "    if true { return; }\n    let unstarted"),
            ("binary", "mod cxf_node_cost;\n", ""),
            ("binary", "mod run_state_cost;\n", ""),
            ("binary", "mod run_state_cost;\n", "// mod run_state_cost;\n"),
            ("binary", "mod run_state_cost;\n", "#[cfg(any())]\nmod run_state_cost;\n"),
            ("manifest", 'name = "facade_allocation_census"\n', 'name = "facade_allocation_census"\ntest = false\n'),
            ("manifest", 'path = "tests/facade_allocation_census.rs"', 'path = "tests/facade.rs"'),
        ]
        rows = [line for line in self.page[self.page.index(STATE_HEAD[0]):].partition("\n\n")[0].splitlines()[2:]]
        changes += [("page", row + "\n", "") for row in rows]
        for row in rows:
            for cell in range(2, 6):
                cells = row.split("|")
                cells[cell] = " 7 MiB "
                changes.append(("page", row, "|".join(cells)))
        calls = re.findall(r"(?:, |        )\[\d, \d\](?:\);|,\n)", files["run_state"])
        self.assertEqual(len(calls), len(rows))
        for name, old, new in changes:
            with self.subTest(file=name, old=old[:60], new=new[:60]):
                self.assertEqual(files[name].count(old), 1)
                changed = files | {name: files[name].replace(old, new)}
                self.assertTrue(binary_mistakes(changed["binary"], changed["manifest"])
                                or run_state_mistakes(changed["run_state"], changed["page"]))
        for at in range(len(rows)):
            for mode in (0, 1):
                found = list(re.finditer(r"\[(\d), (\d)\]", files["run_state"]))[at]
                arenas = [found[1], found[2]]
                arenas[mode] = "3"
                before, after = files["run_state"][:found.start()], files["run_state"][found.end():]
                with self.subTest(call=at, mode=mode):
                    self.assertTrue(run_state_mistakes(f"{before}[{', '.join(arenas)}]{after}", self.page))
        # The comparison of the pull request asks both.
        self.assertTrue(node_cost_mistakes(self.source, self.page, files["run_state"].replace("[2, 1]", "[1, 1]")))
        self.assertTrue(node_cost_mistakes(self.source, self.page, binary=""))
