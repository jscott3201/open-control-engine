//! What a refusal list costs a load, in requested bytes and allocations and never in elapsed time
//! (GitHub issue #695; `TESTING.md`: cost is asserted with deterministic measures).
//!
//! A diagnostic may display a canonical node ID in both subject and message. Reader and
//! resolver diagnostics bound that display while lookup and sorting use full identities.
//! The list holds at most
//! 8 MiB of message and subject text, a subject counted for every diagnostic that carries it; the
//! first diagnostic that does not fit ends the list, and one `resource-limit-exceeded` error
//! counts that diagnostic and every later one and names the first of them.
//!
//! Each case of [`ROUTES`] or [`EXCERPT_ROUTES`] raises a diagnostic per item of a list the
//! document sets (the keys of a node, its `@type` tokens, its references), about one string the
//! document also sets. Every case is loaded through `Engine::load_cxf` at 400 and at 1,600 items
//! on a 256 KiB `@id` and held to:
//!
//! - **a peak** of the list's budget plus a fixed multiple of the document's bytes;
//! - **a total** of requested bytes that grows by a fixed amount an item between the two sizes,
//!   never by the string's length: once the list has ended, a finding is counted and nothing is
//!   built for it;
//! - **allocations** that grow by a fixed number an item;
//! - **the count**: every finding is listed or counted in the closing error.
//!
//! A second document lists findings from earlier graph nodes before the route runs.
//! Both sizes then close on the route's own short subject. The long-owner cases
//! separately measure display sharing.
//!
//! The budget itself is pinned at its edge by a case of known size: the findings that fit are
//! listed whole with no closing error, and one more finding adds only the closing error.
//!
//! Two more measures say what the budget is worth to a host. A receipt, which copies every
//! record's subject, holds no more than the budget again. And what a returned refusal holds is
//! its text and a fixed amount for each diagnostic, with no spare capacity in a message.
//!
//! Measured with `allocation-counter`, whose counters are local to the measuring thread. The
//! ceilings have headroom over what was measured (in brackets); the headroom is far under the
//! cost of one copied `@id` an item. What this cannot see: work that allocates nothing.

use allocation_counter::{AllocationInfo, measure};
use oce_api::Engine;
use oce_diag::{DiagCode, Diagnostic};

const MODEL: &str = include_str!("../../oce-cxf/tests/fixtures/minimal_loop.jsonld");

/// The reader's budget of message and subject text (`oce_diag::MAX_DIAGNOSTIC_TEXT_BYTES`),
/// restated so this test fails if the budget moves without review.
const BUDGET: usize = 8 * 1024 * 1024;

/// The length of the long `@id` every case is measured on.
const ID_BYTES: usize = 256 * 1024;

/// The item counts every case is measured at.
const ITEMS: [usize; 2] = [400, 1_600];

/// A node `@id` of `bytes` bytes.
fn long_id(bytes: usize) -> String {
    let stem = "urn:long:";
    format!("{stem}{}", "x".repeat(bytes - stem.len()))
}

/// [`MODEL`] with `terms` added to its `@context` and `node` appended to its `@graph`.
fn with_node(terms: &str, node: &str) -> String {
    with_node_in(MODEL, terms, node)
}

/// `model`, an edit of [`MODEL`], with `terms` added to its `@context` and `node` appended to
/// its `@graph`.
fn with_node_in(model: &str, terms: &str, node: &str) -> String {
    let context = "\"base\": \"http://example.org#\"";
    let last = "\"S231:isOfDataType\": { \"@id\": \"S231:Boolean\" } }\n  ]";
    assert_eq!(model.matches(context).count(), 1);
    assert_eq!(model.matches(last).count(), 1);
    model
        .replacen(context, &format!("{context}{terms}"), 1)
        .replacen(
            last,
            &format!("\"S231:isOfDataType\": {{ \"@id\": \"S231:Boolean\" }} }},\n{node}\n  ]"),
            1,
        )
}

/// [`MODEL`] with one more node, `@id` `id`, carrying `members` (JSON members, comma separated).
pub(crate) fn with_long_node(terms: &str, id: &str, members: &str) -> Vec<u8> {
    with_node(terms, &format!("{{ \"@id\": \"{id}\", {members} }}")).into_bytes()
}

/// `count` strings from `item`, joined with commas.
pub(crate) fn list(count: usize, item: impl Fn(usize) -> String) -> String {
    (0..count).map(item).collect::<Vec<_>>().join(", ")
}

