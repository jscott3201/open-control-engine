//! What an array parameter written out costs a CXF read, in requested bytes and never in elapsed
//! time (issue #864; `TESTING.md`: cost is asserted with deterministic measures).
//!
//! A written array is held as the document's list and expanded by the resolver into a parameter
//! each, within the list budget and the resolver's own element budget (both 2^20). On the base
//! (`abfe5907`) an element cost the read about 289 bytes at a `MatrixGain` of 1022 by 1022: its
//! list slot (a `CxfValue` of 72 bytes), its row of the parameter table (40 bytes and its name, an
//! `Arc<str>` of 16 bytes and the name's), and a second copy of the row as the sibling scope (an
//! `(Arc<str>, EvalResult)` of 72 bytes and a `HashMap` entry, the map's old and new buckets held
//! at once while it grew: about 147 bytes). The sibling scope now reads the table itself through a
//! name index of 4-byte slots at most half full. Binding cells are paged on demand; a written
//! list is released in pages on its last read, and a trailing scalar cannot double the table
//! allocation (issue #886). A `CxfValue` is 32 bytes (the typed literal is boxed).
//!
//! Each cost below is a ceiling for each size and for the slope from 1x to 4x, so it holds
//! linearly; the ceilings have headroom over what was measured (in brackets, with the base).
//! Measured with `allocation-counter`, whose counters are local to the measuring thread.

use allocation_counter::{AllocationInfo, measure};
use oce_api::{Engine, OcError};
use oce_cxf::{CxfError, ResolveOptions, import_cxf};

use crate::cxf_minted_array_cost::{array, named_leaves, rooted_gain};

