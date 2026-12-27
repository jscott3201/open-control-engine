//! What the array elements a document mints cost a load, in requested bytes and never in elapsed
//! time (issue #756; `TESTING.md`: cost is asserted with deterministic measures).
//!
//! A broadcast (`q[n]` with the value `[v]`) and an array expression (`fill(v, n)`) make `n`
//! elements from one value the document writes once. The element budget (1,048,576 a document)
//! admitted `q[1048576]` broadcasting `1.5`, a 5.6 KB document, which the reader expanded at about
//! 339 bytes an element before anything refused it (a 355 MB peak), and which once loaded at
//! 786 MB. The elements a document mints are now held to 65,536 a document
//! (`MAX_DOCUMENT_MINTED_ARRAY_ELEMENTS`), charged before the array's value is read or any
//! element is built; the elements a document writes out keep the element budget alone.
//!
//! The arrays these documents add to the minimal loop's constant (`q`, `B`) are names its class
//! does not declare, which the facade's load gate refuses, so the reader (`oce_cxf::import_cxf`,
//! the facade's first step) is measured where a document must read, and the facade is held to the
//! reader's refusal. A whole load at the budget is measured on a `MatrixGain` whose `K` is
//! minted. What the paths of minted elements cost is `cxf_minted_array_path_cost.rs`, which
//! shares this module's documents and reader.
//!
//! Measured with `allocation-counter`, whose counters are local to the measuring thread. The
//! ceilings have headroom over what was measured (in brackets, with what the same document cost
//! before the change).

use allocation_counter::{AllocationInfo, measure};
use oce_api::Engine;
use oce_cxf::{CxfError, ResolveOptions, import_cxf};
use oce_diag::{DiagCode, Diagnostic};

pub(crate) const MODEL: &str = include_str!("../../oce-cxf/tests/fixtures/minimal_loop.jsonld");
const GT: &str = "{ \"@id\": \"http://example.org#MinLoop.gt\" }\n      ],";
const LAST: &str = "\"S231:isOfDataType\": { \"@id\": \"S231:Boolean\" } }\n  ]";

/// The minted-element budget (`oce-cxf`'s `MAX_DOCUMENT_MINTED_ARRAY_ELEMENTS`), restated so this
/// test fails if it moves without review.
const MINTED: usize = 65_536;

/// A preserved array node `id` of `dims` with the JSON `value`.
pub(crate) fn array(id: &str, dims: &[usize], value: &str) -> String {
    let size: Vec<String> = dims.iter().map(usize::to_string).collect();
    format!(
        "{{ \"@id\": \"{id}\", \"S231:isArray\": true, \"S231:numberDimensions\": {}, \
         \"S231:sizeOfDimensions\": \"({})\", \"S231:value\": {value} }}",
        dims.len(),
        size.join(", ")
    )
}

/// [`MODEL`] with `leaves` more `Constant` leaves, leaf `i` listing its own `k` and the nodes
/// `listed(i)`, and the nodes `nodes` declared at the end.
fn leaves(leaves: usize, listed: impl Fn(usize) -> Vec<String>, nodes: &[String]) -> Vec<u8> {
    named_leaves(leaves, |i| format!("urn:c{i}"), listed, nodes)
}

