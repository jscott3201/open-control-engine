//! The recorder of [`super`]: installed and put back on every path, one per parse and per
//! thread, bounded, and every message at least the text its bound counts on.

use std::panic;
use std::sync::{Arc, Barrier};

use oce_diag::{DiagCode, Diagnostic, MAX_DIAGNOSTIC_TEXT_BYTES};

use super::{
    Container, Found, Holder, HolderText, Place, SHORTEST_TEXT, describe, ended, found, held_by,
    recording, swap,
};

/// Whether this thread has a recorder installed: without one, a repeat is refused at once.
fn installed() -> bool {
    found::<serde_json::Error>(Place::Nested, "a", 2).is_ok()
}

/// A diagnostic's code, subject and message.
fn triple(diagnostic: &Diagnostic) -> (DiagCode, Option<&str>, &str) {
    (
        diagnostic.code,
        diagnostic.subject.as_deref(),
        diagnostic.message.as_str(),
    )
}

/// What a message about a repeat in an object other than a node's own keys ends with.
const ONCE: &str =
    "; an object may write a key once, and a repeat would silently keep only one of the values";

#[test]
fn without_a_recorder_the_first_repeat_is_refused_with_its_key_and_count() {
    let error = found::<serde_json::Error>(Place::NodeKeys, "k\u{200b}", 3).expect_err("refused");
    assert_eq!(
        error.to_string(),
        format!("an object writes the key `k\\u{{200B}}` 3 times{ONCE}")
    );
    assert!(!installed());
}

#[test]
fn a_recorder_is_put_back_when_the_read_returns_and_when_it_unwinds() {
    assert!(!installed());
    let (inside, list) = recording(installed);
    assert!(inside);
    // The probe's own repeat, which no container reported, is listed as the document's.
    assert_eq!(list.len(), 1);
    assert!(!installed());

    let unwound = panic::catch_unwind(|| {
        recording(|| {
            assert!(installed());
            panic!("the read panics");
        })
    });
    assert!(unwound.is_err());
    assert!(!installed(), "the slot is empty again after the unwind");
}

/// The one error of a parse whose recorder was gone when it ended.
const RECORDER_LOST: &str = "the check for a member written twice could not finish: the recorder \
                             of the parse was not where the parse left it, so the document is \
                             refused rather than read as one that writes no member twice";

#[test]
fn a_parse_whose_recorder_is_gone_when_it_ends_is_refused_not_read_as_no_repeat() {
    // The read takes the recorder out of the slot, as nothing in the crate does: the parse found
    // no repeat it can show, and is refused for that (issue #901).
    let (taken, list) = recording(|| swap(None).is_some());
    assert!(taken, "the read took the recorder it ran with");
    assert_eq!(
        list.iter().map(triple).collect::<Vec<_>>(),
        [(DiagCode::MalformedDocument, None, RECORDER_LOST)]
    );
    assert!(!installed(), "the slot is put back as it was");
    // So it is when the taken recorder had found a repeat, which is not listed: what it holds is
    // unknown to the parse.
    let ((), list) = recording(|| {
        found::<serde_json::Error>(Place::DocumentKeys, "x", 2).expect("recorded");
        drop(swap(None));
    });
    assert_eq!(
        list.iter().map(triple).collect::<Vec<_>>(),
        [(DiagCode::MalformedDocument, None, RECORDER_LOST)]
    );
}

#[test]
fn a_lost_inner_recorder_refuses_the_inner_parse_and_leaves_the_outer_one_recording() {
    let (inner, outer) = recording(|| {
        let ((), inner) = recording(|| drop(swap(None)));
        found::<serde_json::Error>(Place::DocumentKeys, "z", 2).expect("the outer one records");
        inner
    });
    assert_eq!(
        inner.iter().map(triple).collect::<Vec<_>>(),
        [(DiagCode::MalformedDocument, None, RECORDER_LOST)]
    );
    assert_eq!(
        outer.iter().map(triple).collect::<Vec<_>>(),
        [(
            DiagCode::MalformedDocument,
            None,
            format!("the document writes the top-level key `z` 2 times{ONCE}").as_str()
        )]
    );
    assert!(!installed());
}

