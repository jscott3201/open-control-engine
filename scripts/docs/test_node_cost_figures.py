"""Hold what the documentation says a document, its nodes and a run state cost to what the cost tests hold.

test_check_links.py imports the test class, so the documentation checks of each pull request run it.
A change of the page alone runs no Rust test, so the two are compared here (issues #1471 and #1502).

Each of the two sections, BOUND and NODES, has its file of tests. The comparison reads from the tests
their constants, each call that holds a figure with what it measures, that no figure is compared in
another way, and that each test with such a call is a plain `#[test]` that runs from its first line to
its last. So a figure of the page is one that a named call holds, and a ceiling cannot move, or a call
lose it, on one side alone. A measured figure is at most 5% under its ceiling, or one of EXACT. The terms
of the bound are held to their constants, and those to the formula that the tests check each by. The table
of the calls at a full run state is held in the same way to the calls of `assert_arenas`. The files must be
modules of a test binary that the crate declares. The sentences that keep a reader from taking a figure for
a maximum, or an argued bound for a measured one, are held word for word.

What it cannot see: whether the argument of the bound is right, whether a function the tests call builds
or measures what its name says (a lighter builder that keeps its published sizes passes), whether a label
tells the truth about its document or its call, a measured figure that is wrong by less than its room, a
figure that another file holds or that was measured by hand, and a sentence that contradicts the page
without a new figure under the heading.
"""

from __future__ import annotations

import re
import tomllib
import unittest
from collections import Counter
from typing import Iterable, NamedTuple

import stage as docs_stage

RUN_STATE = "crates/oce-api/tests/run_state_cost.rs"
BINARY = "crates/oce-api/tests/facade_allocation_census.rs"
MANIFEST = "crates/oce-api/Cargo.toml"
PAGE = "docs/host-responsibilities.md"



class Line(NamedTuple):
    """One line of a table of documents; a name in braces is a constant of the tests."""

    document: str
    second: str
    cost: str
    ceiling: str
    calls: tuple[str, ...]


class Section(NamedTuple):
    """A section of the page, and the file of tests that holds its figures."""

    tests: str
    heading: str
    # The lines of the tables before the table of documents, each whole.
    tables: tuple[str, ...]
    # The second column of the table of documents, and its lines.
    second: str
    lines: tuple[Line, ...]
    # The functions whose calls hold a figure, and the calls that hold one the page does not give.
    holders: tuple[str, ...]
    other_calls: tuple[str, ...]
    # What the tests must say once, each whole, and the constants they must check, each once.
    code: tuple[str, ...]
    derivations: tuple[str, ...]
    # The constants of the tests that are no figure of the page.
    unpublished: frozenset[str]
    # The sentences held word for word, and the figures of the rest of the text.
    sentences: tuple[str, ...]
    others: str

    def head(self) -> list[str]:
        return [f"| Document | {self.second} | Cost | At most, bytes | Measured, bytes |",
                "| --- | --- | --- | ---: | ---: |"]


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

