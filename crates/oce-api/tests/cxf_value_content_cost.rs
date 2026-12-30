//! What a document's lists and plain-JSON values cost a CXF read, in requested bytes and never in
//! elapsed time (issue #847; `TESTING.md`: cost is asserted with deterministic measures).
//!
//! The reader buffered every list in `S231:value`, `min`, `max` and `nominal` as serde's `Content`
//! and rebuilt it, every object in a key no field models twice the same way, and counted nothing
//! before the parse had built them. Measured on the base (`ab9e6ee4`) at three sizes each, peak
//! per element or per byte of document: a list of zeros 256 bytes an element (128 a byte), a
//! pass-through list 160 (80), a list of references 428 (26.8), `{"":0}` objects 994 an object
//! (142 a byte), 100-deep nested maps in one node 177 a byte: an 8 MiB document projected to at
//! least 1.5 GB. The reader now builds each value once and holds a list with no spare room, and
//! counts every list element and every value held as plain JSON before the parse
//! (`oce_cxf::MAX_DOCUMENT_LIST_ELEMENTS`, 2^20, and `oce_cxf::MAX_DOCUMENT_JSON_VALUES`, 2^16).
//!
//! Since issue #875 a value held as plain JSON is held as its canonical text
//! (`oce_cxf::JsonText`) and the keys no field models as a list of members a pointer away
//! (`oce_cxf::JsonMembers`), where each non-empty object was a `serde_json::Value` map node of
//! 632 bytes: such a value costs the read its text, 2 to 14 bytes a value for the shapes below
//! that cost 92 to 643 before, and a reference is 32 bytes where it was 48.
//!
//! Each cost below is a ceiling for each size and for the slope from 1x to 4x, so it holds
//! linearly; the ceilings have headroom over what was measured (in brackets, with the base). The
//! facade's load peaks no more than 64 KiB above the reader's in every row. Measured with `allocation-counter`,
//! whose counters are local to the measuring thread; a reallocation counts its old and its new
//! block at once, as the counter sees a grow or a shrink.

use allocation_counter::{AllocationInfo, measure};
use oce_api::{Engine, OcError};
use oce_cxf::{
    CxfError, MAX_DOCUMENT_JSON_VALUES, MAX_DOCUMENT_LIST_ELEMENTS, ResolveOptions, import_cxf,
};
use oce_diag::DiagCode;

use crate::cxf_minted_array_cost::MODEL;

/// [`MODEL`] with `nodes` appended to its `@graph`: nodes nothing references, so the document
/// loads when what they write is admitted.
fn beside(nodes: &str) -> Vec<u8> {
    let end = MODEL.rfind(']').expect("the graph ends");
    format!("{},{nodes}{}", &MODEL[..end], &MODEL[end..]).into_bytes()
}

/// `n` copies of `item`, comma-separated.
fn repeat(item: &str, n: usize) -> String {
    vec![item; n].join(",")
}

/// A map nested `depth` deep, `{"":{"":…0…}}`: `depth` values held as plain JSON.
fn nested(depth: usize) -> String {
    format!("{}0{}", r#"{"":"#.repeat(depth), "}".repeat(depth))
}

/// The reader's cost of `document`, and whether it read it.
fn read(document: &[u8]) -> (AllocationInfo, Result<(), CxfError>) {
    let mut result = None;
    let info = measure(|| {
        result = Some(import_cxf(document, &ResolveOptions::default()).map(|_| ()));
    });
    (info, result.expect("ran"))
}

/// The facade's cost of loading `document`, and whether it loaded.
fn load(document: &[u8]) -> (AllocationInfo, Result<(), OcError>) {
    let mut engine = Engine::new();
    let mut result = None;
    let info = measure(|| result = Some(engine.load_cxf(document).map(|_| ())));
    (info, result.expect("ran"))
}

/// Warm the reader's and the facade's one-time allocations up.
fn warm_up() {
    let _ = import_cxf(MODEL.as_bytes(), &ResolveOptions::default()).expect("reads");
    let _ = Engine::new().load_cxf(MODEL.as_bytes()).expect("loads");
}

/// The parse's cost of `document` alone, the DTO it builds.
fn parse(document: &[u8]) -> AllocationInfo {
    let mut parsed = None;
    let info = measure(|| parsed = Some(oce_cxf::parse_document(document).map(drop)));
    parsed.expect("ran").expect("the document parses");
    info
}

/// One shape: its name, the document of `n` units, and whether it loads.
struct Shape {
    name: &'static str,
    build: fn(usize) -> Vec<u8>,
    loads: bool,
}

/// What a shape's cost is pinned on.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Peak {
    /// The read's peak, the facade's load peaking where it does.
    Read,
    /// The parse's peak, for a shape the resolver refuses item by item after the parse: its
    /// diagnostics come on top, held to the diagnostic list's 8 MiB of text (issue #695).
    Parse,
}