/// `count` distinct spellings of `key` that differ only in surrounding spaces.
fn padded(key: &str, count: usize) -> String {
    list(count, |i| {
        let (before, after) = (i / 40 + 1, i % 40);
        format!("\"{}{key}{}\": 0", " ".repeat(before), " ".repeat(after))
    })
}

/// `count` `@context` terms `<stem><i>` bound to `namespace`, each led by a comma.
fn prefixes(stem: &str, namespace: &str, count: usize) -> String {
    (0..count)
        .map(|i| format!(", \"{stem}{i}\": \"{namespace}\""))
        .collect()
}

/// `model` with a root `S231:hasParameter` list of `<id>.k` and then `items` more declarations
/// that end in `.k`, each of which re-binds the local name `k`.
fn redeclarations(model: &str, id: &str, items: usize) -> Vec<u8> {
    let root = "\"S231:label\": \"MinLoop\",";
    assert_eq!(model.matches(root).count(), 1);
    let again = list(items, |i| format!("{{ \"@id\": \"urn:d{i}.k\" }}"));
    model
        .replacen(
            root,
            &format!("{root} \"S231:hasParameter\": [ {{ \"@id\": \"{id}.k\" }}, {again} ],"),
            1,
        )
        .into_bytes()
}

/// The node of [`MODEL`]'s constant parameter `k`, and the constant's reference to it.
const K_NODE: &str = "{ \"@id\": \"http://example.org#MinLoop.con.k\",\n      \"S231:value\": { \"@value\": \"2.0\", \"@type\": \"http://www.w3.org/2001/XMLSchema#double\" } }";
const K_REFERENCE: &str =
    "\"S231:hasParameter\": { \"@id\": \"http://example.org#MinLoop.con.k\" }";

/// `model`, an edit of [`MODEL`], with its constant listing `k` and then each of `references`
/// (parameter `@id`s), and `nodes` (JSON objects) declared after `k`'s node.
fn with_parameters(model: &str, references: &[String], nodes: &[String]) -> Vec<u8> {
    assert_eq!(model.matches(K_NODE).count(), 1);
    assert_eq!(model.matches(K_REFERENCE).count(), 1);
    let listed: String = references
        .iter()
        .map(|id| format!(", {{ \"@id\": \"{id}\" }}"))
        .collect();
    let declared: String = nodes.iter().map(|node| format!(",\n    {node}")).collect();
    model
        .replacen(
            K_REFERENCE,
            &format!(
                "\"S231:hasParameter\": [ {{ \"@id\": \"http://example.org#MinLoop.con.k\" }}{listed} ]"
            ),
            1,
        )
        .replacen(K_NODE, &format!("{K_NODE}{declared}"), 1)
        .into_bytes()
}

/// A preserved one-dimensional array parameter node `id` of `size` elements with `value`.
fn array_parameter(id: &str, size: usize, value: &str) -> String {
    format!(
        "{{ \"@id\": \"{id}\", \"S231:isArray\": true, \"S231:numberDimensions\": 1, \
         \"S231:sizeOfDimensions\": \"({size})\", \"S231:value\": {value} }}"
    )
}

/// A typed `double` literal whose lexical form is `lexical`.
fn double(lexical: &str) -> String {
    format!(
        "{{ \"@value\": \"{lexical}\", \"@type\": \"http://www.w3.org/2001/XMLSchema#double\" }}"
    )
}

/// [`MODEL`] with the constant's parameter `id` listed `items` times, its value `value`.
fn listed_again(model: &str, id: &str, value: &str, items: usize) -> Vec<u8> {
    let node = format!("{{ \"@id\": \"{id}\", \"S231:value\": {value} }}");
    with_parameters(model, &vec![id.to_owned(); items], &[node])
}

/// One place the reader raises a diagnostic per item, about one long string.
pub(crate) struct Route {
    /// Which pass must have a nearly full list before reading this route.
    pub(crate) prefix: Prefix,
    /// What repeats.
    pub(crate) name: &'static str,
    /// The code of the route's own diagnostics.
    pub(crate) code: DiagCode,
    /// The document with `items` items about the `@id` `id`.
    pub(crate) document: fn(id: &str, items: usize) -> Vec<u8>,
    /// How many diagnostics of the route `items` items raise.
    pub(crate) raised: fn(items: usize) -> usize,
}

pub(crate) fn every_item(items: usize) -> usize {
    items
}

/// The listings of a parameter node the instance path budget admits on the long `@id`, its `k`
/// first: each takes the `@id`, `.` and the name, 262,146 bytes, and 31 of them fit 8 MiB
/// (issue #807). The later ones are refused before their value is read, each with a short
/// diagnostic raised before any non-finite finding.
fn listings_the_instance_path_budget_admits(items: usize) -> usize {
    items.min(30)
}

