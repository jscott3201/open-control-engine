//! Work on complete subject text during diagnostic sorting, independent of wall-clock time.

use std::cell::Cell;

use super::*;
use crate::findings::Findings;
use oce_diag::DiagCode;

thread_local! {
    pub(super) static LOOKUPS: Cell<usize> = const { Cell::new(0) };
    pub(super) static TEXT_COMPARISONS: Cell<usize> = const { Cell::new(0) };
}

#[test]
fn sorting_reads_full_subject_text_by_distinct_allocation_not_finding_count() {
    // Two allocations of the same IRI must interleave by message, exactly as if they shared
    // one allocation. Each finding has its own (identical) truncated display in either case.
    let path: Arc<str> = "x".repeat(1024).into();
    let paths = [Arc::clone(&path), Arc::from(path.as_ref())];
    let connectors = HashMap::from([(path.as_ref(), ConnectorId(7))]);
    for distinct in [1, 2] {
        for count in [16, 128] {
            let mut findings = Findings::default();
            for i in 0..count {
                let message = format!("{:03}", i * 13 % count);
                findings.push(
                    Diagnostic::error(DiagCode::CrossedBounds, message)
                        .with_subject(Arc::clone(&paths[i % distinct])),
                );
            }
            let (list, sources) = findings.into_parts();
            let (listed, closing) = list.into_parts();
            assert!(closing.is_none());
            LOOKUPS.set(0);
            TEXT_COMPARISONS.set(0);
            let sorted = finalize_diags(listed, &connectors, &sources);
            for (i, finding) in sorted.iter().enumerate() {
                assert_eq!(finding.message, format!("{i:03}"));
            }
            let work = (LOOKUPS.get(), TEXT_COMPARISONS.get());
            // Resolve each allocation at most once. With two allocations at most one comparison
            // orders them and one establishes whether they tie; one allocation needs neither.
            assert!(
                work.0 <= distinct && work.1 <= 2 * (distinct - 1),
                "{distinct} subject allocations, {count} findings: {work:?} (lookups, comparisons)"
            );
        }
    }
}