/// The peak a unit at `n`, `2n` and `4n` units of `shape`, less the minimal loop's own, and the
/// slope from 1x to 4x; the facade's load peaks no more than 64 KiB above the reader's, and the shape reads and
/// loads as `shape.loads` says.
fn per_unit(shape: &Shape, n: usize, on: Peak) -> (u64, Vec<u64>) {
    let (model, _) = read(MODEL.as_bytes());
    let model = match on {
        Peak::Read => model.bytes_max,
        Peak::Parse => parse(MODEL.as_bytes()).bytes_max,
    };
    let mut peaks = Vec::new();
    for scale in [1, 2, 4] {
        let document = (shape.build)(n * scale);
        let (reader, outcome) = read(&document);
        assert_eq!(outcome.is_ok(), shape.loads, "{}: {outcome:?}", shape.name);
        let (facade, loaded) = load(&document);
        assert_eq!(loaded.is_ok(), shape.loads, "{}: {loaded:?}", shape.name);
        assert!(
            facade.bytes_max <= reader.bytes_max + 64 * 1_024,
            "{}: the load peaked at {}, the reader at {}",
            shape.name,
            facade.bytes_max,
            reader.bytes_max
        );
        let peak = match on {
            Peak::Read => reader.bytes_max,
            Peak::Parse => parse(&document).bytes_max,
        };
        peaks.push(peak.saturating_sub(model));
    }
    let units = (n as u64, 4 * n as u64);
    let slope = (peaks[2] - peaks[0]) / (units.1 - units.0);
    let each = peaks
        .iter()
        .zip([1, 2, 4])
        .map(|(peak, scale)| peak / (scale * n as u64))
        .collect();
    (slope, each)
}

/// Assert the slope and every peak a unit of `shape` at `n`, `2n` and `4n` are at most
/// `ceiling` bytes, on the read's peak, or on the parse's for a shape the resolver refuses item
/// by item. Returns the peak a unit at each size.
fn assert_per_unit(shape: &Shape, n: usize, ceiling: u64) -> Vec<u64> {
    let on = if shape.loads { Peak::Read } else { Peak::Parse };
    let (slope, each) = per_unit(shape, n, on);
    assert!(
        slope <= ceiling && each.iter().all(|peak| *peak <= ceiling),
        "{}: {slope} bytes a unit from 1x to 4x, {each:?} at each, past {ceiling}",
        shape.name
    );
    each
}