const EXCERPT_ROUTES: &[Route] = &[
    Route {
        name: "a primitive used as a node type",
        prefix: Prefix::Slot,
        code: DiagCode::MalformedDocument,
        document: |id, items| {
            let types = list(items, |_| "\"S231:Real\"".to_owned());
            with_long_node("", id, &format!("\"@type\": [ {types} ]"))
        },
        raised: every_item,
    },
    Route {
        prefix: Prefix::Repeated,
        name: "a key written twice",
        code: DiagCode::MalformedDocument,
        document: |id, items| {
            let keys = list(items, |i| format!("\"k{i:05}\": 0, \"k{i:05}\": 1"));
            with_long_node("", id, &keys)
        },
        raised: every_item,
    },
    Route {
        name: "a modeled key in surrounding whitespace",
        prefix: Prefix::Property,
        code: DiagCode::MalformedDocument,
        document: |id, items| with_long_node("", id, &padded("S231:min", items)),
        raised: every_item,
    },
    Route {
        name: "an unread hasUnit key in surrounding whitespace",
        prefix: Prefix::Property,
        code: DiagCode::MalformedDocument,
        document: |id, items| with_long_node("", id, &padded("qudt:hasUnit", items)),
        raised: every_item,
    },
    Route {
        name: "a modeled term keyed in a foreign namespace",
        prefix: Prefix::Property,
        code: DiagCode::VocabularyNamespaceMismatch,
        document: |id, items| {
            let terms = prefixes("x", "https://data.ashrae.org/S231#", items);
            with_long_node(&terms, id, &list(items, |i| format!("\"x{i}:min\": 0")))
        },
        raised: every_item,
    },
    Route {
        name: "hasUnit keyed in a near miss of a QUDT namespace",
        prefix: Prefix::Property,
        code: DiagCode::VocabularyNamespaceMismatch,
        document: |id, items| {
            let terms = prefixes("q", "https://qudt.org/schema/qudt#", items);
            with_long_node(&terms, id, &list(items, |i| format!("\"q{i}:hasUnit\": 0")))
        },
        raised: every_item,
    },
    Route {
        name: "a second spelling of one property",
        prefix: Prefix::Property,
        code: DiagCode::MalformedDocument,
        document: |id, items| {
            let terms = prefixes("s", "http://data.ashrae.org/S231#", items + 1);
            let keys = list(items + 1, |i| format!("\"s{i}:min\": 0"));
            with_long_node(&terms, id, &keys)
        },
        raised: every_item,
    },
    Route {
        name: "a relative reference",
        prefix: Prefix::Slot,
        code: DiagCode::RelativeIri,
        document: |id, items| {
            let references = list(items, |_| "{ \"@id\": \"r\" }".to_owned());
            with_long_node("", id, &format!("\"S231:hasInput\": [ {references} ]"))
        },
        raised: every_item,
    },
    Route {
        name: "a type carrying a control character",
        prefix: Prefix::Slot,
        code: DiagCode::MalformedDocument,
        document: |id, items| {
            let types = list(items, |_| "\"\\u200bT\"".to_owned());
            with_long_node("", id, &format!("\"@type\": [ {types} ]"))
        },
        raised: every_item,
    },
    Route {
        name: "an S231 type in surrounding whitespace",
        prefix: Prefix::Slot,
        code: DiagCode::MalformedDocument,
        document: |id, items| {
            let types = list(items, |_| "\" S231:Real\"".to_owned());
            with_long_node("", id, &format!("\"@type\": [ {types} ]"))
        },
        raised: every_item,
    },
    Route {
        name: "a type in a foreign namespace",
        prefix: Prefix::Slot,
        code: DiagCode::VocabularyNamespaceMismatch,
        document: |id, items| {
            let types = list(items, |_| {
                "\"https://data.ashrae.org/S231#Real\"".to_owned()
            });
            with_long_node("", id, &format!("\"@type\": [ {types} ]"))
        },
        raised: every_item,
    },
    Route {
        // A typing token whose expansion is no absolute IRI (issue #636).
        name: "a relative type",
        prefix: Prefix::Slot,
        code: DiagCode::RelativeIri,
        document: |id, items| {
            let types = list(items, |_| "\"CDL.Reals.Add\"".to_owned());
            with_long_node("", id, &format!("\"@type\": [ {types} ]"))
        },
        raised: every_item,
    },
    Route {
        name: "a type that is no S231 term",
        prefix: Prefix::Slot,
        code: DiagCode::MalformedDocument,
        document: |id, items| {
            let types = list(items, |_| "\"S231:NoSuchTerm\"".to_owned());
            with_long_node("", id, &format!("\"@type\": [ {types} ]"))
        },
        raised: every_item,
    },
];