/// A `MatrixGain` of `rows` by `cols` whose `K` is written out, `rows × cols` elements of the
/// document's list, which the resolver expands into a parameter each.
fn written_gain(rows: usize, cols: usize) -> Vec<u8> {
    let document =
        String::from_utf8(rooted_gain("http://example.org#M", rows, cols)).expect("utf-8");
    let written = vec!["0.5"; rows * cols].join(",");
    document
        .replacen(
            "\"S231:value\":[0.5]",
            &format!("\"S231:value\":[{written}]"),
            1,
        )
        .into_bytes()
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

#[test]
#[cfg(target_pointer_width = "64")]
fn a_value_is_held_in_32_bytes() {
    // The typed literal, two strings and a map, is boxed, so every other arm sets the size: a
    // string or a list, and the tag. [measured: 32; base: 72]
    assert_eq!(std::mem::size_of::<oce_cxf::CxfValue>(), 32);
}

#[test]
fn a_written_array_releases_pages_while_its_parameter_table_grows() {
    // A `MatrixGain` of 128 rows whose `K` is written out over 128, 256 and 512 columns: 16,384,
    // 32,768 and 65,536 elements. Holding the list and dense cells to the end of the
    // expansion cost 144, 131 and 130 bytes an element (slope 126) before #886.
    let warm = written_gain(2, 2);
    read(&warm).1.expect("the warm-up reads");
    let mut peaks = Vec::new();
    for cols in [128, 256, 512] {
        let document = written_gain(128, cols);
        let (reader, outcome) = read(&document);
        outcome.expect("the gain reads");
        peaks.push((128 * cols as u64, reader.bytes_max));
    }
    let each: Vec<u64> = peaks.iter().map(|(n, peak)| peak / n).collect();
    let slope = (peaks[2].1 - peaks[0].1) / (peaks[2].0 - peaks[0].0);
    assert!(
        slope <= 105 && each.iter().all(|peak| *peak <= 122),
        "{slope} bytes an element from 1x to 4x, {each:?} at each"
    );
}

/// Change the listing order without changing the shape or the written payload.
fn with_tail(elements: usize, scalar: bool, duplicate: bool) -> Vec<u8> {
    let mut doc = String::from_utf8(rooted_gain("urn:M", 512, elements / 512))
        .unwrap()
        .replace("[0.5]", &format!("[{}0]", "0,".repeat(elements - 1)));
    let mut refs = String::from(r#"{"@id":"urn:M.g.K"}"#);
    if scalar {
        refs.push_str(r#",{"@id":"urn:M.g.q"}"#);
        doc.truncate(doc.len() - 2);
        doc.push_str(r#",{"@id":"urn:M.g.q","S231:value":1}]}"#);
    }
    if duplicate {
        refs.push_str(r#",{"@id":"urn:M.g.K"}"#);
    }
    doc.replacen(r#"{"@id":"urn:M.g.K"}"#, &refs, 1)
        .into_bytes()
}

#[test]
fn a_trailing_scalar_does_not_double_a_full_table_or_change_the_later_refusal() {
    // On the base: 201–204 bytes/element with the scalar alone; 369–372 with the
    // repeated listing. Its first evaluation cannot benefit from a million cache entries.
    let mut peaks = Vec::new();
    for n in [131_072, 262_144, 524_288] {
        let (first, outcome) = read(&with_tail(n, true, false));
        outcome.expect("the reader admits the trailing scalar");
        let doc = with_tail(n, true, true);
        let (reader, result) = read(&doc);
        let Err(CxfError::Validation { diagnostics, .. }) = result else {
            panic!("the second listing must cross the minted budget");
        };
        assert_eq!(diagnostics.len(), 1);
        assert_eq!(
            diagnostics[0].code,
            oce_diag::DiagCode::ResourceLimitExceeded
        );
        assert_eq!(diagnostics[0].subject.as_deref(), Some("urn:M.g.K"));
        assert_eq!(
            diagnostics[0].message,
            format!(
                "array parameter mints {n} element(s) the document does not write out (a broadcast, an array expression, or a further listing of an array node) but the document's array parameters already mint 0 of the 65536 minted elements a document may hold"
            )
        );
        let (facade, loaded) = load(&doc);
        assert_eq!(loaded.unwrap_err().diagnostics(), diagnostics);
        let peak = first.bytes_max.max(reader.bytes_max).max(facade.bytes_max);
        assert!(peak <= 130 * n as u64, "{peak} bytes at {n}");
        peaks.push(peak);
    }
    assert!(
        peaks[2] - peaks[0] <= 125 * (524_288 - 131_072),
        "{peaks:?}"
    );
}

#[test]
fn a_second_owner_does_not_overlap_positional_caches_with_a_contiguous_copy() {
    // The first leaf fills fifteen separate arrays. The second can reserve exactly one
    // of them. Copying the first table before those later listings took 184,210,489 B.
    let n = 65_536;
    let ids: Vec<_> = (0..15).map(|i| format!("urn:a.q{i}")).collect();
    let values = format!("[{}]", vec![r#""0""#; n].join(","));
    let nodes: Vec<_> = ids.iter().map(|id| array(id, &[n], &values)).collect();
    let doc = named_leaves(2, |i| format!("urn:c{i}"), |_| ids.clone(), &nodes);
    let (reader, result) = read(&doc);
    let Err(CxfError::Validation {
        diagnostics: diags, ..
    }) = result
    else {
        panic!("document element budget")
    };
    assert_eq!(diags.len(), 14);
    assert!(diags.iter().all(|d| {
        d.code == oce_diag::DiagCode::ResourceLimitExceeded
            && d.message
                .contains("already use 1048576 of the 1048576-element")
    }));
    let (facade, result) = load(&doc);
    assert_eq!(result.unwrap_err().diagnostics(), diags);
    let peak = reader.bytes_max.max(facade.bytes_max);
    assert!(peak <= 170_000_000, "{peak} bytes");
}

#[test]
fn the_reader_materializes_the_full_array_budget_and_refuses_one_more() {
    // A written list of 2^20 would leave no list slots for the fixture's references.
    // Broadcast first so the crossing written array is refused before expansion.
    // #804: 109,149,294 bytes at the limit and 65,031,420 one past, below
    // the existing second-owner case above (153,452,875).
    let minted = 65_536;
    let written = 1_048_576 - minted;
    for n in [written, written + 1] {
        let doc = named_leaves(
            1,
            |_| "urn:c".into(),
            |_| vec!["urn:c.b".into(), "urn:c.w".into()],
            &[
                array("urn:c.b", &[minted], "[1]"),
                array("urn:c.w", &[n], &format!("[{}0]", "0,".repeat(n - 1))),
            ],
        );
        let mut result = None;
        let info = measure(|| result = Some(import_cxf(&doc, &ResolveOptions::default())));
        let ceiling = if n == written {
            120_000_000
        } else {
            75_000_000
        };
        assert!(info.bytes_max <= ceiling, "{info:?}");
        let result = result.unwrap();
        if n == written {
            let (model, _) = result.expect("exactly the array budget reads");
            let leaf = model
                .blocks
                .iter()
                .find(|b| b.instance_iri.as_deref() == Some("urn:c"))
                .unwrap();
            let mut counts = (0, 0);
            for (name, _) in &leaf.params.values {
                if name.starts_with("b_") {
                    counts.0 += 1;
                } else if name.starts_with("w_") {
                    counts.1 += 1;
                } else {
                    assert_eq!(name.as_ref(), "k");
                }
            }
            assert_eq!(counts, (65_536, 983_040));
        } else {
            let Err(CxfError::Validation {
                diagnostics: diags, ..
            }) = result
            else {
                panic!("array budget")
            };
            assert_eq!(diags.len(), 1);
            assert_eq!(diags[0].code, oce_diag::DiagCode::ResourceLimitExceeded);
            assert_eq!(diags[0].subject.as_deref(), Some("urn:c.w"));
            assert_eq!(
                diags[0].message,
                "array parameter needs 983041 element(s) but the document's array parameters already use 65536 of the 1048576-element per-document budget"
            );
        }
    }
}

#[test]
fn repeated_small_arrays_keep_positional_results_instead_of_per_element_trees() {
    // At least one repeat fits, but not all five. Unlike one oversized list, these arrays
    // really may be read twice; every element needs its first expression result retained.
    for n in [16_384, 32_768, 65_536] {
        let ids: Vec<_> = (0..5).map(|i| format!("urn:a.q{i}")).collect();
        let values = format!("[{}]", vec![r#""0""#; n].join(","));
        let nodes: Vec<_> = ids.iter().map(|id| array(id, &[n], &values)).collect();
        let doc = named_leaves(
            1,
            |_| "urn:c".into(),
            |_| ids.iter().chain(&ids).cloned().collect(),
            &nodes,
        );
        let (reader, result) = read(&doc);
        let Err(CxfError::Validation {
            diagnostics: diags, ..
        }) = result
        else {
            panic!("minted budget")
        };
        assert_eq!(diags.len(), 5 - 65_536 / n);
        assert!(
            diags
                .iter()
                .all(|d| d.code == oce_diag::DiagCode::ResourceLimitExceeded)
        );
        let (facade, result) = load(&doc);
        assert_eq!(result.unwrap_err().diagnostics(), diags);
        let peak = reader.bytes_max.max(facade.bytes_max);
        assert!(peak <= 220 * (5 * n) as u64, "{peak} bytes at {n}");
    }
}

#[test]
fn context_terms_and_node_keys_are_bounded_separately_beside_a_gain() {
    // Equal names and payloads. Expansion retains a prefix table temporarily; it does
    // not accompany the written array through resolution. S231 takes the last value.
    let gain = String::from_utf8(rooted_gain("urn:M", 128, 128))
        .unwrap()
        .replace("[0.5]", &format!("[{}0]", "0,".repeat(16_383)));
    for n in [16_383, 32_767, 65_535] {
        let fields: String = (0..n).map(|i| format!(r#","x{i}":"urn:x:""#)).collect();
        let terms = gain.replacen(r#"},"@graph""#, &format!(r#"{fields}}},"@graph""#), 1);
        let keys = format!(
            r#"{},{{"@id":"urn:more"{fields}}}]}}"#,
            &gain[..gain.len() - 2]
        );
        for (doc, unit) in [(terms, 205), (keys, 95)] {
            let (reader, read_result) = read(doc.as_bytes());
            read_result.expect("gain reads");
            let (facade, load_result) = load(doc.as_bytes());
            load_result.expect("gain loads");
            let ceiling = 2_500_000 + n * unit;
            assert!(reader.bytes_max <= ceiling, "{reader:?}");
            assert!(facade.bytes_max <= ceiling.max(8_700_000), "{facade:?}");
        }
    }
}

#[test]
fn a_written_array_loads_at_its_reader_peak_and_what_the_load_holds() {
    // The same gains through the facade, which holds the model and its tables after the read.
    // [measured: 488, 484 and 483 bytes an element at 128 by 128, 181 by 181 and 256 by 256;
    // base: the same]
    let warm = written_gain(2, 2);
    load(&warm).1.expect("the warm-up loads");
    let mut each = Vec::new();
    for n in [128, 181, 256] {
        let document = written_gain(n, n);
        let (facade, loaded) = load(&document);
        loaded.expect("the gain loads");
        each.push(facade.bytes_max / (n * n) as u64);
    }
    assert!(
        each.iter().all(|load| *load <= 520),
        "{each:?} bytes an element"
    );
}