#[test]
fn a_recording_inside_a_recording_keeps_its_own_list_and_leaves_the_outer_one() {
    let ((inner, inner_unwound), outer) = recording(|| {
        found::<serde_json::Error>(Place::DocumentKeys, "x", 2).expect("recorded");
        ended(Container::Document);
        let ((), inner) = recording(|| {
            found::<serde_json::Error>(Place::DocumentKeys, "y", 3).expect("recorded");
            ended(Container::Document);
        });
        let unwound = panic::catch_unwind(|| {
            recording(|| {
                found::<serde_json::Error>(Place::DocumentKeys, "w", 2).expect("recorded");
                panic!("the inner read panics");
            })
        });
        found::<serde_json::Error>(Place::DocumentKeys, "z", 4).expect("recorded");
        ended(Container::Document);
        (inner, unwound.is_err())
    });
    assert!(inner_unwound);
    let message = |key: &str, count: usize| {
        format!("the document writes the top-level key `{key}` {count} times{ONCE}")
    };
    assert_eq!(
        inner.iter().map(triple).collect::<Vec<_>>(),
        [(DiagCode::MalformedDocument, None, message("y", 3).as_str())]
    );
    assert_eq!(
        outer.iter().map(triple).collect::<Vec<_>>(),
        [
            (DiagCode::MalformedDocument, None, message("x", 2).as_str()),
            (DiagCode::MalformedDocument, None, message("z", 4).as_str()),
        ]
    );
    assert!(!installed());
}

#[test]
fn two_threads_reading_at_once_record_their_own_repeats() {
    // The threads take turns at a barrier, so each records between the other's repeats; a third
    // reads with no recorder all the while and is refused each time.
    let barrier = Arc::new(Barrier::new(3));
    let reader = |repeats: usize| {
        let barrier = Arc::clone(&barrier);
        std::thread::spawn(move || {
            let ((), list) = recording(|| {
                for index in 0..repeats {
                    barrier.wait();
                    found::<serde_json::Error>(Place::Nested, &format!("k{index}"), 2)
                        .expect("recorded");
                    held_by(Holder::Key("x"));
                }
                ended(Container::Node("urn:n"));
            });
            for _ in repeats..5 {
                barrier.wait();
            }
            list.len()
        })
    };
    let (two, five) = (reader(2), reader(5));
    for _ in 0..5 {
        barrier.wait();
        assert!(!installed());
    }
    assert_eq!(two.join().expect("joins"), 2);
    assert_eq!(five.join().expect("joins"), 5);
}

#[test]
fn a_node_lists_its_repeats_under_its_id_whenever_the_id_is_written() {
    let ((), list) = recording(|| {
        found::<serde_json::Error>(Place::Nested, "a", 2).expect("recorded");
        held_by(Holder::Key("http://data.ashrae.org/S231#unit"));
        found::<serde_json::Error>(Place::Nested, "b", 3).expect("recorded");
        found::<serde_json::Error>(Place::Nested, "c", 2).expect("recorded");
        held_by(Holder::Key("x"));
        held_by(Holder::Key("y"));
        found::<serde_json::Error>(Place::NodeKeys, "k", 2).expect("recorded");
        ended(Container::Node("urn:n"));
        // A node that wrote no `@id` is named by its position, which counts every node.
        ended(Container::Node("urn:quiet"));
        found::<serde_json::Error>(Place::NodeKeys, "k", 2).expect("recorded");
        ended(Container::Node(""));
    });
    let nested = |held: &str, key: &str, count: usize| {
        format!(
            "an object in the value of the node's key `{held}` writes the key `{key}` {count} \
             times{ONCE}"
        )
    };
    let own = |node: &str| {
        format!(
            "node `{node}` writes the key `k` 2 times; a key may appear once per node, and a \
             repeat would silently keep only one of the values"
        )
    };
    let expected = [
        (
            Some("urn:n"),
            nested("http://data.ashrae.org/S231#unit", "a", 2),
        ),
        (Some("urn:n"), nested("x", "b", 3)),
        (Some("urn:n"), nested("x", "c", 2)),
        (Some("urn:n"), own("urn:n")),
        (Some("@graph[2]"), own("@graph[2]")),
    ];
    assert_eq!(list.len(), expected.len(), "{list:?}");
    for (diagnostic, (subject, message)) in list.iter().zip(&expected) {
        assert_eq!(
            triple(diagnostic),
            (DiagCode::MalformedDocument, *subject, message.as_str())
        );
    }
}