const ROUTES: &[Route] = &[
    Route {
        name: "a reference carrying a key beside its @id",
        prefix: Prefix::Reference,
        code: DiagCode::NonSubsetConstruct,
        document: |id, items| {
            let references = list(items, |_| "{ \"@id\": \"urn:r\", \"x\": 0 }".to_owned());
            with_long_node("", id, &format!("\"S231:hasInput\": [ {references} ]"))
        },
        raised: every_item,
    },
    Route {
        name: "a Modelica construct that survived lowering",
        prefix: Prefix::Guard,
        code: DiagCode::NonSubsetConstruct,
        document: |id, items| {
            with_long_node("", id, &list(items, |i| format!("\"a{i}:extends\": 0")))
        },
        raised: every_item,
    },
    Route {
        name: "a declaration that re-binds a name first declared under a long @id",
        prefix: Prefix::Guard,
        code: DiagCode::MalformedDocument,
        document: |id, items| redeclarations(MODEL, id, items),
        raised: every_item,
    },
    Route {
        // A conditional child makes the specialization pass read the root's declarations too,
        // and withhold what it finds until lowering has read them.
        name: "the same on a composite with a conditional child",
        prefix: Prefix::Guard,
        code: DiagCode::MalformedDocument,
        document: |id, items| {
            let child = "\"S231:label\": \"con\",";
            assert_eq!(MODEL.matches(child).count(), 1);
            let conditional = MODEL.replacen(
                child,
                &format!(
                    "{child} \"S231:isConditionalComponent\": true, \
                     \"S231:conditionalExpression\": \"unknownFlag\","
                ),
                1,
            );
            redeclarations(&conditional, id, items)
        },
        raised: every_item,
    },
    Route {
        // A composite pruned by its guard is never read by lowering, so what the specialization
        // pass withheld for it is released: each finding is built at its release.
        name: "the same in a composite its guard prunes",
        prefix: Prefix::Guard,
        code: DiagCode::MalformedDocument,
        document: |id, items| {
            let root = "\"S231:label\": \"MinLoop\",";
            let child = "{ \"@id\": \"http://example.org#MinLoop.con\" },";
            assert_eq!(MODEL.matches(root).count(), 1);
            assert_eq!(MODEL.matches(child).count(), 1);
            let again = list(items, |i| format!("{{ \"@id\": \"urn:d{i}.k\" }}"));
            let model = MODEL
                .replacen(
                    root,
                    &format!("{root} \"S231:hasParameter\": {{ \"@id\": \"urn:m.have_sub\" }},"),
                    1,
                )
                .replacen(child, &format!("{child} {{ \"@id\": \"urn:m.sub\" }},"), 1);
            let nodes = format!(
                "{{ \"@id\": \"urn:m.have_sub\", \"S231:value\": false }},
    {{ \"@id\": \"urn:m.sub\", \"@type\": \"http://example.org#Vendor.Sequences.Inner\",
      \"S231:isConditionalComponent\": true, \"S231:conditionalExpression\": \"have_sub\",
      \"S231:hasParameter\": [ {{ \"@id\": \"{id}.k\" }}, {again},
                             {{ \"@id\": \"urn:m.sub.have_inner\" }} ],
      \"S231:containsBlock\": [ {{ \"@id\": \"urn:m.sub.inner\" }} ] }},
    {{ \"@id\": \"urn:m.sub.have_inner\", \"S231:value\": false }},
    {{ \"@id\": \"urn:m.sub.inner\",
      \"@type\": \"http://example.org#Buildings.Controls.OBC.CDL.Reals.Sources.Constant\",
      \"S231:isConditionalComponent\": true, \"S231:conditionalExpression\": \"have_inner\" }}"
            );
            with_node_in(&model, "", &nodes).into_bytes()
        },
        raised: every_item,
    },
    Route {
        name: "a child listed again by a composite with a long @id",
        prefix: Prefix::Guard,
        code: DiagCode::SharedInstance,
        document: |id, items| {
            let root = "\"@id\": \"http://example.org#MinLoop\",";
            let child = "{ \"@id\": \"http://example.org#MinLoop.con\" },";
            assert_eq!(MODEL.matches(root).count(), 1);
            assert_eq!(MODEL.matches(child).count(), 1);
            let again = list(items, |_| child.trim_end_matches(',').to_owned());
            MODEL
                .replacen(root, &format!("\"@id\": \"{id}\","), 1)
                .replacen(child, &format!("{child} {again},"), 1)
                .into_bytes()
        },
        raised: every_item,
    },
    Route {
        name: "a member outside its owner",
        prefix: Prefix::Guard,
        code: DiagCode::NonSubsetConstruct,
        document: |id, items| {
            // The gain block, declaring no port list of its own, lists its members instead.
            let gain = "\"http://example.org#MinLoop.gain\"";
            let ports = "\"S231:hasInput\": { \"@id\": \"http://example.org#MinLoop.gain.u\" },\n      \"S231:hasOutput\": { \"@id\": \"http://example.org#MinLoop.gain.y\" }";
            assert_eq!(MODEL.matches(gain).count(), 2);
            assert_eq!(MODEL.matches(ports).count(), 1);
            let members = list(items, |i| format!("{{ \"@id\": \"urn:m{i}\" }}"));
            MODEL
                .replacen(ports, &format!("\"S231:hasInstance\": [ {members} ]"), 1)
                .replace(gain, &format!("\"{id}\""))
                .into_bytes()
        },
        raised: every_item,
    },
    Route {
        // The one value of a broadcast is grounded once (issue #736); its failure, which quotes
        // the long lexical form, is raised once an element.
        name: "an element of a broadcast array whose one value does not ground",
        prefix: Prefix::Guard,
        code: DiagCode::GroundingFailed,
        document: |id, items| {
            let array = array_parameter("urn:p.q", items, &format!("[ {} ]", double(id)));
            with_parameters(MODEL, &["urn:p.q".to_owned()], &[array])
        },
        raised: every_item,
    },
    Route {
        name: "a parameter listed again whose value does not ground",
        prefix: Prefix::Guard,
        code: DiagCode::GroundingFailed,
        document: |id, items| listed_again(MODEL, "urn:p.q", &double(id), items),
        raised: every_item,
    },
    Route {
        name: "a non-finite parameter listed again on an instance with a long @id",
        prefix: Prefix::Guard,
        code: DiagCode::NonFiniteParameter,
        document: |id, items| {
            let model = MODEL.replace("http://example.org#MinLoop.con", id);
            let (reference, node) = (
                K_REFERENCE.replace("http://example.org#MinLoop.con", id),
                K_NODE.replace("http://example.org#MinLoop.con", id),
            );
            let model = model
                .replacen(&reference, K_REFERENCE, 1)
                .replacen(&node, K_NODE, 1);
            listed_again(&model, "urn:p.q", &double("NaN"), items)
        },
        raised: listings_the_instance_path_budget_admits,
    },
    Route {
        name: "an operand of a conditional guard naming no parameter",
        prefix: Prefix::Guard,
        code: DiagCode::ConditionalGuardUnknownParameter,
        document: |id, items| {
            let child = "\"S231:label\": \"con\",";
            assert_eq!(MODEL.matches(child).count(), 1);
            let operands = vec!["unknownFlag"; items].join(" and ");
            MODEL
                .replacen(
                    child,
                    &format!(
                        "{child} \"S231:isConditionalComponent\": true, \
                         \"S231:conditionalExpression\": \"{operands}\","
                    ),
                    1,
                )
                .replace("http://example.org#MinLoop.con", id)
                .into_bytes()
        },
        raised: every_item,
    },
    Route {
        // Each back-reference to `A` closes the cycle `A -> <id> -> C -> A`, whose message names
        // every `@id` on the spine.
        name: "a back-reference that closes a containsBlock cycle",
        prefix: Prefix::Guard,
        code: DiagCode::MalformedDocument,
        document: |id, items| {
            let back = list(items, |_| {
                "{ \"@id\": \"http://example.org#A\" }".to_owned()
            });
            format!(
                "{{ \"@context\": {{ \"S231\": \"http://data.ashrae.org/S231#\" }}, \"@graph\": [
  {{ \"@id\": \"http://example.org#R\", \"@type\": \"S231:Block\",
    \"S231:containsBlock\": {{ \"@id\": \"http://example.org#A\" }} }},
  {{ \"@id\": \"http://example.org#A\", \"@type\": \"S231:Block\",
    \"S231:containsBlock\": {{ \"@id\": \"{id}\" }} }},
  {{ \"@id\": \"{id}\", \"@type\": \"S231:Block\",
    \"S231:containsBlock\": {{ \"@id\": \"http://example.org#C\" }} }},
  {{ \"@id\": \"http://example.org#C\", \"@type\": \"S231:Block\",
    \"S231:containsBlock\": [ {back} ] }} ] }}"
            )
            .into_bytes()
        },
        raised: every_item,
    },
];

/// Routes whose every item is a node of its own, which reading costs more than a reference: each
/// element of one array collides with a sibling parameter declared for it. They are held to the
/// same list, and a further item to what reading its node costs, still never the `@id` again.
const NODE_ROUTES: &[Route] = &[Route {
    name: "a minted element name that a sibling parameter has",
    prefix: Prefix::Guard,
    code: DiagCode::ArrayFlattenCollision,
    document: |id, items| {
        // The array's `@id` is long and written twice; the element paths are the constant's.
        let array = format!("{id}.q");
        let mut references = vec![array.clone()];
        references.extend((1..=items).map(|i| format!("urn:s.q_{i}")));
        let mut nodes = vec![array_parameter(&array, items, "[ 1.0 ]")];
        nodes.extend(
            (1..=items).map(|i| format!("{{ \"@id\": \"urn:s.q_{i}\", \"S231:value\": 1.0 }}")),
        );
        with_parameters(MODEL, &references, &nodes)
    },
    raised: every_item,
}];

/// One load of `bytes`, which must be refused: its allocations and its diagnostics. The unedited
/// model is loaded once first, so what a process sets up on its first load is not counted.
fn refused(bytes: &[u8]) -> (AllocationInfo, Vec<Diagnostic>) {
    let _ = Engine::new()
        .load_cxf(MODEL.as_bytes())
        .expect("the model loads");
    let mut engine = Engine::new();
    let mut result = None;
    let info = measure(|| result = Some(engine.load_cxf(bytes)));
    let error = result
        .expect("the load ran")
        .expect_err("the document is refused");
    (info, error.diagnostics().to_vec())
}

/// The closing error of a list that left `unlisted` diagnostics out, the first of them described
/// as `first` (its code and where it is), stated by hand.
fn closing(unlisted: usize, first: &str) -> Diagnostic {
    Diagnostic::error(
        DiagCode::ResourceLimitExceeded,
        format!(
            "{unlisted} more diagnostic(s) are not listed, the first of them {first}: a \
             diagnostic list holds at most 8388608 bytes of message and subject text"
        ),
    )
}

/// The message and subject text of `diagnostics`, as the reader's budget counts it: a subject
/// for every diagnostic that carries it.
fn text(diagnostics: &[Diagnostic]) -> usize {
    diagnostics
        .iter()
        .map(|diagnostic| {
            diagnostic.message.len() + diagnostic.subject.as_deref().map_or(0, str::len)
        })
        .sum()
}

/// The fixture's long ASCII identifier as displayed: its first 509 bytes and an ellipsis.
fn displayed_id(text: &str) -> String {
    format!("{}…", &text[..509])
}

fn bytes(count: usize) -> u64 {
    u64::try_from(count).expect("fits")
}

#[test]
fn every_route_holds_a_bounded_list_and_builds_nothing_once_it_has_ended() {
    // [measured: 0 to 1,966 bytes and 0 to 15.2 allocations a further item; a diagnostic
    // built and dropped requests 262,144 bytes or more, and the routes of issue #711 requested
    // 524,904 to 1,311,378 a further item before they were raised]
    assert_routes_hold(ROUTES, 4_096, 24, false);
}

#[test]
fn reader_refusals_with_excerpted_subjects_fit_without_copying_the_owner_per_item() {
    assert_routes_hold(EXCERPT_ROUTES, 4_096, 32, true);
}

#[test]
fn every_route_whose_items_are_nodes_holds_a_bounded_list_and_builds_nothing_once_it_has_ended() {
    // [measured: 7,544 bytes and 25.1 allocations a further item, a sibling node read and its
    // collision counted; 531,985 bytes when each collision was built and dropped]
    assert_routes_hold(NODE_ROUTES, 12_288, 64, false);
}

/// Load every case of `routes` at each of [`ITEMS`] on a long `@id`, and hold it to the bounds
/// the module documentation states, a further item costing at most `further_bytes` requested
/// bytes and `further_allocations` allocations.
pub(crate) fn assert_routes_hold(
    routes: &[Route],
    further_bytes: u64,
    further_allocations: u64,
    excerpted: bool,
) {
    let id = long_id(ID_BYTES);
    for route in routes {
        closure::assert_closed_route(
            route,
            further_bytes,
            if excerpted { 24 } else { further_allocations },
        );
        let mut costs = Vec::new();
        for items in ITEMS {
            let document = (route.document)(&id, items);
            let (info, diagnostics) = refused(&document);
            let name = format!("{}, {items} items", route.name);

            let shown = displayed_id(&id);
            let own: Vec<_> = diagnostics
                .iter()
                .filter(|d| {
                    d.code == route.code
                        && (d.subject.as_deref() == Some(shown.as_str())
                            || d.message.contains(&shown)
                            || d.message.contains(&format!("{}…", &id[..61])))
                })
                .collect();
            assert_eq!(
                own.len(),
                (route.raised)(items),
                "{name}: wrong number of bounded findings"
            );
            if excerpted || route.code == DiagCode::ConditionalGuardUnknownParameter {
                assert_eq!(diagnostics.len(), own.len(), "{name}");
                assert!(
                    own.iter()
                        .all(|d| d.subject.as_deref() == Some(shown.as_str())),
                    "{name}"
                );
            }
            assert!(text(&diagnostics) <= BUDGET, "{name}");

            // The peak is the budget and what reading the document holds. [measured: 6.1 to
            // 11.7 MB across the cases, for documents of 0.27 to 0.57 MB; 106 to 316 MB with no
            // budget on the list]
            assert!(
                info.bytes_max <= bytes(BUDGET) + 48 * bytes(document.len()),
                "{name}: {} bytes held for a document of {}",
                info.bytes_max,
                document.len()
            );
            costs.push(info);
        }
        // Each further item costs a fixed number of bytes and allocations, whether its finding
        // fits as an excerpt or is counted after the list ends. Never copy the full `@id` again.
        let (small, large) = (&costs[0], &costs[1]);
        let further = bytes(ITEMS[1] - ITEMS[0]);
        assert!(
            large.bytes_total - small.bytes_total <= further_bytes * further,
            "{}: {} more bytes requested for {further} more items",
            route.name,
            large.bytes_total - small.bytes_total
        );
        assert!(
            large.count_total - small.count_total <= further_allocations * further,
            "{}: {} more allocations for {further} more items",
            route.name,
            large.count_total - small.count_total
        );
    }
}

/// References with a surplus key, refused by the resolver on the full canonical owner.
fn embedded_references(id: &str, key: &str, count: usize) -> Vec<u8> {
    let references = list(count, |_| format!("{{ \"@id\": \"urn:r\", \"{key}\": 0 }}"));
    with_long_node("", id, &format!("\"S231:hasInput\": [ {references} ]"))
}

#[test]
fn a_list_that_fills_the_budget_exactly_is_whole_and_one_byte_more_ends_it() {
    // Each DEL displays as eight bytes. The 252-byte source ID displays as 1,946 bytes
    // in each field, and 204 bytes of other message text bring each finding to 4 KiB.
    let id = format!("urn:{}xxxxxx", "\u{7f}".repeat(242));
    let displayed = format!("urn:{}xxxxxx", "\\u{007F}".repeat(242));
    let each = 4096;
    let fit = BUDGET / each;
    let (_, whole) = refused(&embedded_references(&id, "r", fit));
    assert_eq!(whole.len(), fit);
    assert_eq!(text(&whole), BUDGET);
    assert!(whole.iter().all(|d| d.code == DiagCode::NonSubsetConstruct
        && d.subject.as_deref() == Some(displayed.as_str())
        && d.message.len() == each - displayed.len()));
    let first = format!("`non-subset-construct` on `{displayed}`");
    let (_, more) = refused(&embedded_references(&id, "r", fit + 1));
    assert_eq!(&more[..fit], &whole);
    assert_eq!(&more[fit..], &[closing(1, &first)]);
    let (_, longer) = refused(&embedded_references(&id, "rr", fit));
    assert_eq!(text(&longer[..fit - 1]), (fit - 1) * (each + 1));
    assert_eq!(&longer[fit - 1..], &[closing(1, &first)]);
}

mod closure;
pub(crate) use closure::Prefix;
mod receipt_cost;

#[test]
fn a_refusal_list_holds_its_text_and_a_fixed_amount_for_each_diagnostic() {
    // The long owner now yields hundreds of bounded findings; short owners still fill the list.
    for (id_bytes, items, each) in [(ID_BYTES, 400_usize, 1228), (64, 60_000, 332)] {
        let id = long_id(id_bytes);
        let document = embedded_references(&id, "r", items);
        let _ = Engine::new()
            .load_cxf(MODEL.as_bytes())
            .expect("the model loads");
        let mut engine = Engine::new();
        let mut result = None;
        let info = measure(|| result = Some(engine.load_cxf(&document)));
        let error = result.expect("ran").expect_err("refused");
        let diagnostics = error.diagnostics();
        let held = text(diagnostics);
        let listed = items.min(BUDGET / each);
        assert_eq!(diagnostics.len(), listed + usize::from(listed < items));
        assert_eq!(text(&diagnostics[..listed]), listed * each);
        if listed < items {
            assert_eq!(
                diagnostics[listed],
                closing(items - listed, &format!("`non-subset-construct` on `{id}`"))
            );
        }
        assert!(
            info.bytes_current
                <= i64::try_from(held + 112 * diagnostics.len() + 4_096).expect("fits"),
            "{} bytes held for {held} of text in {} diagnostics",
            info.bytes_current,
            diagnostics.len()
        );
    }
}

/// A root whose `pairs` boundary inputs are each wired to its one boundary output, `@id` `id`.
/// The output declares six malformed attributes, so the pass-through block minted for each pair
/// raises six findings about it. With `malformed` false it declares none.
fn fan_in(id: &str, pairs: usize, malformed: bool) -> Vec<u8> {
    let attributes = if malformed {
        ", \"S231:quantity\": 5, \"S231:unit\": 5, \"S231:displayUnit\": 5, \"S231:min\": \"no\", \
         \"S231:max\": \"no\", \"S231:nominal\": \"no\""
    } else {
        ""
    };
    let inputs = list(pairs, |i| format!("{{ \"@id\": \"urn:i{i}\" }}"));
    let input_nodes: String = (0..pairs)
        .map(|i| {
            format!(
                ",\n  {{ \"@id\": \"urn:i{i}\", \"@type\": \"S231:RealInput\", \"S231:isOfDataType\": \
                 {{ \"@id\": \"S231:Real\" }}, \"S231:isConnectedTo\": {{ \"@id\": \"{id}\" }} }}"
            )
        })
        .collect();
    format!(
        "{{ \"@context\": {{ \"S231\": \"http://data.ashrae.org/S231#\" }}, \"@graph\": [
  {{ \"@id\": \"urn:r\", \"@type\": \"S231:Block\", \"S231:hasInput\": [ {inputs} ],
    \"S231:hasOutput\": {{ \"@id\": \"{id}\" }},
    \"S231:containsBlock\": {{ \"@id\": \"urn:r.keep\" }} }},
  {{ \"@id\": \"urn:r.keep\",
    \"@type\": \"http://example.org#Buildings.Controls.OBC.CDL.Reals.Sources.Constant\",
    \"S231:hasParameter\": {{ \"@id\": \"urn:r.keep.k\" }},
    \"S231:hasOutput\": {{ \"@id\": \"urn:r.keep.y\" }} }},
  {{ \"@id\": \"urn:r.keep.k\", \"S231:value\": 1.0 }},
  {{ \"@id\": \"urn:r.keep.y\", \"@type\": \"S231:RealOutput\",
    \"S231:isOfDataType\": {{ \"@id\": \"S231:Real\" }} }},
  {{ \"@id\": \"{id}\", \"@type\": \"S231:RealOutput\", \"S231:isOfDataType\": {{ \"@id\": \
         \"S231:Real\" }}{attributes} }}{input_nodes} ] }}"
    )
    .into_bytes()
}

#[test]
fn the_attributes_of_an_output_read_once_a_pass_through_pair_are_built_only_while_listed() {
    closure::assert_closed_pass_through();
    // All six findings per pair fit with the bounded subject. Replaying one output's
    // attributes must still share its identity across all 512 pairs.
    let id = long_id(12 * 1024);
    let malformed = fan_in(&id, 512, true);
    let (info, diagnostics) = refused(&malformed);
    assert_eq!(diagnostics.len(), 6 * 512 + 1);
    let assignment: Vec<_> = diagnostics
        .iter()
        .filter(|d| d.code == DiagCode::SingleAssignment)
        .collect();
    assert_eq!(assignment.len(), 1);
    assert_eq!(
        assignment[0].message,
        "boundary output is multiply driven (distinct drivers 512)"
    );
    let shown = displayed_id(&id);
    assert!(
        diagnostics
            .iter()
            .all(|d| d.subject.as_deref() == Some(shown.as_str()))
    );
    let well_formed = fan_in(&id, 512, false);
    let _ = Engine::new()
        .load_cxf(MODEL.as_bytes())
        .expect("the model loads");
    let mut engine = Engine::new();
    let baseline = measure(|| {
        let _ = engine.load_cxf(&well_formed);
    });
    let added = info.bytes_total.saturating_sub(baseline.bytes_total);
    assert!(
        added <= 3 * bytes(BUDGET),
        "{added} more bytes requested for the findings of 512 pairs"
    );
}