/// [`leaves`] with leaf `i` named `id(i)`.
pub(crate) fn named_leaves(
    leaves: usize,
    id: impl Fn(usize) -> String,
    listed: impl Fn(usize) -> Vec<String>,
    nodes: &[String],
) -> Vec<u8> {
    assert_eq!(MODEL.matches(GT).count(), 1);
    assert_eq!(MODEL.matches(LAST).count(), 1);
    let mut contains = String::new();
    let mut declared = String::new();
    for i in 0..leaves {
        let refs: String = listed(i)
            .iter()
            .map(|id| format!(", {{ \"@id\": \"{id}\" }}"))
            .collect();
        let c = id(i);
        contains.push_str(&format!(", {{ \"@id\": \"{c}\" }}"));
        declared.push_str(&format!(
            ",\n    {{ \"@id\": \"{c}\", \"@type\": \
             \"http://example.org#Buildings.Controls.OBC.CDL.Reals.Sources.Constant\", \
             \"S231:hasParameter\": [ {{ \"@id\": \"{c}.k\" }}{refs} ], \
             \"S231:hasOutput\": {{ \"@id\": \"{c}.y\" }} }},\n    \
             {{ \"@id\": \"{c}.k\", \"S231:value\": 1.0 }},\n    \
             {{ \"@id\": \"{c}.y\", \"@type\": \"S231:RealOutput\", \
             \"S231:isOfDataType\": {{ \"@id\": \"S231:Real\" }} }}"
        ));
    }
    for node in nodes {
        declared.push_str(&format!(",\n    {node}"));
    }
    MODEL
        .replacen(
            GT,
            &format!("{{ \"@id\": \"http://example.org#MinLoop.gt\" }}{contains}\n      ],"),
            1,
        )
        .replacen(
            LAST,
            &format!("\"S231:isOfDataType\": {{ \"@id\": \"S231:Boolean\" }} }}{declared}\n  ]"),
            1,
        )
        .into_bytes()
}

/// One leaf listing the one array node `urn:a.q` of `dims` with `value`.
fn one(dims: &[usize], value: &str) -> Vec<u8> {
    leaves(
        1,
        |_| vec!["urn:a.q".to_owned()],
        &[array("urn:a.q", dims, value)],
    )
}

/// One read of `bytes` by the CXF reader alone, measured, with its diagnostics when refused.
/// The unedited model is read once first.
pub(crate) fn read(bytes: &[u8]) -> (Option<Vec<Diagnostic>>, AllocationInfo) {
    let _ = import_cxf(MODEL.as_bytes(), &ResolveOptions::default()).expect("the model reads");
    let mut result = None;
    let info = measure(|| result = Some(import_cxf(bytes, &ResolveOptions::default())));
    match result.expect("the read ran") {
        Ok(_) => (None, info),
        Err(CxfError::Validation { 0: diagnostics, .. }) => (Some(diagnostics), info),
        Err(other) => panic!("not a validation refusal: {other}"),
    }
}

/// The minted-budget refusal of `minted` elements on the parameter node `subject` when `used`
/// are already minted, stated by hand.
fn minted_refusal(subject: &str, minted: usize, used: usize) -> Diagnostic {
    Diagnostic::error(
        DiagCode::ResourceLimitExceeded,
        format!(
            "array parameter mints {minted} element(s) the document does not write out (a \
             broadcast, an array expression, or a further listing of an array node) but the \
             document's array parameters already mint {used} of the 65536 minted elements a \
             document may hold"
        ),
    )
    .with_subject(subject.to_owned())
}

/// Whether `diagnostics` hold the minted-budget refusal and no other array refusal.
pub(crate) fn refused_for_minting(diagnostics: &[Diagnostic], expected: &Diagnostic) -> bool {
    diagnostics.contains(expected)
        && diagnostics
            .iter()
            .filter(|d| d.code == DiagCode::ResourceLimitExceeded)
            .count()
            == 1
}

#[test]
fn a_million_element_broadcast_and_its_fill_are_refused_before_an_element_is_built() {
    // `q[1048576]` broadcasting 1.5, the issue's 5.6 KB document, and the same array as
    // `fill(1.5, 1048576)`: refused before the value is read, at the cost of reading the
    // document. [measured: peaks of 41,862 and 41,848 bytes (base of issue #864: 41,926 and
    // 41,872); before the minted budget, the broadcast read at a
    // peak of about 355 MB (339 bytes an element at 32,768 to 131,072) and loaded at 786 MB]
    for value in ["[ 1.5 ]", "\"fill(1.5, 1048576)\""] {
        let (refused, info) = read(&one(&[1_048_576], value));
        let diagnostics = refused.expect("refused");
        assert!(
            refused_for_minting(&diagnostics, &minted_refusal("urn:a.q", 1_048_576, 0)),
            "{value}: {diagnostics:?}"
        );
        assert!(
            info.bytes_max <= 512 * 1024,
            "{value}: a peak of {}",
            info.bytes_max
        );
    }
    // And the facade refuses the issue's document on the reader's refusal.
    let error = Engine::new()
        .load_cxf(&one(&[1_048_576], "[ 1.5 ]"))
        .expect_err("refused");
    assert!(
        error
            .all_diagnostics()
            .any(|d| *d == minted_refusal("urn:a.q", 1_048_576, 0))
    );
}

