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
//! name index of 4-byte slots at most half full and an 8-byte cell an element that holds its
//! binding once an expression reads it, the table makes room for a written array once, and a
//! `CxfValue` is 32 bytes (the typed literal is boxed).
//!
//! Each cost below is a ceiling for each size and for the slope from 1x to 4x, so it holds
//! linearly; the ceilings have headroom over what was measured (in brackets, with the base).
//! Measured with `allocation-counter`, whose counters are local to the measuring thread.

use allocation_counter::{AllocationInfo, measure};
use oce_api::{Engine, OcError};
use oce_cxf::{CxfError, ResolveOptions, import_cxf};

use crate::cxf_minted_array_cost::rooted_gain;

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
fn a_written_array_element_costs_the_read_its_list_slot_its_row_and_two_slots() {
    // A `MatrixGain` of 128 rows whose `K` is written out over 128, 256 and 512 columns: 16,384,
    // 32,768 and 65,536 elements. An element costs its list slot (32 bytes, room for two while the
    // list is shrunk to its length during the parse, which ends before the resolver starts), its
    // row (40 bytes and an `Arc<str>` of 16 bytes and `K_i_j`), the index's slots and its cell, and
    // the gain's ports a share. The sibling scope's copy of each row, as the base held it, fails
    // each ceiling by more than 100 bytes an element. [measured: 144, 131 and 130 bytes an
    // element at each size, a slope of 126. At 128 by 128, 181 by 181 and 256 by 256: 144, 131
    // and 130; with the scope reading the table but a 72-byte value slot, 184, 171 and 170;
    // base: 311, 298 and 298. At 1022 by 1022, 1,044,484 elements in a 4.5 MB document, the read
    // peaks at 126,597,696, 121 an element (161 with a 72-byte value slot; base: 301,986,420,
    // 289), and the facade refuses it after the read at its load gates]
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
        slope <= 135 && each.iter().all(|peak| *peak <= 155),
        "{slope} bytes an element from 1x to 4x, {each:?} at each"
    );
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