#[test]
fn a_list_element_costs_the_read_at_most_three_slots_of_its_own() {
    // A unit is one element as the list budget counts it. A list grows by doubling and is then
    // shrunk to its length, so an element of a list of 2^k + 1, the sizes measured, costs three
    // slots while the list grows (a `CxfValue` slot is 32 bytes since issue #864, 72 before it;
    // a reference 32 since issue #875, 48 before it; a string 24), and less at any other length. One slot more an element fails
    // each ceiling.
    warm_up();
    // The issue's shape. [measured: 95 bytes an element at each size; 215 with a 72-byte slot;
    // base: 256]
    let zeros = Shape {
        name: "a value list of zeros",
        build: |n| {
            beside(&format!(
                r#"{{"@id":"urn:x","S231:value":[{}]}}"#,
                repeat("0", n)
            ))
        },
        loads: true,
    };
    assert_per_unit(&zeros, (1 << 14) + 1, 100);
    // A `min` reads alike. [measured: 95; 215 with a 72-byte slot; base: 256]
    let min = Shape {
        name: "a min list of zeros",
        build: |n| {
            beside(&format!(
                r#"{{"@id":"urn:x","S231:min":[{}]}}"#,
                repeat("0", n)
            ))
        },
        loads: true,
    };
    assert_per_unit(&min, (1 << 14) + 1, 100);
    // Lists nested in a value's list, `[[0],[0],…]`: each inner list is an element of the outer
    // one and holds one, two elements a unit of two. [measured: 63; 143 with a 72-byte slot]
    let nested_lists = Shape {
        name: "nested lists",
        build: |n| {
            beside(&format!(
                r#"{{"@id":"urn:x","S231:value":[{}]}}"#,
                repeat("[0]", n / 2)
            ))
        },
        loads: true,
    };
    assert_per_unit(&nested_lists, (1 << 14) + 2, 70);
    // References on an edge. [measured: 100; 148 with a 48-byte reference; base: 428.4 to 429.2
    // at other sizes]
    let references = Shape {
        name: "references",
        build: |n| {
            beside(&format!(
                r#"{{"@id":"urn:x","S231:hasInput":[{}]}}"#,
                repeat(r#"{"@id":"urn:a"}"#, n)
            ))
        },
        loads: true,
    };
    assert_per_unit(&references, (1 << 14) + 1, 105);
    // Types, on the parse: the resolver refuses each after it. [measured: 72; base: 105.8 to
    // 166.3 on the read at other sizes]
    let types = Shape {
        name: "@type strings",
        build: |n| {
            beside(&format!(
                r#"{{"@id":"urn:x","@type":[{}]}}"#,
                repeat(r#""a""#, n)
            ))
        },
        loads: false,
    };
    assert_per_unit(&types, (1 << 14) + 1, 80);
}

#[test]
fn a_json_value_costs_the_read_its_text_and_no_map_node() {
    // A unit is one value as the value budget counts it. A value held as plain JSON is held as
    // its canonical text, so it costs the read the bytes `serde_json` writes for it, the buffer
    // that text is written in grown by doubling, and nothing a value: before issue #875 a
    // non-empty object was a `BTreeMap` leaf of 632 bytes whatever it held, and a value in a list
    // a 32-byte slot. One map node a value, or one slot, fails each ceiling below.
    warm_up();
    // A pass-through list of zeros. [measured: 2 to 5; 92 to 95 before issue #875; base: 160.1
    // at other sizes]
    let zeros = Shape {
        name: "a pass-through list of zeros",
        build: |n| {
            beside(&format!(
                r#"{{"@id":"urn:x","x":[{}]}}"#,
                repeat("0", n - 1)
            ))
        },
        loads: true,
    };
    assert_per_unit(&zeros, (1 << 12) + 2, 8);
    // `{"":0}` objects in one node's pass-through key, two units each: the object and its
    // member. [measured: 4 to 6, at most 12 an object; 332 before issue #875; base: 993.5 an
    // object]
    let objects = Shape {
        name: "{\"\":0} objects",
        build: |n| {
            beside(&format!(
                r#"{{"@id":"urn:x","x":[{}]}}"#,
                repeat(r#"{"":0}"#, n / 2)
            ))
        },
        loads: true,
    };
    assert_per_unit(&objects, 4_096, 10);
    // Maps nested 100 deep, all in one node, a unit a level. [measured: 9 to 13; 626 before
    // issue #875; base: 177.2 a byte of document, about 890 a level]
    let deep = Shape {
        name: "100-deep maps in one node",
        build: |n| {
            beside(&format!(
                r#"{{"@id":"urn:x","x":[{}]}}"#,
                repeat(&nested(100), n / 101)
            ))
        },
        loads: true,
    };
    assert_per_unit(&deep, 4_040, 18);
    // One 100-deep map on each of many nodes: a node of 496 bytes for every hundred values
    // beside their text. [measured: 10 to 14; 638 to 643 before issue #875; base: 123.6 a byte
    // of document, about 642 a level]
    let per_node = Shape {
        name: "a 100-deep map a node",
        build: |n| {
            let nodes: Vec<String> = (0..n / 101)
                .map(|i| format!(r#"{{"@id":"urn:n{i}","x":{}}}"#, nested(100)))
                .collect();
            beside(&nodes.join(","))
        },
        loads: true,
    };
    assert_per_unit(&per_node, 4_040, 20);
    // Lists inside pass-through objects, six units each: the object, its member, four zeros.
    // [measured: 3 to 6; 134 before issue #875]
    let lists_in_objects = Shape {
        name: "lists inside pass-through objects",
        build: |n| {
            beside(&format!(
                r#"{{"@id":"urn:x","x":[{}]}}"#,
                repeat(r#"{"a":[0,0,0,0]}"#, n / 6)
            ))
        },
        loads: true,
    };
    assert_per_unit(&lists_in_objects, 4_200, 10);
    // A reference's extra key, on the parse (the resolver refuses each after it), two units
    // each: the reference's 32-byte slot, room for three while its list grows, and its one
    // member, 24 bytes of list and 32 of member. [measured: 48 to 50; 656 to 658 before issue
    // #875]
    let extras = Shape {
        name: "references with an extra key",
        build: |n| {
            beside(&format!(
                r#"{{"@id":"urn:x","S231:hasInput":[{}]}}"#,
                repeat(r#"{"@id":"urn:a","k":{"":0}}"#, n / 2)
            ))
        },
        loads: false,
    };
    assert_per_unit(&extras, 4_096, 56);
    // One object of many members under distinct keys, a unit a member: its text, about 8 bytes,
    // and while the object is read a 32-byte entry of its key list (the key and where the member
    // starts), room for three while the list grows; the list is dropped when the object ends.
    // [measured: 55 to 71]
    let members = Shape {
        name: "members of one object",
        build: |n| {
            let members: Vec<String> = (0..n - 1).map(|i| format!(r#""{i:x}":0"#)).collect();
            beside(&format!(
                r#"{{"@id":"urn:x","x":{{{}}}}}"#,
                members.join(",")
            ))
        },
        loads: true,
    };
    assert_per_unit(&members, 4_096, 80);
    // The same members written in descending key order, which the reader moves into order once
    // the object ends: one copy more of the object's text, 10 bytes a member here. A second
    // copy would cost 10 more and fail the ceiling. [measured: 67 to 71]
    let descending = Shape {
        name: "members in descending order",
        build: |n| {
            let members: Vec<String> = (0..n - 1)
                .rev()
                .map(|i| format!(r#""{i:05x}":0"#))
                .collect();
            beside(&format!(
                r#"{{"@id":"urn:x","x":{{{}}}}}"#,
                members.join(",")
            ))
        },
        loads: true,
    };
    assert_per_unit(&descending, 4_096, 74);
    // Many keys no field models on one node, a unit a key: a member of 32 bytes, its key and
    // its text, room for three members while the list grows. [measured: 132 to 137]
    let keys = Shape {
        name: "keys on one node",
        build: |n| {
            let members: Vec<String> = (0..n).map(|i| format!(r#""{i:x}":0"#)).collect();
            beside(&format!(r#"{{"@id":"urn:x",{}}}"#, members.join(",")))
        },
        loads: true,
    };
    assert_per_unit(&keys, 4_096, 150);
    // A typed literal's extra key in a value list, on the parse, two units each: the list
    // element and the key. The literal is a 32-byte slot, room for three while the list grows,
    // and a box of 56 bytes with its two strings and its one member. [measured: 72 to 74]
    let literals = Shape {
        name: "typed literals with an extra key",
        build: |n| {
            beside(&format!(
                r#"{{"@id":"urn:x","S231:value":[{}]}}"#,
                repeat(r#"{"@value":"1","@type":"t","k":0}"#, n / 2)
            ))
        },
        loads: false,
    };
    assert_per_unit(&literals, 4_096, 80);
}

#[test]
fn a_key_written_by_its_iri_costs_its_node_no_second_read_of_what_is_beside_it() {
    // A node that writes a modeled key by its IRI has that key's value read into its field.
    // Nothing else of the node is written or read again: not the plain-JSON values beside the
    // key, and not the node's modeled fields. Re-read whole, as the node was, each 100-deep map
    // beside the key held two map nodes of 632 bytes a level at once, about 1,250 bytes a
    // value, and a written list a parsed copy and a second list beside itself. A unit is a
    // value, then a list element. [measured: 9 to 12 a value with the key and without, and 61
    // to 63 an element with the key and without; at the value budget, 648 such maps beside a
    // one-element `MatrixGain`, the read peaked at 854,512 bytes with the key and 854,348
    // without, where the whole-node re-read peaked at 82,294,014]
    warm_up();
    let pairs = [
        (
            Shape {
                name: "100-deep maps in one node",
                build: |n| {
                    beside(&format!(
                        r#"{{"@id":"urn:x","x":[{}]}}"#,
                        repeat(&nested(100), n / 101)
                    ))
                },
                loads: true,
            },
            Shape {
                name: "100-deep maps beside a key written by its IRI",
                build: |n| {
                    beside(&format!(
                        r#"{{"@id":"urn:x","http://data.ashrae.org/S231#label":"l","x":[{}]}}"#,
                        repeat(&nested(100), n / 101)
                    ))
                },
                loads: true,
            },
        ),
        (
            Shape {
                name: "a value list of zeros",
                build: |n| {
                    beside(&format!(
                        r#"{{"@id":"urn:x","S231:value":[{}]}}"#,
                        repeat("0", n)
                    ))
                },
                loads: true,
            },
            Shape {
                name: "a value list of zeros beside a key written by its IRI",
                build: |n| {
                    beside(&format!(
                        r#"{{"@id":"urn:x","http://data.ashrae.org/S231#label":"l","S231:value":[{}]}}"#,
                        repeat("0", n)
                    ))
                },
                loads: true,
            },
        ),
    ];
    for (plain, aliased) in &pairs {
        let (_, without) = per_unit(plain, 4_040, Peak::Read);
        let (_, with) = per_unit(aliased, 4_040, Peak::Read);
        for (with, without) in with.iter().zip(&without) {
            assert!(
                *with <= without + 4,
                "{}: {with} bytes a unit against {without} without the key",
                aliased.name
            );
        }
    }
}

#[test]
fn an_aliased_keys_own_value_costs_the_rewrite_its_text_and_no_map_node() {
    // The plain-JSON values under the key written by its IRI: that value has to be read into
    // its field. Since issue #890 it is read from its text as written, which the read's one pass
    // over the document's bytes writes down beside the canonical text it holds, and the reader
    // builds no `serde_json::Value` of it: a few copies of the text and no map node. Before, it
    // was parsed into one `serde_json::Value`, a map node of 632 bytes an object in it, and the
    // whole-node re-read held two. A unit is a value. [measured: 26 to 27 a value, 629 to 631 on
    // the base (`eeae0231`); at the value budget, 648 maps nested 100 deep under the key,
    // 1,833,637 bytes where the parsed value peaked at 41,320,715 and the whole-node re-read at
    // 82,619,604]
    warm_up();
    let own = Shape {
        name: "100-deep maps under a key written by its IRI",
        build: |n| {
            beside(&format!(
                r#"{{"@id":"urn:x","http://data.ashrae.org/S231#unit":[{}]}}"#,
                repeat(&nested(100), n / 101)
            ))
        },
        loads: true,
    };
    assert_per_unit(&own, 4_040, 40);
}

#[test]
fn a_key_no_field_models_costs_its_holder_a_member_and_no_map_node() {
    // One key on each of many nodes, a holder each: a node with the key costs what a node
    // without it does and a member's list, its key and its text; a map node of 632 bytes a
    // holder fails the comparison. [measured: 1,547 to 1,553 bytes a node with the key against
    // 1,489 to 1,495 without, 58 more]
    warm_up();
    let bare = Shape {
        name: "nodes without a key",
        build: |n| {
            let nodes: Vec<String> = (0..n).map(|i| format!(r#"{{"@id":"urn:n{i}"}}"#)).collect();
            beside(&nodes.join(","))
        },
        loads: true,
    };
    let keyed = Shape {
        name: "nodes with a key",
        build: |n| {
            let nodes: Vec<String> = (0..n)
                .map(|i| format!(r#"{{"@id":"urn:n{i}","k":0}}"#))
                .collect();
            beside(&nodes.join(","))
        },
        loads: true,
    };
    let (_, without) = per_unit(&bare, 4_096, Peak::Read);
    let (_, with) = per_unit(&keyed, 4_096, Peak::Read);
    for (with, without) in with.iter().zip(&without) {
        assert!(
            *with <= without + 96,
            "{with} bytes a node with a key against {without} without"
        );
    }
}

/// The document of `n` nodes, each writing `unit`, `quantity` and `displayUnit` as `term`.
fn nodes_with_terms(term: &str, n: usize) -> Vec<u8> {
    let nodes: Vec<String> = (0..n)
        .map(|i| {
            format!(
                r#"{{"@id":"urn:t{i}","S231:unit":{term},"S231:quantity":{term},"S231:displayUnit":{term}}}"#
            )
        })
        .collect();
    beside(&nodes.join(","))
}

/// `shape` costs a node what bare-string terms do.
///
/// A node writes `unit`, `quantity` and `displayUnit`, each a boxed member of 56 bytes, as
/// bare strings, as IRI nodes or as typed literals (28 bytes of text for the first two,
/// 40 for a typed string including the required XML Schema datatype): a
/// unit is one node. A term read as an IRI node or a typed literal with no other key holds no
/// map for its other keys, so it costs a node what a bare string does; one map node of 632
/// bytes kept for each term, three a node, fails both comparisons.
/// [measured with equal 28-byte payloads: 1,737 to 1,747 bytes a node for each, a slope
/// of 1,749; 2,311 to 2,322 before
/// issue #875; with the map node kept, the form reviewed in GitHub #861, 4,200 to 4,216 for
/// IRI nodes]
fn assert_a_term_costs_what_a_bare_string_does(shape: &Shape) {
    warm_up();
    let bare = Shape {
        name: "bare-string terms",
        build: |n| nodes_with_terms(r#""http://qudt.org/vocab/unit/K""#, n),
        loads: true,
    };
    let strings = assert_per_unit(&bare, 4_096, 1_800);
    let each = assert_per_unit(shape, 4_096, 1_800);
    for (term, string) in each.iter().zip(&strings) {
        assert!(
            *term <= string + 64,
            "{}: {each:?} bytes a node against {strings:?} for bare strings",
            shape.name
        );
    }
}

#[test]
fn an_iri_node_term_costs_the_read_its_box_and_no_map_node() {
    assert_a_term_costs_what_a_bare_string_does(&Shape {
        name: "IRI-node terms",
        build: |n| nodes_with_terms(r#"{"@id":"http://qudt.org/vocab/unit/K"}"#, n),
        loads: true,
    });
}

#[test]
fn a_typed_literal_term_costs_the_read_its_box_and_no_map_node() {
    assert_a_term_costs_what_a_bare_string_does(&Shape {
        name: "typed-literal terms",
        build: |n| {
            let term = r#"{"@value":"K","@type":"http://www.w3.org/2001/XMLSchema#string"}"#;
            nodes_with_terms(term, n)
        },
        loads: true,
    });
}

#[test]
fn mixed_shapes_cost_what_each_costs_alone() {
    // Every shape at once, scaled together: the peak is at most the sum of each shape's ceiling
    // for its units, so no shape costs more beside another. [measured: 525,342, 1,064,454 and
    // 2,142,678 against ceilings of 1,171,600, 2,343,200 and 4,686,400; before issue #875,
    // 1,575,551, 3,147,359 and 6,290,975]
    warm_up();
    let mixed = |n: usize| {
        beside(
            &[
                format!(r#"{{"@id":"urn:a","S231:value":[{}]}}"#, repeat("0", n)),
                format!(r#"{{"@id":"urn:b","S231:max":[{}]}}"#, repeat("[0]", n / 2)),
                format!(
                    r#"{{"@id":"urn:c","S231:hasOutput":[{}]}}"#,
                    repeat(r#"{"@id":"urn:a"}"#, n)
                ),
                format!(r#"{{"@id":"urn:d","x":[{}]}}"#, repeat("0", n)),
                format!(r#"{{"@id":"urn:e","y":[{}]}}"#, repeat(r#"{"":0}"#, n / 8)),
                format!(
                    r#"{{"@id":"urn:f","z":[{}]}}"#,
                    repeat(&nested(100), n / 404)
                ),
            ]
            .join(","),
        )
    };
    let (model, _) = read(MODEL.as_bytes());
    for scale in [1, 2, 4] {
        let n = 4_040 * scale;
        let document = mixed(n);
        let (reader, outcome) = read(&document);
        outcome.expect("every shape here reads");
        let ceiling = (100 + 70 + 105 + 8) * n as u64 + 10 * (n / 4) as u64 + 18 * n as u64 / 4;
        let peak = reader.bytes_max - model.bytes_max;
        assert!(peak <= ceiling, "{n}: a peak of {peak}, past {ceiling}");
        let (facade, loaded) = load(&document);
        loaded.expect("and loads");
        assert!(facade.bytes_max <= reader.bytes_max + 64 * 1_024);
    }
}

/// The list elements [`MODEL`] writes, which count against the list budget beside a shape's.
const MODEL_LIST_ELEMENTS: usize = 13;

/// The values [`MODEL`] holds as plain JSON (its `@context`'s two members and its root's
/// `cdlLineNumStart`), which count against the value budget beside a shape's.
const MODEL_JSON_VALUES: usize = 3;

/// The one budget refusal `result` carries, with its full message.
fn assert_refused(result: Result<(), CxfError>, message: &str) {
    let Err(CxfError::Validation { diagnostics, .. }) = result else {
        panic!("past the budget: {result:?}");
    };
    assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
    assert_eq!(diagnostics[0].code, DiagCode::ResourceLimitExceeded);
    assert_eq!(diagnostics[0].subject, None);
    assert_eq!(diagnostics[0].message, message);
}

/// The one budget refusal the facade's load of `document` carries, at no more than `peak` bytes,
/// and at no more than twice that where the host asks for a receipt of the refusal.
fn assert_load_refused(document: &[u8], message: &str, peak: u64) {
    let (facade, loaded) = load(document);
    let Err(OcError::Cxf { source: error, .. }) = loaded else {
        panic!("the facade refuses it at import: {loaded:?}");
    };
    assert_refused(Err(error), message);
    assert!(
        facade.bytes_max <= peak,
        "the load peaked at {}",
        facade.bytes_max
    );
    let mut engine = Engine::new();
    let mut refused = false;
    let receipt = measure(|| refused = engine.load_cxf_with_receipt(document).is_err());
    assert!(refused, "and refuses it with a receipt");
    assert!(
        receipt.bytes_max <= 2 * peak,
        "the load with a receipt peaked at {}",
        receipt.bytes_max
    );
}

#[test]
fn the_list_budget_admits_its_limit_and_refuses_one_more_before_anything_is_built() {
    // A value list beside the minimal loop, its elements and the loop's together one short of
    // the budget, at it and one past it. At or under it the document loads, at the peak of a list
    // that grows to room for 2^20 elements and is shrunk to its length: room for at most
    // 2 × 2^20 elements of 32 bytes at once. [measured: 67,127,700 and 67,127,732 for the reads
    // one short of the budget and at it; 151,020,239 with a 72-byte value slot; on the base
    // before issue #847, a list of 2^20 zeros alone would read at about 268 MB]
    warm_up();
    let list = |elements: usize| {
        beside(&format!(
            r#"{{"@id":"urn:x","S231:value":[{}]}}"#,
            repeat("0", elements - MODEL_LIST_ELEMENTS)
        ))
    };
    let (model, _) = read(MODEL.as_bytes());
    let ceiling = model.bytes_max + 2 * (MAX_DOCUMENT_LIST_ELEMENTS as u64) * 32 + 1_024 * 1_024;
    for elements in [MAX_DOCUMENT_LIST_ELEMENTS - 1, MAX_DOCUMENT_LIST_ELEMENTS] {
        let document = list(elements);
        let (reader, outcome) = read(&document);
        outcome.expect("a document of the budget reads");
        assert!(
            reader.bytes_max <= ceiling,
            "{elements}: {}",
            reader.bytes_max
        );
        let (facade, loaded) = load(&document);
        loaded.expect("and loads");
        assert!(facade.bytes_max <= reader.bytes_max + 64 * 1_024);
    }
    // One element more is refused before the document is parsed: the count builds nothing, and
    // the refusal costs its one diagnostic, since the document has no escaped text, long number
    // or deep nesting (`cxf_node_cost.rs` has those). [measured: 584 for the read and the load,
    // 1,286 for the load with a receipt]
    let past = list(MAX_DOCUMENT_LIST_ELEMENTS + 1);
    let message = "CXF document's lists hold more than 1048576 elements, the most one document \
                   may hold in @type, S231:label, the edges and S231:value, min, max and \
                   nominal: the reader holds each element in a slot of its own, so it counts \
                   them before it builds any. Remedy: split the model.";
    let (reader, outcome) = read(&past);
    assert_refused(outcome, message);
    assert!(
        reader.bytes_max <= 1_024,
        "the refusal peaked at {}",
        reader.bytes_max
    );
    assert_load_refused(&past, message, 1_024);
}

#[test]
fn the_value_budget_admits_its_limit_and_refuses_one_more_before_anything_is_built() {
    warm_up();
    let message = "CXF document holds more than 65536 values as plain JSON, the most one \
                   document may hold in its @context, in keys no field models and in terms of \
                   no modeled shape: the reader keeps each as text to write it back, so it \
                   counts them before it reads any. Remedy: remove annotations the engine does \
                   not read.";
    // A pass-through list beside the minimal loop: the key, its elements and the loop's values
    // one short of the budget, at it and one past it. [measured: the refusal 650 for the read
    // and for the load, 1,383 for the load with a receipt]
    let list = |values: usize| {
        beside(&format!(
            r#"{{"@id":"urn:x","x":[{}]}}"#,
            repeat("0", values - MODEL_JSON_VALUES - 1)
        ))
    };
    for values in [MAX_DOCUMENT_JSON_VALUES - 1, MAX_DOCUMENT_JSON_VALUES] {
        let document = list(values);
        read(&document).1.expect("a document of the budget reads");
        load(&document).1.expect("and loads");
    }
    let past = list(MAX_DOCUMENT_JSON_VALUES + 1);
    let (reader, outcome) = read(&past);
    assert_refused(outcome, message);
    assert!(
        reader.bytes_max <= 1_024,
        "the refusal peaked at {}",
        reader.bytes_max
    );
    assert_load_refused(&past, message, 1_024);
    // Maps nested 100 deep, the costliest values before issue #875 (a map node of 632 bytes
    // each), fill the budget exactly and load at the cost of their text, held once and written
    // in a buffer that grows by doubling. [measured: 836,159 above the minimal loop's read for a
    // 331,136-byte document, 13 a value; 41,039,487, 626 a value, before issue #875]
    let (model, _) = read(MODEL.as_bytes());
    let chains = (MAX_DOCUMENT_JSON_VALUES - MODEL_JSON_VALUES - 1) / 101;
    let last = (MAX_DOCUMENT_JSON_VALUES - MODEL_JSON_VALUES - 1) % 101;
    let mut elements = vec![nested(100); chains];
    elements.push(nested(last - 1));
    let maps = beside(&format!(
        r#"{{"@id":"urn:x","x":[{}]}}"#,
        elements.join(",")
    ));
    let (reader, outcome) = read(&maps);
    outcome.expect("maps that fill the value budget read");
    let peak = reader.bytes_max - model.bytes_max;
    assert!(
        peak <= MAX_DOCUMENT_JSON_VALUES as u64 * 20,
        "the maps peaked at {peak}"
    );
    let (facade, loaded) = load(&maps);
    loaded.expect("and load");
    assert!(facade.bytes_max <= reader.bytes_max + 64 * 1_024);
    // One level deeper is one value past it.
    let mut deeper = vec![nested(100); chains];
    deeper.push(nested(last));
    let past = beside(&format!(r#"{{"@id":"urn:x","x":[{}]}}"#, deeper.join(",")));
    assert_refused(read(&past).1, message);
}