#[test]
fn a_refused_broadcast_costs_the_same_however_many_elements_it_asks_for() {
    // 262,144, 524,288 and 1,048,576 elements: one refusal each, at the same peak.
    // [measured: 41,860 / 41,860 / 41,862 bytes]
    let peaks: Vec<u64> = [262_144, 524_288, 1_048_576]
        .into_iter()
        .map(|n| read(&one(&[n], "[ 1.5 ]")).1.bytes_max)
        .collect();
    assert!(
        peaks.iter().all(|&peak| peak.abs_diff(peaks[0]) <= 4_096),
        "{peaks:?}"
    );
}

/// A document of `n` minted elements along one minting path.
type Builder = Box<dyn Fn(usize) -> Vec<u8>>;

#[test]
fn exactly_the_budget_is_minted_and_one_element_more_is_refused_on_every_minting_path() {
    // A broadcast, a two-dimensional broadcast, an array expression, two arrays together, and
    // one array node two leaves list (each listing mints its own elements, as two nodes would).
    let cases: Vec<(&str, Builder)> = vec![
        ("broadcast", Box::new(|n| one(&[n], "[ 1.5 ]"))),
        (
            "two-dimensional broadcast",
            Box::new(|n| {
                let dims = if n % 256 == 0 { [256, n / 256] } else { [1, n] };
                one(&dims, "[ 1.5 ]")
            }),
        ),
        (
            "array expression",
            Box::new(|n| one(&[n], &format!("\"fill(1.5, {n})\""))),
        ),
        (
            "two arrays",
            Box::new(|n| {
                leaves(
                    1,
                    |_| vec!["urn:a.q".to_owned(), "urn:a.r".to_owned()],
                    &[
                        array("urn:a.q", &[2], "[ 1.5 ]"),
                        array("urn:a.r", &[n - 2], "[ 2.5 ]"),
                    ],
                )
            }),
        ),
    ];
    for (path, document) in &cases {
        let (refused, info) = read(&document(MINTED));
        assert!(refused.is_none(), "{path}: {refused:?}");
        let (refused, _) = read(&document(MINTED + 1));
        let diagnostics = refused.unwrap_or_else(|| panic!("{path}: one more is refused"));
        assert!(
            diagnostics
                .iter()
                .any(|d| d.code == DiagCode::ResourceLimitExceeded
                    && d.message.starts_with("array parameter mints")),
            "{path}: {diagnostics:?}"
        );
        // [measured: peaks of 10,525,288 (broadcast), 10,722,499 (two dimensions), 6,854,320
        // (expression) and 10,525,449 (two arrays) bytes at the budget; on the base of issue #864,
        // 22,190,768, 22,387,979, 23,762,584 and 22,191,009]
        assert!(
            info.bytes_max <= 16 * 1024 * 1024,
            "{path}: a peak of {}",
            info.bytes_max
        );
    }
}

#[test]
fn a_shared_array_node_mints_for_each_listing_as_separate_nodes_do() {
    // `q[32768]` listed by two leaves mints the budget exactly; `q[32769]` is refused at the
    // second listing. Shared or one node a leaf, the reads agree, refusal and all.
    for size in [32_768, 32_769] {
        let shared = leaves(
            2,
            |_| vec!["urn:s.q".to_owned()],
            &[array("urn:s.q", &[size], "[ 1.5 ]")],
        );
        let separate = leaves(
            2,
            |i| vec![format!("urn:s{i}.q")],
            &[
                array("urn:s0.q", &[size], "[ 1.5 ]"),
                array("urn:s1.q", &[size], "[ 1.5 ]"),
            ],
        );
        let (shared, _) = read(&shared);
        let (separate, _) = read(&separate);
        let renamed = |d: Option<Vec<Diagnostic>>| {
            format!("{d:?}")
                .replace("urn:s0.q", "urn:s.q")
                .replace("urn:s1.q", "urn:s.q")
        };
        assert_eq!(renamed(shared.clone()), renamed(separate), "{size}");
        if size == 32_768 {
            assert!(shared.is_none());
        } else {
            let shared = shared.expect("refused");
            assert!(refused_for_minting(
                &shared,
                &minted_refusal("urn:s.q", 32_769, 32_769)
            ));
        }
    }
}

