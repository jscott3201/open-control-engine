//! The documents that cost a read or a load the most, each built from the growth rule or the
//! budget it leans on (issue #1502).
//!
//! Random and convenient documents miss the worst case: each time a search handed in its
//! heaviest find, a reviewer built a heavier one. So every document here is made on purpose. An
//! array that doubles is filled to just past a doubling, where it holds its old room and twice
//! that at once; names are as short as an absolute IRI can be where the count of records matters
//! and as long as a budget lets them where the text does; and what is at its worst at the same
//! line of the reader is put into one document. `docs/host-responsibilities.md` names them.

use oce_api::MAX_CXF_BYTES;
use oce_cxf::{MAX_DOCUMENT_LIST_ELEMENTS, MAX_DOCUMENT_NODES};

use super::{
    CALENDARS, CROSSED, DRIVEN, EVERYTHING_CROSSED, EXPANDED, EXPRESSION_DEPTH, FAN, LISTS,
    LONG_NAMES, NAMED_ELEMENTS, REFERENCES, REPLICATED, WINDOW,
};

const CDL: &str = "http://example.org#Buildings.Controls.OBC.CDL";
const REAL: &str = r#""S231:isOfDataType":{"@id":"S231:Real"}"#;
const BOOLEAN: &str = r#""S231:isOfDataType":{"@id":"S231:Boolean"}"#;

/// The most elements one array may hold (`oce-expr`'s `MAX_ARRAY_ELEMENTS`), restated.
const ARRAY_ELEMENTS: usize = 1 << 20;