#[test]
fn a_long_or_hidden_key_is_quoted_as_an_excerpt_with_its_invisible_characters_escaped() {
    let long = format!("\u{202e}{}", "k".repeat(1_000));
    let ((), list) = recording(|| {
        found::<serde_json::Error>(Place::ContextTerms, &long, 2).expect("recorded");
        ended(Container::Context);
        found::<serde_json::Error>(Place::Nested, "@id", 2).expect("recorded");
        super::ended_under(Container::Context, Holder::Key(&long));
        // A node's own key is quoted as every other key is (issue #901).
        found::<serde_json::Error>(Place::NodeKeys, &long, 2).expect("recorded");
        ended(Container::Node("urn:n"));
    });
    let quoted = format!("\\u{{202E}}{}…", "k".repeat(58));
    let term = format!("\\u{{202E}}{}…", "k".repeat(506));
    assert_eq!(
        list.iter().map(triple).collect::<Vec<_>>(),
        [
            (
                DiagCode::MalformedDocument,
                Some(term.as_str()),
                format!(
                    "a map of the `@context` binds the term `{term}` 2 times; a map may bind a \
                     term once, and a repeat would silently keep only one of the bindings"
                )
                .as_str()
            ),
            (
                DiagCode::MalformedDocument,
                Some(term.as_str()),
                format!(
                    "an object in the definition of the `@context` term `{term}` writes the \
                     key `@id` 2 times{ONCE}"
                )
                .as_str()
            ),
            (
                DiagCode::MalformedDocument,
                Some("urn:n"),
                format!(
                    "node `urn:n` writes the key `{quoted}` 2 times; a key may appear once per \
                     node, and a repeat would silently keep only one of the values"
                )
                .as_str()
            ),
        ]
    );
}

#[test]
fn a_million_repeats_are_refused_with_the_list_budget_and_a_count_of_the_rest() {
    const REPEATS: usize = 1_000_000;
    let ((), list) = recording(|| {
        for index in 0..REPEATS {
            found::<serde_json::Error>(Place::Nested, &format!("k{index}"), 2).expect("recorded");
        }
        held_by(Holder::Key("x"));
        ended(Container::Node("urn:n"));
        // Once the list has ended, every later repeat is counted as it is found.
        found::<serde_json::Error>(Place::NodeKeys, "k", 2).expect("recorded");
        ended(Container::Node("urn:m"));
    });
    let (closing, listed) = list.split_last().expect("a list");
    let text: usize = listed
        .iter()
        .map(|d| d.message.len() + d.subject.as_deref().map_or(0, str::len))
        .sum();
    assert!(text <= MAX_DIAGNOSTIC_TEXT_BYTES, "{text}");
    assert!(listed.len() > 40_000, "{}", listed.len());
    assert_eq!(closing.code, DiagCode::ResourceLimitExceeded);
    let unlisted = REPEATS + 1 - listed.len();
    assert!(
        closing.message.starts_with(&format!(
            "{unlisted} more diagnostic(s) are not listed, the first of them `malformed-document` \
             on `urn:n`"
        )),
        "{}",
        closing.message
    );
}

#[test]
fn every_message_holds_at_least_the_text_its_bound_counts_beside_what_it_quotes() {
    // Each form with an empty key, holder and subject: what is left is the fixed text, which
    // the recorder's lower bound counts as `SHORTEST_TEXT` a repeat.
    let holders = [HolderText::Key("".into()), HolderText::Entry(0)];
    let subject: Arc<str> = Arc::from("");
    for container in [Container::Node(""), Container::Context, Container::Document] {
        for place in [
            Place::NodeKeys,
            Place::ContextTerms,
            Place::DocumentKeys,
            Place::Nested,
        ] {
            for holder in [None, Some(0), Some(1)] {
                let repeat = Found {
                    engineering: false,
                    key: "".into(),
                    term: None,
                    count: 2,
                    place,
                    holder,
                };
                let diagnostic = describe(container, Some(&subject), &repeat, &holders);
                let text =
                    diagnostic.message.len() + diagnostic.subject.as_deref().map_or(0, str::len);
                assert!(
                    text >= SHORTEST_TEXT,
                    "{container:?} {place:?} {holder:?}: {}",
                    diagnostic.message
                );
                assert_eq!(diagnostic.code, DiagCode::MalformedDocument);
            }
        }
    }
    assert!(super::unlisted().message.len() >= SHORTEST_TEXT);
}