#[test]
fn the_refusal_names_the_same_node_whatever_order_its_owners_are_listed_in() {
    // Three leaves listing one node `q[30000]`: the third listing crosses the budget, and which
    // leaf comes third does not change the refusal; reading it again gives it again.
    let node = [array("urn:s.q", &[30_000], "[ 1.5 ]")];
    let forward = leaves(3, |_| vec!["urn:s.q".to_owned()], &node);
    let text = String::from_utf8(forward.clone()).expect("utf-8");
    let reversed = text.replace(
        "{ \"@id\": \"urn:c0\" }, { \"@id\": \"urn:c1\" }, { \"@id\": \"urn:c2\" }",
        "{ \"@id\": \"urn:c2\" }, { \"@id\": \"urn:c1\" }, { \"@id\": \"urn:c0\" }",
    );
    assert_ne!(text, reversed);
    let expected = minted_refusal("urn:s.q", 30_000, 60_000);
    for bytes in [forward.clone(), reversed.into_bytes(), forward] {
        let (refused, _) = read(&bytes);
        let refused = refused.expect("refused");
        assert!(refused_for_minting(&refused, &expected), "{refused:?}");
    }
}

#[test]
fn a_written_out_list_past_the_minted_budget_still_reads() {
    // 65,537 elements written one by one mint nothing: the element budget alone holds them.
    // (A written-out list of the whole element budget, 1,048,576, is accounted the same way;
    // `oce-cxf`'s `arrays_tests.rs` pins that the minted budget draws nothing for it, without a
    // read that would hold hundreds of megabytes.)
    let elements = vec!["1.5"; MINTED + 1].join(", ");
    let (refused, info) = read(&one(&[MINTED + 1], &format!("[ {elements} ]")));
    assert!(refused.is_none(), "{refused:?}");
    // [measured: a peak of 7,378,704 bytes; 26,908,368 on the base of issue #864]
    assert!(
        info.bytes_max <= 12 * 1024 * 1024,
        "a peak of {}",
        info.bytes_max
    );
}

/// A root holding one `MatrixGain` of `rows` by `cols` whose `K` broadcasts `0.5`, every input
/// driven by the root's one boundary input: at 256 by 256, the minted budget exactly.
fn minted_gain(rows: usize, cols: usize) -> Vec<u8> {
    rooted_gain("http://example.org#M", rows, cols)
}

/// [`minted_gain`] under the root `root`.
pub(crate) fn rooted_gain(root: &str, rows: usize, cols: usize) -> Vec<u8> {
    let id = format!("{root}.g");
    let refs = |ids: Vec<String>| {
        ids.iter()
            .map(|i| format!("{{\"@id\":\"{i}\"}}"))
            .collect::<Vec<_>>()
            .join(",")
    };
    let inputs: Vec<String> = (1..=cols).map(|i| format!("{id}.u_{i}")).collect();
    let outputs: Vec<String> = (1..=rows).map(|i| format!("{id}.y_{i}")).collect();
    let port = |port: &str, kind: &str| {
        format!(
            "{{\"@id\":\"{port}\",\"@type\":\"S231:Real{kind}\",\"S231:isOfDataType\":{{\"@id\":\"S231:Real\"}}}}"
        )
    };
    let mut nodes = vec![
        format!(
            "{{\"@id\":\"{root}\",\"@type\":\"S231:Block\",\"S231:containsBlock\":[{{\"@id\":\"{id}\"}}],\"S231:hasInput\":[{{\"@id\":\"{root}.u\"}}]}}"
        ),
        format!(
            "{{\"@id\":\"{root}.u\",\"@type\":\"S231:RealInput\",\"S231:isOfDataType\":{{\"@id\":\"S231:Real\"}},\"S231:isConnectedTo\":[{}]}}",
            refs(inputs.clone())
        ),
        format!(
            "{{\"@id\":\"{id}\",\"@type\":\"http://example.org#Buildings.Controls.OBC.CDL.Reals.MatrixGain\",\"S231:hasParameter\":[{{\"@id\":\"{id}.K\"}}],\"S231:hasInput\":[{}],\"S231:hasOutput\":[{}]}}",
            refs(inputs.clone()),
            refs(outputs.clone())
        ),
        format!(
            "{{\"@id\":\"{id}.K\",\"@type\":\"S231:Parameter\",\"S231:isArray\":true,\"S231:numberDimensions\":2,\"S231:sizeOfDimensions\":\"({rows}, {cols})\",\"S231:value\":[0.5]}}"
        ),
    ];
    nodes.extend(inputs.iter().map(|i| port(i, "Input")));
    nodes.extend(outputs.iter().map(|o| port(o, "Output")));
    format!(
        "{{\"@context\":{{\"S231\":\"http://data.ashrae.org/S231#\"}},\"@graph\":[{}]}}",
        nodes.join(",\n")
    )
    .into_bytes()
}