/// A document of `nodes`, whose `@context` binds `bound` beside the vocabulary.
fn document(bound: &[(&str, &str)], nodes: &[String]) -> Vec<u8> {
    let bound: String = bound
        .iter()
        .map(|(prefix, iri)| format!(r#","{prefix}":"{iri}""#))
        .collect();
    let context = format!(r#"{{"S231":"http://data.ashrae.org/S231#"{bound}}}"#);
    format!(r#"{{"@context":{context},"@graph":[{}]}}"#, nodes.join(",")).into_bytes()
}

/// One reference, or a list of them: 14 bytes for each of a three-character identifier.
fn references<S: AsRef<str>>(ids: &[S]) -> String {
    let written: Vec<String> = ids
        .iter()
        .map(|id| format!(r#"{{"@id":"{}"}}"#, id.as_ref()))
        .collect();
    match written.as_slice() {
        [one] => one.clone(),
        _ => format!("[{}]", written.join(",")),
    }
}

/// Distinct absolute IRIs, the shortest first: a letter, a colon and one to three characters.
fn short_iris() -> impl Iterator<Item = String> {
    const LETTERS: &str = "abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ";
    const NAMES: &str =
        "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_~!$&'()*+,;=@/?";
    (1..=3u32).flat_map(|width| {
        LETTERS.chars().flat_map(move |scheme| {
            (0..NAMES.len().pow(width)).map(move |mut at| {
                let mut name = String::new();
                for _ in 0..width {
                    name.insert(0, char::from(NAMES.as_bytes()[at % NAMES.len()]));
                    at /= NAMES.len();
                }
                format!("{scheme}:{name}")
            })
        })
    })
}

/// A block of one input and one output, with the typed nodes of both.
fn block(id: &str, class: &str, data_type: &str) -> [String; 3] {
    [
        format!(
            r#"{{"@id":"{id}","@type":"{CDL}.{class}","S231:hasInput":{{"@id":"{id}.u"}},"S231:hasOutput":{{"@id":"{id}.y"}}}}"#
        ),
        format!(r#"{{"@id":"{id}.u",{data_type}}}"#),
        format!(r#"{{"@id":"{id}.y",{data_type}}}"#),
    ]
}

/// A `Constant` whose parameter is `expression`.
fn one_parameter(expression: &str) -> Vec<u8> {
    let nodes = [
        r#"{"@id":"u:M","@type":"S231:Block","S231:containsBlock":{"@id":"u:g"},"S231:hasOutput":{"@id":"u:M.y"}}"#.to_owned(),
        format!(r#"{{"@id":"u:g","@type":"{CDL}.Reals.Sources.Constant","S231:hasParameter":{{"@id":"u:g.k"}},"S231:hasOutput":{{"@id":"u:g.y"}}}}"#),
        format!(r#"{{"@id":"u:g.k","S231:value":"{expression}"}}"#),
        r#"{"@id":"u:g.y","@type":"S231:RealOutput","S231:isConnectedTo":{"@id":"u:M.y"}}"#.to_owned(),
        r#"{"@id":"u:M.y","@type":"S231:RealOutput"}"#.to_owned(),
    ];
    document(&[], &nodes)
}

/// An array of 2^20 elements whose one subscript is taken from another such array, 16 deep: each
/// is built, and held, before the subscript inside it is read. It fits the fuel, so it loads.
pub(super) fn nested_subscripts() -> Vec<u8> {
    let mut expression = "1".to_owned();
    for depth in 0..EXPRESSION_DEPTH {
        // The outermost array leaves the fuel that the subscripts themselves take.
        let spare = if depth + 1 == EXPRESSION_DEPTH {
            200
        } else {
            0
        };
        expression = format!("(1:{})[{expression}]", ARRAY_ELEMENTS - spare);
    }
    one_parameter(&expression)
}

/// A comprehension over 2^20 values whose body is another, 16 deep, with a full range innermost.
/// Each level holds its range and room for its results, which no fuel is charged for, while its
/// body runs for the first time; the innermost body then runs out of fuel.
pub(super) fn nested_comprehensions() -> Vec<u8> {
    one_parameter(&comprehension())
}

fn comprehension() -> String {
    // 40 elements a level leave the fuel for the innermost range.
    let mut expression = format!("(1:{ARRAY_ELEMENTS})[1]");
    for _ in 0..EXPRESSION_DEPTH {
        expression = format!("{{{expression} for i in 1:{}}}[1]", ARRAY_ELEMENTS - 40);
    }
    expression
}

/// [`REFERENCES`] to identifiers that name no node, all on the typed input of one nested
/// composite: with a single typed nested port, each endpoint of the document gets a record.
pub(super) fn references_beside_a_nested_port() -> Vec<u8> {
    let targets: Vec<String> = short_iris().take(REFERENCES).collect();
    let mut nodes = vec![
        r#"{"@id":"u:M","@type":"S231:Block","S231:containsBlock":{"@id":"u:c"}}"#.to_owned(),
        r#"{"@id":"u:c","@type":"S231:Block","S231:containsBlock":{"@id":"u:b"},"S231:hasInput":{"@id":"u:c.u"}}"#.to_owned(),
    ];
    nodes.extend(block("u:b", "Logical.Not", BOOLEAN));
    nodes.push(format!(
        r#"{{"@id":"u:c.u",{BOOLEAN},"S231:isConnectedTo":{}}}"#,
        references(&targets)
    ));
    document(&[], &nodes)
}

/// What [`crossed`] writes beside its edges.
struct Crossed {
    /// Root inputs, each connected to every one of the root outputs: `inputs × outputs` edges of
    /// 14 bytes, each of which becomes a pass-through block and two connectors before the
    /// document is refused for its multiply driven outputs.
    inputs: usize,
    outputs: usize,
    /// Whether each of the root outputs has a node with a `min` that is no number: a finding, which
    /// every pair that reads the output raises again.
    refused_minimum: bool,
    /// [`nested_comprehensions`]' expression, as the `min` of the output read last.
    expression: bool,
    /// The elements of a written array, and the characters of its parameter's name, which each
    /// element's own name repeats.
    elements: usize,
    name: usize,
    /// Root inputs of one nested composite's input, which drives as many root outputs: `fan²`
    /// pairs that the document does not write.
    fan: usize,
    /// References under a prefix, and the characters the `@context` binds it to.
    expanded: usize,
    prefix: usize,
}

/// One root input connected to one root output, for the documents that fill another budget.
const ONE_PAIR: Crossed = Crossed {
    inputs: 1,
    outputs: 1,
    refused_minimum: false,
    expression: false,
    elements: 0,
    name: 0,
    fan: 0,
    expanded: 0,
    prefix: 0,
};

/// 8 MiB of edges from root inputs to root outputs.
pub(super) fn crossed_roots() -> Vec<u8> {
    let [inputs, outputs] = CROSSED;
    crossed(Crossed {
        inputs,
        outputs,
        ..ONE_PAIR
    })
}

/// One array whose elements' names fill their budget.
pub(super) fn long_element_names() -> Vec<u8> {
    let [elements, name] = NAMED_ELEMENTS;
    crossed(Crossed {
        elements,
        name,
        ..ONE_PAIR
    })
}

/// References that a prefix of the `@context` fills its budget with.
pub(super) fn long_prefix() -> Vec<u8> {
    let [expanded, prefix] = EXPANDED;
    crossed(Crossed {
        expanded,
        prefix,
        ..ONE_PAIR
    })
}

/// A nested input whose drivers and targets fill the budget of a boundary's pairs.
pub(super) fn fanned_boundary() -> Vec<u8> {
    crossed(Crossed {
        fan: FAN,
        ..ONE_PAIR
    })
}

/// All of these in one document, with a list of findings: the heaviest read found.
pub(super) fn everything() -> Vec<u8> {
    let [inputs, outputs] = EVERYTHING_CROSSED;
    let [elements, name] = NAMED_ELEMENTS;
    let [expanded, prefix] = EXPANDED;
    crossed(Crossed {
        inputs,
        outputs,
        refused_minimum: true,
        expression: true,
        elements,
        name,
        fan: FAN,
        expanded,
        prefix,
    })
}

/// Root inputs crossed with root outputs, beside whatever else `parts` asks for.
fn crossed(parts: Crossed) -> Vec<u8> {
    let mut iris =
        short_iris().filter(|iri| iri.len() == 3 && !iri.starts_with(['u', 'S', 'c', 'L']));
    let inputs: Vec<String> = iris.by_ref().take(parts.inputs).collect();
    let outputs: Vec<String> = iris.take(parts.outputs).collect();
    assert_eq!(outputs.len(), parts.outputs, "short names for every output");
    let fan_inputs: Vec<String> = (0..parts.fan).map(|i| format!("u:fi{i}")).collect();
    let fan_outputs: Vec<String> = (0..parts.fan).map(|i| format!("u:fo{i}")).collect();
    let last = "u:zz".to_owned();
    let array = format!("u:{}", "p".repeat(parts.name));

    let root_inputs = [&inputs[..], &fan_inputs, &["u:Z".to_owned()]].concat();
    let root_outputs = [&outputs[..], &fan_outputs, std::slice::from_ref(&last)].concat();
    let mut nodes = vec![format!(
        r#"{{"@id":"u:M","@type":"S231:Block","S231:containsBlock":{},"S231:hasInput":{},"S231:hasOutput":{}}}"#,
        references(&["u:b", "u:c"]),
        references(&root_inputs),
        references(&root_outputs)
    )];
    let parameter = if parts.elements > 0 {
        format!(r#","S231:hasParameter":{{"@id":"{array}"}}"#)
    } else {
        String::new()
    };
    let [leaf, leaf_input, leaf_output] = block("u:b", "Reals.Abs", REAL);
    let leaf = format!(
        "{}{parameter}}}",
        leaf.strip_suffix('}').expect("an object")
    );
    nodes.extend([leaf, leaf_input, leaf_output]);
    nodes.push(r#"{"@id":"u:c","@type":"S231:Block","S231:containsBlock":{"@id":"u:d"},"S231:hasInput":{"@id":"u:c.u"},"S231:hasOutput":{"@id":"u:c.y"}}"#.to_owned());
    nodes.extend(block("u:d", "Reals.Abs", REAL));
    nodes.push(format!(
        r#"{{"@id":"u:c.u",{REAL},"S231:isConnectedTo":{}}}"#,
        references(&[&["u:d.u".to_owned()], &fan_outputs[..]].concat())
    ));
    if parts.elements > 0 {
        nodes.push(format!(
            r#"{{"@id":"{array}","S231:isArray":true,"S231:numberDimensions":1,"S231:sizeOfDimensions":"({})","S231:value":[{}]}}"#,
            parts.elements,
            vec!["0"; parts.elements].join(",")
        ));
    }
    let every_output = references(&outputs);
    nodes.extend(
        inputs.iter().map(|input| {
            format!(r#"{{"@id":"{input}",{REAL},"S231:isConnectedTo":{every_output}}}"#)
        }),
    );
    nodes.extend(fan_inputs.iter().map(|input| {
        format!(r#"{{"@id":"{input}",{REAL},"S231:isConnectedTo":{{"@id":"u:c.u"}}}}"#)
    }));
    let prefix = format!("x:{}", "y".repeat(parts.prefix));
    let mut bound = Vec::new();
    if parts.expanded > 0 {
        bound.push(("L", prefix.as_str()));
        let expanded: Vec<String> = (0..parts.expanded).map(|i| format!("L:{i}")).collect();
        nodes.push(format!(
            r#"{{"@id":"u:c.y",{REAL},"S231:isConnectedTo":{}}}"#,
            references(&expanded)
        ));
    }
    let some: Vec<String> = outputs.iter().take(200).cloned().collect();
    nodes.push(format!(
        r#"{{"@id":"u:Z",{REAL},"S231:isConnectedTo":{}}}"#,
        references(
            &[
                &["u:b.u".to_owned()],
                &some[..],
                std::slice::from_ref(&last)
            ]
            .concat()
        )
    ));
    if parts.refused_minimum {
        nodes.extend(
            outputs
                .iter()
                .map(|output| format!(r#"{{"@id":"{output}",{REAL},"S231:min":"x"}}"#)),
        );
    }
    let minimum = if parts.expression {
        format!(r#","S231:min":"{}""#, comprehension())
    } else {
        String::new()
    };
    nodes.push(format!(r#"{{"@id":"{last}",{REAL}{minimum}}}"#));
    document(&bound, &nodes)
}

/// [`LISTS`] of `"0"`, which one `Constant` lists twice, so that the second listing is refused
/// after the first was resolved. Each parameter's name is `name` characters
/// longer than it needs. The node budget is filled with nodes that hold a key no field models and
/// as many boxed terms as 8 MiB leave room for.
pub(super) fn repeated_lists_beside_boxed_terms(name: usize) -> Vec<u8> {
    let [lists, elements] = LISTS;
    let pad = "p".repeat(name);
    let mut listed: Vec<String> = (0..lists).map(|i| format!("u:{pad}q{i}")).collect();
    let values = vec![r#""0""#; elements].join(",");
    let mut nodes: Vec<String> = listed
        .iter()
        .map(|id| {
            format!(
                r#"{{"@id":"{id}","S231:isArray":true,"S231:numberDimensions":1,"S231:sizeOfDimensions":"({elements})","S231:value":[{values}]}}"#
            )
        })
        .collect();
    listed.extend(listed.clone());
    nodes.push(
        r#"{"@id":"u:M","@type":"S231:Block","S231:containsBlock":{"@id":"u:c"}}"#.to_owned(),
    );
    nodes.push(format!(
        r#"{{"@id":"u:c","@type":"{CDL}.Reals.Sources.Constant","S231:hasOutput":{{"@id":"u:c.y"}},"S231:hasParameter":{}}}"#,
        references(&listed)
    ));
    nodes.push(r#"{"@id":"u:c.y","@type":"S231:RealOutput"}"#.to_owned());
    let mut filler: Vec<String> = (0..MAX_DOCUMENT_NODES - nodes.len())
        .map(|i| format!(r#""@id":"n:{i}""#))
        .collect();
    let written = document(&[], &nodes).len() + filler.iter().map(|n| n.len() + 3).sum::<usize>();
    let mut room = MAX_CXF_BYTES - written - 10;
    for term in [
        r#","":0"#,
        r#","S231:unit":"""#,
        r#","S231:quantity":"""#,
        r#","S231:displayUnit":"""#,
        r#","S231:min":0"#,
    ] {
        let held = filler.len().min(room / term.len());
        filler[..held]
            .iter_mut()
            .for_each(|node| node.push_str(term));
        room -= held * term.len();
    }
    nodes.extend(filler.iter().map(|node| format!("{{{node}}}")));
    document(&[], &nodes)
}

/// Zeros in lists nested in each other, each list left open just past a doubling while the next is
/// read and the last just past the largest: together the element budget, less 233.
pub(super) fn nested_lists() -> Vec<u8> {
    let sizes = (8..=18)
        .rev()
        .chain([19])
        .map(|power| (1usize << power) + 1);
    let mut value = String::new();
    let mut elements = 0;
    for size in sizes {
        value.push('[');
        value.push_str(&vec!["0"; size].join(","));
        value.push(',');
        elements += size + 1;
    }
    assert_eq!(elements - 1, MAX_DOCUMENT_LIST_ELEMENTS - 233);
    value.truncate(value.len() - 1);
    value.push_str(&"]".repeat(12));
    document(&[], &[format!(r#"{{"@id":"u:x","S231:value":{value}}}"#)])
}

/// Blocks under a long prefix, each of six derived outputs whose names repeat the block's: text
/// that the document does not write.
pub(super) fn long_named_blocks() -> Vec<u8> {
    let [count, prefix] = LONG_NAMES;
    let ids: Vec<String> = (0..count).map(|i| format!("L:{i}")).collect();
    let mut nodes = vec![
        format!(
            r#"{{"@id":"u:M","@type":"S231:Block","S231:containsBlock":{}}}"#,
            references(&ids)
        ),
        zero_time(),
    ];
    nodes.extend(ids.iter().map(|id| calendar(id)));
    let prefix = format!("x:{}", "y".repeat(prefix));
    document(&[("L", &prefix), ("c", &sources())], &nodes)
}

fn sources() -> String {
    format!("{CDL}.Reals.Sources.")
}

fn zero_time() -> String {
    r#"{"@id":"u:p.zerTim","S231:value":"Buildings.Controls.OBC.CDL.Types.ZeroTime.NY2017"}"#
        .to_owned()
}

/// A `CalendarTime`, the class with the most ports a node: its six outputs need none of their own.
fn calendar(id: &str) -> String {
    format!(
        r#"{{"@id":"{id}","@type":"c:CalendarTime","S231:hasParameter":{{"@id":"u:p.zerTim"}},"S231:hasInstance":{{"@id":"{id}.day"}}}}"#
    )
}

/// A `TimeTable` of `rows` and `columns`, whose cells are parameters each, beside `calendars`
/// blocks: a model past the canonical encoding's budget, which the load checks after all its rules.
pub(super) fn beside_a_table([calendars, rows, columns]: [usize; 3]) -> Vec<u8> {
    let ids: Vec<String> = (0..calendars).map(|i| format!("u:{i:x}")).collect();
    let outputs: Vec<String> = (1..columns).map(|i| format!("u:T.y_{i}")).collect();
    let contained = [&["u:T".to_owned()], &ids[..]].concat();
    let zeros = ",0".repeat(columns - 1);
    let cells: Vec<String> = (0..rows).map(|row| format!("{row}{zeros}")).collect();
    let mut nodes = vec![
        format!(
            r#"{{"@id":"u:M","@type":"S231:Block","S231:containsBlock":{}}}"#,
            references(&contained)
        ),
        format!(
            r#"{{"@id":"u:T","@type":"c:TimeTable","S231:hasParameter":{},"S231:hasOutput":{}}}"#,
            references(&["u:T.table", "u:T.extrapolation"]),
            references(&outputs)
        ),
        r#"{"@id":"u:T.extrapolation","S231:value":"Buildings.Controls.OBC.CDL.Types.Extrapolation.HoldLastPoint"}"#.to_owned(),
        format!(
            r#"{{"@id":"u:T.table","S231:isArray":true,"S231:numberDimensions":2,"S231:sizeOfDimensions":"({rows}, {columns})","S231:value":[{}]}}"#,
            cells.join(",")
        ),
        zero_time(),
    ];
    nodes.extend(
        outputs
            .iter()
            .map(|id| format!(r#"{{"@id":"{id}",{REAL}}}"#)),
    );
    nodes.extend(ids.iter().map(|id| calendar(id)));
    document(&[("c", &sources())], &nodes)
}

/// A model that loads and holds the most: connectors by the `CalendarTime`, a full run state, full
/// labels, and one root input passed through to a root output. That one pair adds two connectors to
/// an array sized for the others, which doubles it. The other nodes are outputs of a replicator
/// that nothing reads, so they cost no canonical byte. Each is an `AnalogOutput`, about which the
/// load keeps a warning, has two attributes, and is named under a prefix of the `@context`.
pub(super) fn calendars() -> Vec<u8> {
    let [driven_blocks, label] = DRIVEN;
    let ids: Vec<String> = (0..CALENDARS).map(|i| format!("u:{i:x}")).collect();
    let driven: Vec<String> = (0..driven_blocks).map(|i| format!("u:A{i}")).collect();
    let driven_inputs: Vec<String> = driven.iter().map(|id| format!("{id}.u")).collect();
    let [outputs, prefix] = REPLICATED;
    let prefix = format!("x:{}", "y".repeat(prefix));
    let replicated: Vec<String> = (1..=outputs).map(|i| format!("L:v.y_{i}")).collect();
    let owned = |ids: &[&str]| ids.iter().map(|id| (*id).to_owned()).collect::<Vec<_>>();
    let contained = [&ids[..], &owned(&["u:w", "u:A"]), &driven, &owned(&["L:v"])].concat();

    let mut nodes = vec![
        format!(
            r#"{{"@id":"u:M","@type":"S231:Block","S231:containsBlock":{},"S231:hasInput":{},"S231:hasOutput":{{"@id":"u:M.o"}}}}"#,
            references(&contained),
            references(&["u:M.t", "u:M.u", "u:M.i"])
        ),
        zero_time(),
    ];
    nodes.extend(ids.iter().map(|id| calendar(id)));
    nodes.push(format!(
        r#"{{"@id":"u:M.u",{REAL},"S231:isConnectedTo":{}}}"#,
        references(&["u:w.u", "u:A.u", "L:v.u"])
    ));
    nodes.push(format!(
        r#"{{"@id":"u:M.t",{BOOLEAN},"S231:isConnectedTo":{{"@id":"u:w.trigger"}}}}"#
    ));
    nodes.push(format!(
        r#"{{"@id":"u:w","@type":"{CDL}.Discrete.TriggeredMovingMean","S231:hasParameter":{{"@id":"u:w.n"}},"S231:hasInput":{},"S231:hasOutput":{{"@id":"u:w.y"}}}}"#,
        references(&["u:w.u", "u:w.trigger"])
    ));
    nodes.push(format!(r#"{{"@id":"u:w.n","S231:value":{WINDOW}}}"#));
    nodes.push(format!(r#"{{"@id":"u:w.u",{REAL}}}"#));
    nodes.push(format!(r#"{{"@id":"u:w.trigger",{BOOLEAN}}}"#));
    nodes.push(format!(r#"{{"@id":"u:w.y",{REAL}}}"#));
    let [driver, driver_input, _] = block("u:A", "Reals.Abs", REAL);
    nodes.extend([driver, driver_input]);
    nodes.push(format!(
        r#"{{"@id":"u:A.y",{REAL},"S231:quantity":"{}","S231:isConnectedTo":{}}}"#,
        "Q".repeat(label),
        references(&driven_inputs)
    ));
    nodes.extend(driven.iter().flat_map(|id| block(id, "Reals.Abs", REAL)));
    nodes.push(format!(
        r#"{{"@id":"L:v","@type":"{CDL}.Routing.RealScalarReplicator","S231:hasParameter":{{"@id":"L:v.nout"}},"S231:hasInput":{{"@id":"L:v.u"}},"S231:hasOutput":{}}}"#,
        references(&replicated)
    ));
    nodes.push(format!(r#"{{"@id":"L:v.nout","S231:value":{outputs}}}"#));
    nodes.push(format!(r#"{{"@id":"L:v.u",{REAL}}}"#));
    nodes.extend(replicated.iter().map(|id| {
        format!(r#"{{"@id":"{id}","@type":"S231:AnalogOutput","S231:min":0,"S231:unit":"a"}}"#)
    }));
    nodes.push(format!(
        r#"{{"@id":"u:M.i",{REAL},"S231:isConnectedTo":{{"@id":"u:M.o"}}}}"#
    ));
    nodes.push(format!(r#"{{"@id":"u:M.o",{REAL}}}"#));
    document(&[("c", &sources()), ("L", &prefix)], &nodes)
}