NODE_LINES = (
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
# The measured figures that are not close under their ceiling, each exact.
EXACT = {"READ_ABOVE_PARSE_CEILING": 0, "LOAD_ABOVE_READ_CEILING": 0, "REFUSAL_CEILING": 424}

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

ASSERT_AT_MOST = ('pub(crate) fn assert_at_most(what: &str, measured: u64, ceiling: u64) { '
                  'println!("measured: {what}: {measured} of {ceiling}"); '
                  'assert!(measured <= ceiling, "{what}: {measured}, past {ceiling}"); }')

NODES = Section(
    tests="crates/oce-api/tests/cxf_node_cost.rs",
    heading="### What the nodes of a document cost",
    tables=(),
    second="Nodes",
    lines=NODE_LINES,
    holders=("assert_at_most",),
    other_calls=(),
    code=(
        ASSERT_AT_MOST,
        '#[test] #[cfg(target_pointer_width = "64")] fn a_node_is_held_in_496_bytes() { '
        'assert_eq!(std::mem::size_of::<oce_cxf::Node>() as u64, NODE_BYTES); }',
    ),
    derivations=(
        "BUDGET_NODES == MAX_DOCUMENT_NODES",
        "NODES_HELD == BUDGET_NODES as u64 * NODE_BYTES",
        "NODE_ARRAY_PEAK == NODES_HELD / 2 + NODES_HELD",
        "BARE_BUDGET_READ_CEILING == NODE_ARRAY_PEAK + 1_024 * 1_024",
        "EMPTY_BUDGET_READ_CEILING == NODES_HELD + 22 * 1_024 * 1_024",
        "BOXED_MEMBERS_ZEROS == oce_cxf::MAX_DOCUMENT_LIST_ELEMENTS - 100",
        "LISTED_PAST == oce_cxf::MAX_DOCUMENT_LIST_ELEMENTS + 1",
        "JSON_PAST == oce_cxf::MAX_DOCUMENT_JSON_VALUES + 1",
        "ESCAPED_REFUSAL_CEILING == 3 * oce_api::MAX_CXF_BYTES as u64 + REFUSAL_CEILING",
    ),
    unpublished=frozenset({"CONTEXT", "MODEL_NODES"}),
    # What the table is not, and what a refusal can cost.
    sentences=(
        "These lines are examples and no maximum. The bound for every document is in [the section "
        "above](#the-most-a-read-and-a-load-may-cost).",
        "Three budgets are counted before the parse: the nodes, the elements of the lists in modeled properties, "
        "and the values held as plain JSON. A document past one of these three is refused before a node is built.",
        "The count fills that buffer in three cases: a key or a text with an escape (such as `\\u0041`), a number "
        "too long for 64 bits, and the nesting of a value it skips.",
        "The buffer grows by doubling, so such a refusal can cost up to about three times the longest text, number "
        "or nesting run. Any later refusal costs what the read or the load reached before it:",
        "A read is `oce_cxf::import_cxf` and a load is `Engine::load_cxf`, which includes the read, into an engine "
        "that holds no program.",
    ),
    others="{BUDGET_NODES} 64 2026 12 30 32 64 <REPEATED_LISTS_CEILING>",
)

BOUND = Section(
    tests="crates/oce-api/tests/load_memory_bound.rs",
    heading="### The most a read and a load may cost",
    tables=(
        "| Call | Checked execution, bytes | Reference execution, bytes |",
        "| --- | ---: | ---: |",
        "| a read, `oce_cxf::import_cxf` | {READ_BOUND} | {READ_BOUND} |",
        "| a load into an engine that holds no program, with its read | {READ_BOUND} | {READ_BOUND} |",
        "| what the engine holds once a load has returned | {HELD_BOUND} | {HELD_BOUND_REFERENCE} |",
        "| a load over a program, with what that program holds | {OVER_A_PROGRAM_BOUND} | "
        "{OVER_A_PROGRAM_BOUND_REFERENCE} |",
        "| Term of a read | Bytes | What it counts |",
        "| --- | ---: | --- |",
        "| expression | {EXPRESSION} | the arrays of the one expression under evaluation, 24 bytes a value: twice "
        "its fuel of 2^24 elements, because a comprehension takes room for its results before it is charged for "
        "them; 2 × 2^20 more for an array allocated before its charge and one copied; and 4,096 single values |",
        "| records | {DOCUMENT} | {BYTES_A_DOCUMENT_BYTE} bytes for each byte of an 8 MiB document. The costliest "
        "record a byte is a connection of 14 bytes from a root input to a root output, which can cost "
        "{BYTES_A_PAIR} |",
        "| findings | {DIAGNOSTICS} | 8 MiB of diagnostic text, and 348 bytes for each of at most {FINDINGS} "
        "diagnostics |",
        "| boundary fan-out | {BOUNDARY_FAN_OUT} | {BYTES_A_PAIR} bytes for each of the 65,536 pairs that a nested "
        "boundary may make |",
        "| element names | {ELEMENT_NAMES} | 64 MiB for the elements that a document writes, and 127 bytes for each "
        "of the {NODE_BUDGET} that it may have made |",
        "| identifiers under a prefix | {EXPANDED_IDENTIFIERS} | five copies of the 8 MiB that a `@context` may "
        "add |",
        "| instance paths | {INSTANCE_PATHS} | three copies of 8 MiB |",
        "| string parameters | {STRING_PARAMETERS} | one copy of 8 MiB |",
        "| Term of a loaded program | Bytes | What it counts |",
        "| --- | ---: | --- |",
        "| records | {HELD_RECORDS} | {HELD_RECORDS_A_CANONICAL_BYTE} bytes for each byte of the canonical "
        "encoding, at most 4 MiB, and {HELD_RECORDS_A_NODE} for each of {NODE_BUDGET} nodes |",
        "| names, labels and string parameters | {HELD_TEXT} | twelve copies of 8 MiB |",
        "| state words | {HELD_STATE}, or {HELD_STATE_REFERENCE} in Reference execution | 2^22 words of 8 bytes, "
        "twice in Checked execution |",
        "| constructed words | {HELD_CONSTRUCTED} | 2^22 words of 8 bytes |",
        "| declared attributes | {HELD_DECLARATIONS} | 240 bytes for each of {NODE_BUDGET} |",
    ),
    second="Outcome",
    lines=(
        Line("one parameter that nests {EXPRESSION_DEPTH} arrays of 2^20 elements as subscripts, less than 1 KiB",
             "loads", "the read", "SUBSCRIPTS_CEILING",
             ('assert_at_most("nested subscripts, their document", documents::nested_subscripts().len() as u64, '
              'SMALL_DOCUMENT)',
              'assert_read("nested subscripts", &documents::nested_subscripts(), None, SUBSCRIPTS_CEILING, '
              '&[EXPRESSION])')),
        Line("one parameter that nests {EXPRESSION_DEPTH} comprehensions, less than 1 KiB", "refused", "the read",
             "COMPREHENSIONS_CEILING",
             ('assert_at_most("nested comprehensions, their document", '
              'documents::nested_comprehensions().len() as u64, SMALL_DOCUMENT)',
              'assert_read("nested comprehensions", &documents::nested_comprehensions(), '
              'Some(DiagCode::GroundingFailed), COMPREHENSIONS_CEILING, &[EXPRESSION])')),
        Line("{REFERENCES} references to identifiers without a node, on one typed input of a nested composite",
             "refused", "the read", "REFERENCES_CEILING",
             ('assert_read("references beside a nested port", &documents::references_beside_a_nested_port(), '
              'Some(DiagCode::UnresolvedReference), REFERENCES_CEILING, &[])',)),
        Line("{CROSSED[0]} root inputs, each connected to {CROSSED[1]} root outputs", "refused", "the read",
             "CROSSED_CEILING",
             ('assert_read("crossed roots", &documents::crossed_roots(), Some(DiagCode::SingleAssignment), '
              'CROSSED_CEILING, &[])',)),
        Line("an array of {NAMED_ELEMENTS[0]} elements whose parameter has a name of {NAMED_ELEMENTS[1]} characters",
             "refused", "the read", "NAMED_ELEMENTS_CEILING",
             ('assert_read("long element names", &documents::long_element_names(), '
              'Some(DiagCode::SingleAssignment), NAMED_ELEMENTS_CEILING, &[ELEMENT_NAMES])',)),
        Line("{EXPANDED[0]} references under a prefix of {EXPANDED[1]} characters", "refused", "the read",
             "EXPANDED_CEILING",
             ('assert_read("a long prefix", &documents::long_prefix(), Some(DiagCode::SingleAssignment), '
              'EXPANDED_CEILING, &[EXPANDED_IDENTIFIERS])',)),
        Line("{FAN} root inputs that drive one nested input, which drives as many root outputs", "refused",
             "the read", "FAN_CEILING",
             ('assert_read("a boundary fanned out", &documents::fanned_boundary(), '
              'Some(DiagCode::SingleAssignment), FAN_CEILING, &[BOUNDARY_FAN_OUT])',)),
        Line("{LONG_NAMES[0]} `CalendarTime` blocks under a prefix of {LONG_NAMES[1]} characters", "loads",
             "the read", "LONG_NAMES_CEILING",
             ('assert_read("long block names", &document, None, LONG_NAMES_CEILING, '
              '&[EXPANDED_IDENTIFIERS, INSTANCE_PATHS])',)),
        Line("the same", "loads", "the load", "LONG_NAMES_LOAD_CEILING",
             ('assert_at_most("long block names, loaded", loaded.peak, LONG_NAMES_LOAD_CEILING)',)),
        Line("the same", "loads", "held by the engine", "LONG_NAMES_HELD_CEILING",
             ('assert_at_most("long block names, held", loaded.held, LONG_NAMES_HELD_CEILING)',)),
        Line("{LISTS[0]} lists of {LISTS[1]} `\"0\"`, which one block lists twice, beside nodes with boxed terms, "
             "8 MiB in all", "refused", "the read", "LISTS_CEILING",
             ('assert_read("lists listed twice", &documents::repeated_lists_beside_boxed_terms(0), '
              'Some(DiagCode::ResourceLimitExceeded), LISTS_CEILING, &[])',)),
        Line("the same with {LISTS_NAME} characters more in the name of each list", "refused", "the read",
             "NAMED_LISTS_CEILING",
             ('assert_read("lists with long names", &documents::repeated_lists_beside_boxed_terms(LISTS_NAME), '
              'Some(DiagCode::ResourceLimitExceeded), NAMED_LISTS_CEILING, &[ELEMENT_NAMES])',)),
        Line("{FINDINGS} diagnostics of 34 bytes of text, without a document", "listed", "the list",
             "FINDINGS_CEILING", ('assert_at_most("findings", findings_peak(), FINDINGS_CEILING)',)),
        Line("lists nested in each other, each just past a doubling", "parsed", "the parse", "LIST_SLOTS",
             ('assert_at_most("nested lists, parsed", parse_peak(&documents::nested_lists()), LIST_SLOTS)',)),
        Line("the comprehensions, the array, the prefix and the nested input above, and {EVERYTHING_CROSSED[0]} "
             "root inputs connected to {EVERYTHING_CROSSED[1]} root outputs, each with a `min` that is no number",
             "refused", "the read", "EVERYTHING_CEILING",
             ('assert_read("every term at once", &documents::everything(), Some(DiagCode::SingleAssignment), '
              'EVERYTHING_CEILING, &[EXPRESSION, ELEMENT_NAMES, BOUNDARY_FAN_OUT, EXPANDED_IDENTIFIERS, '
              'DIAGNOSTICS])',)),
        Line("{CALENDARS} `CalendarTime` blocks, a `TriggeredMovingMean` with a window of {WINDOW}, {DRIVEN[0]} "
             "inputs with a label of {DRIVEN[1]} bytes, a `RealScalarReplicator` of {REPLICATED[0]} `AnalogOutput`s "
             "under a prefix of {REPLICATED[1]} characters, and a root input passed through to a root output",
             "loads", "the load", "CALENDARS_CEILING",
             ("assert_calendars(ExecutionMode::Checked, [CALENDARS_CEILING, CALENDARS_HELD_CEILING], HELD_STATE)",)),
        Line("the same", "loads", "the load in Reference execution", "CALENDARS_REFERENCE_CEILING",
             ("assert_calendars(ExecutionMode::Reference, [CALENDARS_REFERENCE_CEILING, "
              "CALENDARS_HELD_REFERENCE_CEILING], HELD_STATE_REFERENCE)",)),
        # The two calls above hold what these three lines give.
        Line("the same", "loads", "held by the engine", "CALENDARS_HELD_CEILING", ()),
        Line("the same", "loads", "held by the engine in Reference execution", "CALENDARS_HELD_REFERENCE_CEILING",
             ()),
        Line("the same", "loads", "held by the returned `LoadedModel`", "LOADED_MODEL_CEILING", ()),
        Line("the heaviest read above, over the program of the heaviest load above", "refused",
             "the load, with what the engine holds", "OVER_A_PROGRAM_CEILING",
             ('assert_at_most("every term at once over calendars, in all", loaded.held + '
              'refused_load(&mut loaded.engine, &documents::everything()), OVER_A_PROGRAM_CEILING)',)),
    ),
    holders=("assert_at_most", "assert_read", "assert_calendars", "assert_past_the_encoding", "assert_within_terms"),
    other_calls=(
        'assert_within_terms("long block names, held", loaded.held, &document, '
        '&[records_of(&loaded.engine, &document), 2 * INSTANCE_PATHS])',
        'assert_within_terms("findings", findings_peak(), &[], &[DIAGNOSTICS - TEXT_BUDGET / 34 * 134])',
        # Small models past the budget of the encoding: what the load adds to them for each node and parameter.
        'assert_past_the_encoding("a table", TABLE, TABLE_CEILING)',
        'assert_past_the_encoding("a table and calendars", TABLE_AND_CALENDARS, TABLE_AND_CALENDARS_CEILING)',
    ),
    code=(
        "use crate::cxf_node_cost::{assert_at_most, warm_up};",
        # What the calls on `document` and `loaded` measure.
        "let document = documents::long_named_blocks();",
        "let loaded = load(&document, ExecutionMode::Checked);",
        "fn assert_within_terms(what: &str, measured: u64, document: &[u8], terms: &[u64]) { "
        "let share = BYTES_A_DOCUMENT_BYTE * document.len() as u64 + terms.iter().sum::<u64>(); "
        'println!("measured: {what}: {measured} of {share}, its terms"); '
        'assert!(measured <= share, "{what}: {measured}, past its terms, {share}"); }',
        "fn assert_read(what: &str, document: &[u8], refused: Option<DiagCode>, ceiling: u64, terms: &[u64]) { "
        "warm_up(); let mut outcome = None; let info = measure(|| { "
        "outcome = Some(import_cxf(document, &ResolveOptions::default()).map(|_| ())); }); "
        'match (outcome.expect("ran"), refused) { (Ok(()), None) => {} '
        "(Err(CxfError::Validation { diagnostics, .. }), Some(code)) => { "
        'assert!(diagnostics.iter().any(|found| found.code == code), "{code}"); } '
        '(outcome, _) => panic!("{what}: {outcome:?}"), } '
        "assert_at_most(what, info.bytes_max, ceiling); "
        "assert_within_terms(what, info.bytes_max, document, terms); }",
        "fn assert_past_the_encoding(what: &str, size: [usize; 3], ceiling: u64) { "
        "let [peak, work] = load_past_the_encoding(&documents::beside_a_table(size)); "
        "assert_at_most(what, peak, ceiling); let [calendars, rows, columns] = size; "
        "let nodes = WORK_A_NODE * (calendars + columns + 5) as u64; "
        "let parameters = WORK_A_PARAMETER * (calendars + rows * columns + 1) as u64; "
        "assert_within_terms(what, work, &[], &[nodes, parameters]); }",
        "fn assert_calendars(mode: ExecutionMode, [load_ceiling, held_ceiling]: [u64; 2], state: u64) -> Loaded { "
        "let document = documents::calendars(); let loaded = load(&document, mode); "
        'assert_at_most("calendars, loaded", loaded.peak, load_ceiling); '
        'assert_at_most("calendars, held", loaded.held, held_ceiling); '
        'assert_at_most("calendars, returned", loaded.model, LOADED_MODEL_CEILING); '
        "let records = records_of(&loaded.engine, &document); "
        'assert_within_terms("calendars, held", loaded.held, &[], '
        "&[records, HELD_TEXT, HELD_DECLARATIONS, HELD_CONSTRUCTED, state]); loaded }",
        "#[test] fn the_terms_follow_from_the_budgets() { let moved: Vec<&str> = BUDGETS .iter() "
        ".filter(|(file, line)| file.lines().filter(|found| found == line).count() != 1) "
        ".map(|(_, line)| *line) .collect(); assert_eq!(moved, Vec::<&str>::new()); }",
    ),
    derivations=(
        "size_of::<usize>() != 8 || (size_of::<oce_model::Value>() == 24 "
        "&& size_of::<oce_model::BlockInstance>() == 112 && size_of::<oce_model::Connector>() == 144 "
        "&& size_of::<oce_diag::Diagnostic>() == 56 && size_of::<oce_api::DiagnosticRecord>() == 104)",
        "TEXT_BUDGET == oce_api::MAX_CXF_BYTES as u64",
        "TEXT_BUDGET == oce_diag::MAX_DIAGNOSTIC_TEXT_BYTES as u64",
        "NODE_BUDGET == oce_cxf::MAX_DOCUMENT_NODES as u64",
        "NODE_BUDGET == oce_cxf::MAX_DOCUMENT_JSON_VALUES as u64",
        "WORD_BUDGET == oce_blocks::MAX_CONSTRUCTED_WORDS as u64",
        "WORD_BUDGET == oce_graph::MAX_STATE_WORDS as u64",
        "EXPRESSION == (2 * (1 << 24) + 2 * (1 << 20) + 4_096) * 24",
        "BYTES_A_DOCUMENT_BYTE == BYTES_A_PAIR.div_ceil(14)",
        "DOCUMENT == BYTES_A_DOCUMENT_BYTE * TEXT_BUDGET",
        "ELEMENT_NAMES == 64 * (1 << 20) + NODE_BUDGET * 127",
        "BOUNDARY_FAN_OUT == 65_536 * BYTES_A_PAIR",
        "EXPANDED_IDENTIFIERS == 5 * TEXT_BUDGET",
        "INSTANCE_PATHS == 3 * TEXT_BUDGET",
        "STRING_PARAMETERS == TEXT_BUDGET",
        "DIAGNOSTICS == TEXT_BUDGET + TEXT_BUDGET / 34 * 348",
        "FINDINGS as u64 == TEXT_BUDGET / 34",
        "READ_BOUND == EXPRESSION + DOCUMENT + ELEMENT_NAMES + BOUNDARY_FAN_OUT + EXPANDED_IDENTIFIERS + "
        "INSTANCE_PATHS + STRING_PARAMETERS + DIAGNOSTICS",
        "WORK_BEFORE_THE_ENCODING == READ_BOUND - EXPRESSION - DIAGNOSTICS + WORK_A_NODE * NODE_BUDGET + "
        "WORK_A_PARAMETER * ((1 << 20) + TEXT_BUDGET / 14) + 2 * 3 * TEXT_BUDGET + "
        "663 * (TEXT_BUDGET / 34 + 2 * (TEXT_BUDGET / 64))",
        "WORK_BEFORE_THE_ENCODING < READ_BOUND",
        "WORK_AFTER_THE_ENCODING == 196 * CANONICAL_BUDGET + WORK_A_NODE * NODE_BUDGET + (8 * 3 + 4 + 2) * "
        "TEXT_BUDGET + 240 * NODE_BUDGET + 2 * WORD_BUDGET * 8 + 2 * WORD_BUDGET * 8 + 3 * 3 * TEXT_BUDGET + "
        "663 * (TEXT_BUDGET / 34 + 2 * (TEXT_BUDGET / 64))",
        "WORK_AFTER_THE_ENCODING < READ_BOUND",
        "HELD_RECORDS == HELD_RECORDS_A_CANONICAL_BYTE * CANONICAL_BUDGET + HELD_RECORDS_A_NODE * NODE_BUDGET",
        "HELD_TEXT == (3 * 3 + 2 + 1) * TEXT_BUDGET",
        "HELD_DECLARATIONS == 240 * NODE_BUDGET",
        "HELD_CONSTRUCTED == WORD_BUDGET * 8",
        "HELD_STATE == 2 * WORD_BUDGET * 8",
        "HELD_STATE_REFERENCE == WORD_BUDGET * 8",
        "HELD_BOUND == HELD_RECORDS + HELD_TEXT + HELD_DECLARATIONS + HELD_CONSTRUCTED + HELD_STATE",
        "HELD_BOUND_REFERENCE == HELD_BOUND - HELD_STATE + HELD_STATE_REFERENCE",
        "OVER_A_PROGRAM_BOUND == READ_BOUND + HELD_BOUND",
        "OVER_A_PROGRAM_BOUND_REFERENCE == READ_BOUND + HELD_BOUND_REFERENCE",
        "LIST_SLOTS == 5 * oce_cxf::MAX_DOCUMENT_LIST_ELEMENTS as u64 / 2 * 32",
        "EVERYTHING_CEILING < READ_BOUND",
        "CALENDARS_CEILING < WORK_AFTER_THE_ENCODING",
        "CALENDARS_HELD_CEILING < HELD_BOUND",
        "CALENDARS_HELD_REFERENCE_CEILING < HELD_BOUND_REFERENCE",
        "OVER_A_PROGRAM_CEILING < OVER_A_PROGRAM_BOUND",
    ),
    unpublished=frozenset({"TEXT_BUDGET", "CANONICAL_BUDGET", "WORD_BUDGET", "SMALL_DOCUMENT", "WORK_A_NODE",
                           "WORK_A_PARAMETER", "TABLE", "TABLE_CEILING", "TABLE_AND_CALENDARS",
                           "TABLE_AND_CALENDARS_CEILING"}),
    sentences=(
        "This is the most that any document of at most 8 MiB may cost, in heap bytes requested during the call, on "
        "a 64-bit target:",
        "`Engine::load_cxf` refuses a longer document before it reads it. `oce_cxf::import_cxf` has no limit on "
        "the length. A host that calls it directly must check the length first (`oce_api::MAX_CXF_BYTES`), or "
        "these bounds do not hold:",
        "**These bounds are argued, not measured.** Each is a sum of terms, and each term is a budget times the most "
        "that one unit of it can cost, from the size of the records the code keeps and from how they grow.",
        "`load_memory_bound.rs` computes the terms from the budgets, so it fails when a budget moves. It also fails "
        "when one of the documents below costs more than the terms that the document fills.",
        "That does not prove the argument: a change that costs more only in a document that nobody has built can "
        "pass.",
        "The heaviest documents found reach <EVERYTHING_CEILING/READ_BOUND> of the bound of a read and "
        "<OVER_A_PROGRAM_CEILING/OVER_A_PROGRAM_BOUND> of the bound of a load over a program.",
        "The owner's target of 200 MB for a peak (issue #864) is not met.",
        "What it then holds, with the model, the warnings and the receipt of `Engine::load_cxf_with_receipt`, is at "
        "most {WORK_BEFORE_THE_ENCODING} bytes until it has checked the length of the model's canonical encoding, "
        "and at most {WORK_AFTER_THE_ENCODING} from there on, in either execution mode. Both are less than the read "
        "may cost. So the bound of a read is also the bound of a load.",
        "**What the bounds leave out.** What the allocator adds to each request, and the thread's stack. What the "
        "host holds itself: the document's bytes, the `LoadedModel` of an earlier load, and a snapshot of at most "
        "64 MiB. Nothing was measured on a 32-bit target.",
        "Another search may find heavier ones, within the bound.",
        "**What to plan by.** Give the process that loads documents a memory limit of its own.",
        "so the two add up, also when the load is refused. Set the memory limit of the process for both.",
        "the peak is then that of the load alone, and of a snapshot if the host holds one.",
    ),
    others="8 60 3.5 <EVERYTHING_CEILING/READ_BOUND> <OVER_A_PROGRAM_CEILING/OVER_A_PROGRAM_BOUND> 200 1 "
           "{WORK_BEFORE_THE_ENCODING} {WORK_AFTER_THE_ENCODING} 64 32 64 2026 12 30 64",
)
SECTIONS = (BOUND, NODES)
# The budgets that the terms of the bound multiply, which the tests hold to the lines that define them.
BUDGETS = re.compile(r"const BUDGETS: \[\(&str, &str\); \d+\] = \[(.*?)\];", re.DOTALL)
BUDGET_NAMES = ["MAX_ARRAY_ELEMENTS", "MAX_CANONICAL_ENCODING_BYTES", "MAX_COMPOSITE_BOUNDARY_TARGETS",
                "MAX_CONSTRUCTED_WORDS", "MAX_CONTEXT_EXPANSION_BYTES", "MAX_CXF_BYTES",
                "MAX_DIAGNOSTIC_TEXT_BYTES", "MAX_DOCUMENT_ARRAY_ELEMENTS", "MAX_DOCUMENT_ARRAY_PATH_BYTES",
                "MAX_DOCUMENT_INSTANCE_PATH_BYTES", "MAX_DOCUMENT_JSON_VALUES", "MAX_DOCUMENT_LABEL_BYTES",
                "MAX_DOCUMENT_LIST_ELEMENTS", "MAX_DOCUMENT_MINTED_ARRAY_ELEMENTS", "MAX_DOCUMENT_NODES",
                "MAX_DOCUMENT_STRING_PARAMETER_BYTES", "MAX_EVAL_FUEL", "MAX_EXPR_NODES", "MAX_STATE_WORDS"]
# What the rest of the page says of the bound.
PAGE_SENTENCES = (
    "It stands, and it is not met: later searches saw [higher peaks](#the-most-a-read-and-a-load-may-cost).",
    "They are no upper bound for other documents; [the section below](#the-most-a-read-and-a-load-may-cost) has "
    "one.",
    "The input limits do not guarantee a 200 MB heap bound: they guarantee [the bounds "
    "below](#the-most-a-read-and-a-load-may-cost).",
    "| At most {READ_BOUND} bytes for every document, argued from the budgets; `load_memory_bound.rs` holds the "
    "terms and the heaviest documents found to it ([the bound and its terms](#the-most-a-read-and-a-load-may-cost)).",
    "until it replaces it: at most {OVER_A_PROGRAM_BOUND} bytes in all.",
    "the engine holds at most {HELD_BOUND} bytes without the `LoadedModel` ([its "
    "terms](#the-most-a-read-and-a-load-may-cost))",
    "room for 2.5 × 2^20, {LIST_SLOTS} (measured:",
    "| Lists the DTO models | {LIST_SLOTS} bytes (room for 2.5 × 2^20 slots of 32 bytes,",
    "measured at the budget: <LIST_SLOTS> for nested value lists (`load_memory_bound.rs`),",
)

COMMENT_OR_STRING = re.compile(r'r(#*)".*?"\1|"(?:\\.|[^"\\])*"|//[^\n]*|/\*.*?\*/', re.DOTALL)
CONSTANT = re.compile(r"\b(?:const|static)\s+(?:mut\s+)?(\w+)\s*:\s*([^=]+?)\s*=\s*([^;]*);")
COMPARISON = re.compile(r" (?:<=|>=|<|>) |\.\.=|\.(?:contains|min|clamp|cmp|partial_cmp|lt|le|gt|ge)\(")
FIGURE = re.compile(r"(?<![#\w])\d(?:[\d,]*\d)?(?:\.\d+)?")


def squash(text: str) -> str:
    """`text` on one line, without the line breaks and the trailing commas of a wrapped call or array."""
    text = re.sub(r"\s+", " ", text)
    return re.sub(r",? ([)\]])", r"\1", re.sub(r"([(\[]) ", r"\1", text))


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


def held_test_mistakes(section: Section, code: str) -> list[str]:
    """Where a test that holds a figure may not run, or not to its end. `code` has no strings."""
    mistakes = [f"{section.tests} has {found[0]}, so a test may not run" for found in
                re.finditer(r"\b(?:ignore|cfg|cfg_attr|should_panic)\b", code)]
    functions = list(re.finditer(r"((?:#\[[^\]]*\] )*)(?:\w+ )?fn (\w+)", code))
    for at, function in enumerate(functions):
        end = functions[at + 1].start() if at + 1 < len(functions) else len(code)
        body = code[function.end():end]
        # node_peak asserts for the tests that call it.
        if not any(f"{holder}(" in body for holder in section.holders) or function[2] == "node_peak":
            continue
        if function[1] != "#[test] ":
            mistakes.append(f"{section.tests} does not run {function[2]} as a plain #[test]: {function[1]}")
        for found in re.finditer(r"\b(?:if|match|while|for|loop|return)\b|\?|#\[|\|\|", body):
            mistakes.append(f"{section.tests} may leave {function[2]} before its end: {found[0]}")
    return mistakes


def in_words(figures: list[int]) -> str:
    """`[1, 2, 3000]` as "1, 2 and 3,000"."""
    texts = [f"{figure:,}" for figure in figures]
    return " and ".join([", ".join(texts[:-1]), texts[-1]] if len(texts) > 1 else texts)


def read_tests(section: Section, source: str) -> tuple[dict[str, list[int]], list[str]]:
    """The published constants of the tests, and what is wrong with how the tests hold them."""
    tests = section.tests
    mistakes = []
    code = COMMENT_OR_STRING.sub(lambda found: " " if found[0].startswith("/") else found[0], source)
    if section is BOUND:
        budgets = BUDGETS.findall(code)
        if sorted(re.findall(r"\bconst (\w+):", "".join(budgets))) != BUDGET_NAMES or len(budgets) != 1:
            mistakes.append(f"{tests} does not hold these budgets to their lines: {', '.join(BUDGET_NAMES)}")
        code = BUDGETS.sub(" ", code)
    values: dict[str, list[int]] = {}
    for name, kind, value in CONSTANT.findall(code):
        if name in section.unpublished or name == "_":
            continue
        numbers = re.fullmatch(r"\[?([0-9][0-9_]*(?:, [0-9][0-9_]*)*)\]?", value.strip())
        if name in values:
            mistakes.append(f"{tests} declares {name} twice")
        elif not numbers:
            mistakes.append(f"{name} of {tests} is not written as plain numbers: {value.strip()}")
        values[name] = [int(number) for number in numbers[1].split(", ")] if numbers else [0]
    code = squash(code)
    for text in section.derivations:
        if code.count(f"const _: () = assert!({text});") != 1:
            mistakes.append(f"{tests} does not check once, as a constant: {text}")
    for text in section.code:
        if code.count(text) != 1:
            mistakes.append(f"{tests} does not say once: {text}")
        code = code.replace(text, " ")
    code = CONSTANT.sub(" ", code)
    mistakes += held_test_mistakes(section, re.sub(r'r(#*)".*?"\1|"(?:\\.|[^"\\])*"', '""', code))
    expected = Counter(call for line in section.lines for call in line.calls) + Counter(section.other_calls)
    found = Counter(call for holder in section.holders for call in calls_of(code, holder))
    mistakes += [f"{tests} has {found[call]} of {expected[call]} calls: {call}"
                 for call in expected if found[call] != expected[call]]
    mistakes += [f"{tests} has a call the page does not publish (the lines of its section in {__name__}): {call}"
                 for call in found if call not in expected]
    for call in found:
        code = code.replace(call, " ")
    code = re.sub(r'r(#*)".*?"\1|"(?:\\.|[^"\\])*"', '""', code)
    ceilings = "|".join(name for name in values if name.endswith(("CEILING", "PEAK", "HELD", "BOUND")))
    for left in re.finditer(rf"\b(?:{ceilings or 'NONE'})\b", code):
        mistakes.append(f"{tests} uses {left[0]} outside a call that holds a figure")
    for left in COMPARISON.finditer(code):
        around = code[max(0, left.start() - 40):left.end() + 40]
        mistakes.append(f"{tests} compares outside {section.holders[0]}: {around.strip()}")
    return values, mistakes


def without_comments(source: str) -> str:
    """`source` without its comments, on one line."""
    return squash(COMMENT_OR_STRING.sub(lambda found: " " if found[0].startswith("/") else found[0], source))


def binary_mistakes(binary: str, manifest: str) -> list[str]:
    """Where the test binary may not hold the files of cost tests. The crate has `autotests = false`."""
    name = BINARY.rpartition("/")[2].removesuffix(".rs")
    declared = [test for test in tomllib.loads(manifest).get("test", []) if test.get("name") == name]
    mistakes = []
    if declared != [{"name": name, "path": f"tests/{name}.rs"}]:
        mistakes.append(f"{MANIFEST} does not declare the test {name} once, with its name and path alone")
    code = without_comments(binary)
    if "#![" in code:
        mistakes.append(f"{BINARY} has an attribute for the whole file")
    for path in (*(section.tests for section in SECTIONS), RUN_STATE):
        module = path.rpartition("/")[2].removesuffix(".rs")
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


class Figures:
    """The constants of a file of tests, which of them the page has asked for, and the page's measured figures."""

    def __init__(self, values: dict[str, list[int]]) -> None:
        self.values = values
        self.used: set[str] = set()
        self.measured: dict[str, int] = {}

    def fill(self, text: str) -> str:
        """`text` with the figures that the page gives.

        `{NAME}` or `{NAME[0]}` is a constant, `<NAME>` what the table of documents says was measured under
        that ceiling, and `<NAME/BOUND>` the share of a bound that this is.
        """
        def constant(match: re.Match[str]) -> str:
            self.used.add(match[1])
            figures = self.values.get(match[1], [0])
            return in_words([figures[int(match[2])]] if match[2] else figures)

        def measured(match: re.Match[str]) -> str:
            figure = self.measured.get(match[1], 0)
            if not match[2]:
                return f"{figure:,}"
            return f"{100 * figure / max(self.values.get(match[2], [0])[0], 1):.0f}%"
        text = re.sub(r"\{([A-Z_]+)(?:\[(\d)\])?\}", constant, text)
        return re.sub(r"<([A-Z_]+)(?:/([A-Z_]+))?>", measured, text)


def figure_mistakes(where: str, shown: str, known: Iterable[str]) -> list[str]:
    """Each figure that `shown` has more or less often than `known` does."""
    known, seen = Counter(FIGURE.findall(" ".join(known))), Counter(FIGURE.findall(shown))
    return [f"{where} has the figure {figure} {seen[figure]} times, not {known[figure]}: see the figures of the "
            f"text in {__name__}" for figure in sorted((seen - known) + (known - seen))]


def section_mistakes(section: Section, figures: Figures, lines: list[str]) -> list[str]:
    """Where the section of the page and the tests differ. Fills the measured figures in."""
    mistakes: list[str] = []
    if lines.count(section.heading) != 1:
        return [f"{PAGE} does not have the heading once: {section.heading}"]
    start = lines.index(section.heading) + 1
    end = next((at for at in range(start, len(lines)) if re.match(r"#{1,3} ", lines[at])), len(lines))
    table = [line for line in lines[start:end] if line.lstrip().startswith("|")]
    text = " ".join(line for line in lines[start:end] if not line.lstrip().startswith("|"))

    before = [*(figures.fill(line) for line in section.tables), *section.head()]
    if len(table) != len(before) + len(section.lines):
        mistakes.append(f"the tables under {section.heading!r} of {PAGE} have not {len(before)} lines and "
                        f"{len(section.lines)} for the documents, one for each of the section's lines")
    for expected, shown in zip(before, table):
        if shown != expected:
            mistakes.append(f"{PAGE} says: {shown}\nthe tests hold: {expected}")
    for line, shown in zip(section.lines, table[len(before):]):
        ceiling = figures.values.get(line.ceiling, [0])[0]
        least = EXACT.get(line.ceiling, -(-ceiling * 95 // 100))
        most = EXACT.get(line.ceiling, ceiling)
        beginning = figures.fill(f"| {line.document} | {line.second} | {line.cost} | {{{line.ceiling}}} | ")
        measured = re.fullmatch(r"([\d,]+) \|", shown.removeprefix(beginning))
        if not shown.startswith(beginning) or not measured:
            mistakes.append(f"{PAGE} says: {shown}\nthe tests hold: {beginning}")
            continue
        figures.measured[line.ceiling] = int(measured[1].replace(",", ""))
        if not least <= figures.measured[line.ceiling] <= most:
            mistakes.append(f"{PAGE} gives a measured figure that is not from {least:,} to {most:,}: {shown}")

    mistakes += [f"the text under {section.heading!r} of {PAGE} does not say once: {sentence}"
                 for sentence in map(figures.fill, section.sentences) if text.count(sentence) != 1]
    # The figures inside the held sentences count once, from the text.
    return mistakes + figure_mistakes(f"the text under {section.heading!r} of {PAGE}", text,
                                      [figures.fill(section.others)])


def node_row_mistakes(figures: Figures, lines: list[str]) -> list[str]:
    """Where the rows on the node budget and the tests differ."""
    mistakes = []
    rows = [line for line in lines if line.startswith(ROW_START.partition(" | ")[0])]
    row = rows[0] if len(rows) == 1 else ""
    parts = [figures.fill(part) for part in (ROW_START, *ROW_TEXT)]
    mistakes += [f"the row of {PAGE} on the node budget does not say once: {part}"
                 for part in parts if row.count(part) != 1]
    if lines.count(figures.fill(NODES_TERM)) != 1:
        mistakes.append(f"{PAGE} does not have the line once: {figures.fill(NODES_TERM)}")
    return mistakes + figure_mistakes(f"the row on the node budget of {PAGE}", row, [*parts, ROW_OTHERS])


def cost_mistakes(files: dict[str, str]) -> list[str]:
    """Where the page and the cost tests differ. `files` replaces files of the repository, by their paths."""
    def text_of(path: str) -> str:
        return files[path] if path in files else read(path)

    mistakes = binary_mistakes(text_of(BINARY), text_of(MANIFEST))
    # What a reader does not see is not published.
    page = re.sub(r"<!--.*?(?:-->|\Z)", "", text_of(PAGE), flags=re.DOTALL)
    page = re.sub(r"^(```|~~~).*?^\1\s*$", "", page, flags=re.DOTALL | re.MULTILINE)
    lines = page.splitlines()
    mistakes += run_state_mistakes(text_of(RUN_STATE), page)
    for section in SECTIONS:
        values, found = read_tests(section, text_of(section.tests))
        figures = Figures(values)
        mistakes += found + section_mistakes(section, figures, lines)
        if section is BOUND:
            whole = " ".join(page.split())
            mistakes += [f"{PAGE} does not say once: {sentence}" for sentence in map(figures.fill, PAGE_SENTENCES)
                         if whole.count(sentence) != 1]
        else:
            mistakes += node_row_mistakes(figures, lines)
        mistakes += [f"{name} of {section.tests} is not published by {PAGE}"
                     for name in values if name not in figures.used]
        mistakes += [f"{section.tests} does not declare {name}" for name in sorted(figures.used - values.keys())]
    return mistakes


class NodeCostFigures(unittest.TestCase):
    """The page publishes what the tests hold, and the comparison sees each side move."""

    def setUp(self) -> None:
        paths = (PAGE, BINARY, MANIFEST, RUN_STATE, *(section.tests for section in SECTIONS))
        self.files = {path: read(path) for path in paths}

    def test_the_page_says_what_the_tests_hold(self) -> None:
        found = cost_mistakes(self.files)
        self.assertFalse(found, "\n" + "\n".join(found))

    def require_agreement(self) -> None:
        """The controls change one side of an agreeing pair; a real difference fails the test above."""
        if cost_mistakes(self.files):
            self.skipTest("the page and the tests differ already")

    def assert_reported(self, path: str, changed: str) -> None:
        self.assertNotEqual(changed, self.files[path])
        self.assertTrue(cost_mistakes({**self.files, path: changed}))

    def assert_change_is_reported(self, path: str, old: str, new: str, count: int = 1) -> None:
        """`old` is there `count` times, and the comparison reports `new` in place of the first."""
        self.assertEqual(self.files[path].count(old), count, old[:80])
        self.assert_reported(path, self.files[path].replace(old, new, 1))

    def test_each_constant_changed_in_the_tests_is_reported(self) -> None:
        self.require_agreement()
        for section in SECTIONS:
            values, _ = read_tests(section, self.files[section.tests])
            for name in values:
                changed, count = re.subn(rf"(const {name}: [^=]+= \[?)([0-9_]+)", r"\g<1>9_\2",
                                         self.files[section.tests])
                with self.subTest(tests=section.tests, name=name):
                    self.assertEqual(count, 1)
                    self.assert_reported(section.tests, changed)

    def test_each_figure_changed_on_the_page_is_reported(self) -> None:
        self.require_agreement()
        lines = self.files[PAGE].splitlines()
        seen = 0
        for section in SECTIONS:
            start = lines.index(section.heading)
            for at in range(start + 1, next(at for at in range(start + 1, len(lines)) if lines[at].startswith("#"))):
                if not lines[at].startswith("|"):
                    continue
                for figure in FIGURE.finditer(lines[at]):
                    changed = f"{lines[at][:figure.start()]}7{lines[at][figure.end():]}"
                    seen += 1
                    with self.subTest(line=lines[at][:60], figure=figure[0]):
                        self.assert_reported(PAGE, "\n".join([*lines[:at], changed, *lines[at + 1:]]))
        self.assertGreater(seen, 200)

    def test_a_test_that_stops_holding_its_ceiling_is_reported(self) -> None:
        self.require_agreement()
        held = "#[test]\nfn the_load_of_a_model_that_outweighs_its_document_stays_under_its_ceiling() {\n"
        name_of = held.removeprefix("#[test]\n")
        for name, old, new, count in (
            ("an inline number", "        BARE_BUDGET_READ_CEILING,", "        60_000_000,", 1),
            ("a ceiling and more", "        BARE_NODE_CEILING,", "        BARE_NODE_CEILING + 300,", 3),
            ("a ceiling times four", "        REFUSAL_CEILING,", "        REFUSAL_CEILING * 4,", 2),
            ("twice a ceiling", "            LOAD_ABOVE_READ_CEILING,", "            2 * LOAD_ABOVE_READ_CEILING,", 1),
            ("a weaker helper", "assert!(measured <= ceiling,", "assert!(measured <= 2 * ceiling,", 1),
            ("a call in a comment", "    assert_at_most(\n        \"a wide gain, loaded\",",
             "    // assert_at_most(\n        \"a wide gain, loaded\",", 1),
            ("a load measured by the read", "load_peak(&wide_gain())", "read_peak(&wide_gain())", 1),
            ("smaller counts", "node_peak(empty_nodes, &NODE_COUNTS, false)",
             "node_peak(empty_nodes, &[100, 200], false)", 1),
            ("an expression", "u64 = 1_260;", "u64 = 1_200 + 60;", 1),
            ("a derivation dropped", "const _: () = assert!(BUDGET_NODES == MAX_DOCUMENT_NODES);", "", 1),
            ("an ignored test", held, "#[test]\n#[ignore]\n" + name_of, 1),
            ("a test ignored for a reason", held, '#[test]\n#[ignore = "slow"]\n' + name_of, 1),
            ("a test ignored in debug", held, "#[test]\n#[cfg_attr(debug_assertions, ignore)]\n" + name_of, 1),
            ("a test compiled in release", held, "#[test]\n#[cfg(not(debug_assertions))]\n" + name_of, 1),
            ("a test that must panic", held, "#[test]\n#[should_panic]\n" + name_of, 1),
            ("a test without its attribute", held, "#[allow(dead_code)]\n" + name_of, 1),
            ("a call compiled out", held, held + "    #[cfg(any())]\n", 1),
            ("an early return", held, held + "    if true {\n        return;\n    }\n", 1),
        ):
            with self.subTest(name=name):
                self.assert_change_is_reported(NODES.tests, old, new, count)
        for section in SECTIONS:
            for name, added in (
                ("a comparison of its own", "fn f(x: u64) { assert!(x <= 60_000_000); }"),
                ("a range", "fn f(x: u64) { assert!(matches!(x, 0..=9_000)); }"),
                ("a new `u64`", "const NEW_CEILING: u64 = 9;"),
                ("a new `usize`", "const NEW_CEILING: usize = 9;"),
                ("a `static`", "static NEW_CEILING: u64 = 9;"),
            ):
                with self.subTest(tests=section.tests, name=name):
                    self.assert_reported(section.tests, f"{self.files[section.tests]}\n{added}\n")
            with self.subTest(tests=section.tests, name="a file compiled out"):
                self.assert_reported(section.tests, "#![cfg(any())]\n" + self.files[section.tests])

    def test_a_bound_that_its_tests_stop_holding_is_reported(self) -> None:
        self.require_agreement()
        held = "#[test]\nfn the_terms_that_meet_at_one_line_stay_within_the_bound() {\n"
        name_of = held.removeprefix("#[test]\n")
        for name, old, new, count in (
            # The argument: its formulas, its budgets and what a document is held to.
            ("a term without its formula",
             "const _: () = assert!(DOCUMENT == BYTES_A_DOCUMENT_BYTE * TEXT_BUDGET);", "", 1),
            ("a formula that is a limit", "assert!(EXPANDED_IDENTIFIERS == 5", "assert!(EXPANDED_IDENTIFIERS >= 5", 1),
            ("a term left out of the sum", "            + INSTANCE_PATHS\n", "", 1),
            ("a budget left out", 'pub const MAX_EVAL_FUEL: u64 = 1 << 24;', "", 1),
            ("a budget no longer held to its line", ".count() != 1)", ".count() > 1)", 1),
            ("a weaker share", "assert!(\n        measured <= share,", "assert!(\n        measured <= 2 * share,", 1),
            ("a share of more bytes", "BYTES_A_DOCUMENT_BYTE * document.len() as u64 +",
             "BYTES_A_DOCUMENT_BYTE * TEXT_BUDGET +", 1),
            ("terms that the document does not fill", "        CROSSED_CEILING,\n        &[],",
             "        CROSSED_CEILING,\n        &[EXPRESSION],", 1),
            ("terms of the program that are not its own", "&[records_of(&loaded.engine, &document), 2",
             "&[HELD_RECORDS, 2", 1),
            # The documents and their ceilings.
            ("an inline ceiling", "        EVERYTHING_CEILING,", "        1_900_000_000,", 1),
            ("another document", "        &documents::everything(),", "        &documents::long_prefix(),", 1),
            ("a read that may end otherwise", "        Some(DiagCode::GroundingFailed),", "        None,", 1),
            ("a program that is not held", '    assert_at_most("calendars, held", loaded.held, held_ceiling);\n', "",
             1),
            ("a load over no program", "loaded.held + refused_load(", "refused_load(", 1),
            ("the ceilings of another mode", "ExecutionMode::Reference,\n", "ExecutionMode::Checked,\n", 1),
            ("another helper", "use crate::cxf_node_cost::{assert_at_most, warm_up};",
             "use crate::cxf_node_cost::warm_up;\nfn assert_at_most(_: &str, _: u64, _: u64) {}", 1),
            ("an ignored test", held, "#[test]\n#[ignore]\n" + name_of, 1),
            ("an early return", held, held + "    if true {\n        return;\n    }\n", 1),
        ):
            with self.subTest(name=name):
                self.assert_change_is_reported(BOUND.tests, old, new, count)

    def test_a_claim_the_tests_do_not_hold_is_reported(self) -> None:
        self.require_agreement()
        page = self.files[PAGE]
        row = next(line for line in page.splitlines() if line.startswith("| Nodes of one document's"))
        changes = [
            ("another figure in the row", "A node is held whole", "A node costs at most 900 bytes. It is held whole"),
            ("the row in a comment", row, f"<!--\n{row}\n-->"),
            ("the row in a comment on its line", row, f"<!-- {row} -->"),
            ("the row's limit", "| 65,536 (`oce_cxf::MAX_DOCUMENT_NODES`", "| 99,999 (`oce_cxf::MAX_DOCUMENT_NODES`"),
            ("the term's figure", "| Nodes | 48,758,784 bytes", "| Nodes | 1 bytes"),
            ("the term's other figure", "32,505,856 once read", "32,505,857 once read"),
            ("examples said to be a maximum", "examples and no maximum", "the maximum"),
            ("examples without the bound", "[the section above](#the-most-a-read-and-a-load-may-cost)", "no section"),
            ("a measured figure far under its ceiling", "276,000,000 | 273,078,282", "276,000,000 | 73,078,282"),
            ("three budgets said to be all", "Three budgets are counted", "All budgets are counted"),
            ("three cases said to be two", "in three cases", "in two cases"),
            ("three times said to be twice", "about three times the longest", "about twice the longest"),
            ("the target said to be met", "(issue #864) is not met", "(issue #864) is met"),
            ("the target said to be met elsewhere", "It stands, and it is not met", "It stands, and it is met"),
            ("a bound said to be measured", "are argued, not measured", "are measured"),
            ("a bound said to be proven", "That does not prove the\nargument", "That proves the\nargument"),
            ("another share of the bound", "found reach 75% of the bound", "found reach 95% of the bound"),
            ("a direct read said to be bounded", "has no limit on the\nlength", "has the same limit on the\nlength"),
            ("a snapshot left out", ", and a snapshot of at most 64 MiB.", "."),
            ("a load that holds less before the check", "1,975,310,661 bytes until", "1,075,310,661 bytes until"),
            ("a load that holds less after the check", "1,907,228,165 from there", "1,007,228,165 from there"),
            ("a refused load said to cost nothing", "add up, also\nwhen the load is refused", "add up"),
            ("the bound of the row on the peak", "| At most 2,003,279,124 bytes", "| At most 1,003,279,124 bytes"),
            ("the bound of a load over a program in that row", "at most 2,572,655,892 bytes in all",
             "at most 1,572,655,892 bytes in all"),
            ("the bound of the row on the held model", "at most 569,376,768 bytes without",
             "at most 369,376,768 bytes without"),
            ("the room of the lists", "| Lists the DTO models | 83,886,080 bytes",
             "| Lists the DTO models | 67,108,864 bytes"),
            ("the measured room of the lists", "83,869,821 for nested value lists",
             "67,127,732 for nested value lists"),
        ]
        for section in SECTIONS:
            table = page[page.index(section.head()[0]):]
            table = table[:table.index("\n\n")]
            last = table.splitlines()[-1]
            changes += [
                ("another figure under the heading", f"{section.heading}\n",
                 f"{section.heading}\n\nA document costs 900 bytes.\n"),
                ("another line of the table", last, last + "\n| any | 1 | the read | 9 | 9 |"),
                ("a line removed", last + "\n", ""),
                ("the table in a comment", table, f"<!--\n{table}\n-->"),
                ("the table in a code block", table, f"```text\n{table}\n```"),
            ]
        changes += [("a line of the bound removed", line + "\n", "") for line in
                    map(Figures(read_tests(BOUND, self.files[BOUND.tests])[0]).fill, BOUND.tables)
                    if not line.startswith("| ---")]
        for name, old, new in changes:
            with self.subTest(name=name, old=old[:60]):
                self.assert_change_is_reported(PAGE, old, new)

    def test_a_change_of_the_run_state_or_of_the_binary_is_reported(self) -> None:
        self.require_agreement()
        files = {"page": self.files[PAGE], "run_state": self.files[RUN_STATE], "binary": self.files[BINARY],
                 "manifest": self.files[MANIFEST]}
        changes = [
            ("page", "constructed words and 64 MiB of state words", "constructed words and 32 MiB of state words"),
            ("page", "reaches 160 MiB of state words", "reaches 96 MiB of state words"),
            ("page", STATE_HEAD[0], STATE_HEAD[0].replace("adds", "in all")),
            ("run_state", "ARENA: u64 = ", "ARENA: u64 = 2 * "),
            ("run_state", "..=wanted + 256", "..=wanted + 256_000"),
            ("run_state", "first.bytes_max - held < 64", "first.bytes_max - held < 64_000_000"),
            ("run_state", " assert_state_costs(ExecutionMode::Reference);",
             " assert_state_costs(ExecutionMode::Checked);"),
            ("run_state", "#[test]\nfn the_calls_that_copy_the_state_cost_their_arenas_in_checked",
             "#[test]\n#[ignore]\nfn the_calls_that_copy_the_state_cost_their_arenas_in_checked"),
            ("run_state", "    load(&mut engine);\n    let unstarted", "    if true { return; }\n    let unstarted"),
            ("binary", "mod cxf_node_cost;\n", ""),
            ("binary", "mod run_state_cost;\n", ""),
            ("binary", "mod load_memory_bound;\n", ""),
            ("binary", "mod run_state_cost;\n", "// mod run_state_cost;\n"),
            ("binary", "mod run_state_cost;\n", "#[cfg(any())]\nmod run_state_cost;\n"),
            ("manifest", 'name = "facade_allocation_census"\n', 'name = "facade_allocation_census"\ntest = false\n'),
            ("manifest", 'path = "tests/facade_allocation_census.rs"', 'path = "tests/facade.rs"'),
        ]
        rows = files["page"][files["page"].index(STATE_HEAD[0]):].partition("\n\n")[0].splitlines()[2:]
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
                    self.assertTrue(run_state_mistakes(f"{before}[{', '.join(arenas)}]{after}", files["page"]))
        # The comparison of the pull request asks both.
        self.assert_reported(RUN_STATE, files["run_state"].replace("[2, 1]", "[1, 1]"))
        self.assert_reported(BINARY, "")