#[test]
fn a_whole_load_at_the_minted_budget_is_bounded() {
    // A `MatrixGain` whose `K` mints the whole budget, 65,536 elements, loads through the facade:
    // what a host pays for the most a document may mint. One element more is refused.
    // [measured: a 82,856-byte document loads at a peak of 31,695,928 bytes, 64,533,737
    // requested (78,427,413 on the base of issue #864)]
    let _ = Engine::new()
        .load_cxf(MODEL.as_bytes())
        .expect("the model loads");
    let document = minted_gain(256, 256);
    let mut engine = Engine::new();
    let mut loaded = None;
    let info: AllocationInfo = measure(|| loaded = Some(engine.load_cxf(&document).map(|_| ())));
    loaded.expect("ran").expect("the gain loads");
    assert!(
        info.bytes_max <= 48 * 1024 * 1024,
        "a peak of {}",
        info.bytes_max
    );
    // One row more, a gain of 257 by 256 with 257 outputs: a shape the class accepts, so the
    // one refusal is the minted budget's.
    let error = Engine::new()
        .load_cxf(&minted_gain(257, 256))
        .expect_err("65,792 minted elements are refused");
    let refusals: Vec<&Diagnostic> = error
        .all_diagnostics()
        .filter(|d| d.code == DiagCode::ResourceLimitExceeded)
        .collect();
    assert_eq!(
        refusals,
        [&minted_refusal("http://example.org#M.g.K", 65_792, 0)]
    );
}

/// A written `q[1024]`, the node `id`.
fn written_q(id: &str) -> String {
    array(
        id,
        &[1_024],
        &format!("[ {} ]", vec!["1"; 1_024].join(", ")),
    )
}

#[test]
fn a_written_array_listed_again_mints_each_further_listing() {
    // A written `q[1024]` listed 65 times, by one leaf or by 65 leaves: the first listing writes
    // its elements and the 64 further listings mint 65,536, which reads; a 66th listing is
    // refused, before it builds an element. [measured: one leaf, a peak of 10,234,919 bytes; 65
    // leaves, 4,596,982 (19,215,431 and 7,523,550 on the base of issue #864); before the minted
    // budget, every listing read, 1,024 listings about 304 MB]
    let node = [written_q("urn:a.q")];
    for listings in [65, 66] {
        let one_leaf = leaves(1, |_| vec!["urn:a.q".to_owned(); listings], &node);
        let many_leaves = leaves(listings, |_| vec!["urn:a.q".to_owned()], &node);
        for (shape, document) in [("one leaf", one_leaf), ("many leaves", many_leaves)] {
            let (refused, info) = read(&document);
            if listings == 65 {
                assert!(refused.is_none(), "{shape}: {refused:?}");
            } else {
                let refused = refused.unwrap_or_else(|| panic!("{shape}: refused"));
                assert!(
                    refused_for_minting(&refused, &minted_refusal("urn:a.q", 1_024, 65_536)),
                    "{shape}: {refused:?}"
                );
            }
            assert!(
                info.bytes_max <= 16 * 1024 * 1024,
                "{shape}: a peak of {}",
                info.bytes_max
            );
        }
    }
}

#[test]
fn separate_written_arrays_listed_once_each_mint_nothing() {
    // 66 written `q[1024]` nodes, one for each leaf: 67,584 elements written out, none minted.
    let nodes: Vec<String> = (0..66).map(|i| written_q(&format!("urn:a{i}.q"))).collect();
    let document = leaves(66, |i| vec![format!("urn:a{i}.q")], &nodes);
    let (refused, _) = read(&document);
    assert!(refused.is_none(), "{refused:?}");
}

#[test]
fn the_facade_refuses_a_leaf_listing_one_array_again() {
    // Through the facade a leaf listing one node twice is `duplicate-parameter`, which the
    // validator raises once the reader has read the leaf; the reader's work on the further
    // listings is the minted budget's, so past it the reader refuses first. At the cap the
    // duplicate refusal comes after a reader peak of about 19.5 MB and a facade peak of about
    // 25.7 MB (owner ruling of 2026-11-22: accepted, as any minted array at the cap); the minted
    // path budget does not change this for short names (these paths take 0.8 MB).
    // [measured: 65 listings, a facade peak of 25,678,997 bytes, refused as duplicates; 66, a
    // peak of 10,235,150, refused by the minted budget (base of issue #864: 25,673,877 and
    // 19,215,662)]
    let node = [written_q("urn:a.q")];
    for listings in [65, 66] {
        let document = leaves(1, |_| vec!["urn:a.q".to_owned(); listings], &node);
        let _ = Engine::new()
            .load_cxf(MODEL.as_bytes())
            .expect("the model loads");
        let mut result = None;
        let info = measure(|| result = Some(Engine::new().load_cxf(&document).map(|_| ())));
        let error = result.expect("ran").expect_err("refused");
        let codes: Vec<DiagCode> = error.all_diagnostics().map(|d| d.code).collect();
        if listings == 65 {
            assert!(codes.contains(&DiagCode::DuplicateParameter), "{codes:?}");
            assert!(
                error
                    .all_diagnostics()
                    .all(|d| !d.message.starts_with("array parameter")),
                "no array budget refuses 65 listings"
            );
        } else {
            assert!(
                error
                    .all_diagnostics()
                    .any(|d| *d == minted_refusal("urn:a.q", 1_024, 65_536)),
                "{codes:?}"
            );
        }
        assert!(
            info.bytes_max <= 28 * 1024 * 1024,
            "{listings}: a peak of {}",
            info.bytes_max
        );
    }
}

/// A brace literal of `n` ones.
fn brace(n: usize) -> String {
    format!("\"{{{}}}\"", vec!["1"; n].join(", "))
}

#[test]
fn brace_literals_are_minted_and_the_same_values_written_as_lists_are_not() {
    // Sixteen brace literals of 4,095 and one of 16 hold exactly 65,536 elements and read; one of
    // 17 is refused; the same 65,537 values written as JSON lists read.
    let build = |last: usize, spelling: &dyn Fn(usize) -> String| {
        let mut sizes = vec![4_095; 16];
        sizes.push(last);
        let ids: Vec<String> = (0..sizes.len()).map(|i| format!("urn:a.q{i:02}")).collect();
        let nodes: Vec<String> = ids
            .iter()
            .zip(&sizes)
            .map(|(id, &n)| array(id, &[n], &spelling(n)))
            .collect();
        leaves(1, |_| ids.clone(), &nodes)
    };
    let (refused, info) = read(&build(16, &brace));
    assert!(
        info.bytes_max <= 28 * 1024 * 1024,
        "a peak of {}",
        info.bytes_max
    );
    assert!(refused.is_none(), "{refused:?}");
    let (refused, _) = read(&build(17, &brace));
    let refused = refused.expect("one element more is refused");
    assert!(
        refused_for_minting(&refused, &minted_refusal("urn:a.q16", 17, 65_520)),
        "{refused:?}"
    );
    let list = |n: usize| format!("[ {} ]", vec!["1"; n].join(", "));
    let (refused, _) = read(&build(17, &list));
    assert!(refused.is_none(), "{refused:?}");
}
