//! The one-to-one pairing over constructed trace rows. The integration tests drive it through a
//! real run (`tests/verdicts.rs`); these pin the order on shapes a subject is awkward to build.

use oce_api::AssertLevel;
use oce_replay::DiagnosticRow;

use super::{matches_selectors, pair};
use crate::bind::{BoundDiagnostic, BoundExpectation};

const ASSERT: &str = "CDL.Utilities.Assert";
const AVERAGE: &str = "CDL.Reals.MovingAverage";

fn row(frame: u64, block: &str, message: &str) -> DiagnosticRow {
    #[expect(clippy::cast_precision_loss, reason = "a small test frame index")]
    let time = frame as f64 * 60.0;
    DiagnosticRow {
        code: if block == ASSERT {
            oce_api::RuntimeWarningCode::AssertConditionFalse
        } else {
            oce_api::RuntimeWarningCode::MovingAverageCoalesced
        },
        block_index: 0,
        instance_path: None,
        frame,
        block: block.to_owned(),
        message: message.to_owned(),
        time,
        level: AssertLevel::Warning,
    }
}

fn diagnostic(tick: u64, block: &str, message: Option<&str>) -> BoundDiagnostic {
    BoundDiagnostic {
        code: row(tick, block, "").code,
        instance_path: None,
        tick,
        block: block.to_owned(),
        message: message.map(str::to_owned),
    }
}

fn expect(tick: u64, block: &str, message: Option<&str>) -> BoundExpectation {
    BoundExpectation::Diagnostic(diagnostic(tick, block, message))
}

/// The pairing as two lists: which expectations matched, which rows were taken.
fn outcome(
    rows: &[DiagnosticRow],
    expectations: &[BoundExpectation],
    compared: u64,
) -> (Vec<bool>, Vec<bool>) {
    let mut work = u64::MAX;
    let pairing = pair(rows, expectations, compared, &mut work).expect("within budget");
    (
        pairing.emission.iter().map(Option::is_some).collect(),
        pairing.taken,
    )
}

#[test]
fn a_requested_message_matches_byte_for_byte() {
    let named = diagnostic(1, ASSERT, Some("b is false"));
    assert!(matches_selectors(&row(1, ASSERT, "b is false"), &named));
    assert!(
        !matches_selectors(&row(1, ASSERT, "b is False"), &named),
        "byte for byte"
    );
    assert!(!matches_selectors(&row(1, ASSERT, "b is false "), &named));
    let any = diagnostic(1, ASSERT, None);
    assert!(matches_selectors(&row(1, ASSERT, "anything at all"), &any));
    assert!(matches_selectors(&row(1, ASSERT, ""), &any));
}

#[test]
fn an_unresolved_emitter_cannot_satisfy_a_requested_path() {
    let unresolved = row(0, ASSERT, "m");
    let mut selector = diagnostic(0, ASSERT, Some("m"));
    assert!(matches_selectors(&unresolved, &selector));
    selector.instance_path = Some("p".to_owned());
    assert!(!matches_selectors(&unresolved, &selector));
}

#[test]
fn one_expectation_takes_one_of_two_equal_warnings_and_leaves_the_other() {
    // Two `Assert` instances warn with one text at tick 1; one expectation names it.
    let rows = [row(1, ASSERT, "b is false"), row(1, ASSERT, "b is false")];
    for expectation in [
        expect(1, ASSERT, Some("b is false")),
        expect(1, ASSERT, None),
    ] {
        let (matched, taken) = outcome(&rows, &[expectation], 31);
        assert_eq!(matched, [true]);
        // The earliest in emission order is taken; the second stays unmatched.
        assert_eq!(taken, [true, false]);
    }
}

#[test]
fn two_expectations_take_two_equal_warnings_one_each() {
    let rows = [row(1, ASSERT, "b is false"), row(1, ASSERT, "b is false")];
    let expectations = [
        expect(1, ASSERT, Some("b is false")),
        expect(1, ASSERT, Some("b is false")),
    ];
    assert_eq!(
        outcome(&rows, &expectations, 31),
        (vec![true, true], vec![true, true])
    );
}

#[test]
fn with_more_expectations_than_warnings_the_later_expectation_fails() {
    let rows = [row(1, ASSERT, "b is false")];
    let expectations = [
        expect(1, ASSERT, Some("b is false")),
        expect(1, ASSERT, Some("b is false")),
    ];
    assert_eq!(
        outcome(&rows, &expectations, 31),
        (vec![true, false], vec![true])
    );
}

#[test]
fn an_expectation_naming_a_message_is_paired_before_one_without_optional_selectors() {
    // The broad expectation comes first in the file, and either warning would do for it;
    // the message-bearing one needs the first. Pairing the named one first passes both.
    let rows = [
        row(1, ASSERT, "freezestat tripped"),
        row(1, ASSERT, "b is false"),
    ];
    let expectations = [
        expect(1, ASSERT, None),
        expect(1, ASSERT, Some("freezestat tripped")),
    ];
    assert_eq!(
        outcome(&rows, &expectations, 31),
        (vec![true, true], vec![true, true])
    );
    // Each takes the earliest free warning it matches: the named one the first `b is false`, the
    // broader one the next free warning, and the third warning is left unmatched.
    let rows = [
        row(1, ASSERT, "b is false"),
        row(1, ASSERT, "b is false"),
        row(1, ASSERT, "freezestat tripped"),
    ];
    let expectations = [
        expect(1, ASSERT, None),
        expect(1, ASSERT, Some("b is false")),
    ];
    assert_eq!(
        outcome(&rows, &expectations, 31),
        (vec![true, true], vec![true, true, false])
    );
}

#[test]
fn only_warnings_of_the_expectations_own_tick_class_and_code_are_offered() {
    let mut rows = [
        row(0, ASSERT, "b is false"),
        row(1, AVERAGE, "close ticks"),
        row(1, ASSERT, "b is false"),
        row(2, ASSERT, "b is false"),
    ];
    rows[1].code = oce_api::RuntimeWarningCode::AssertConditionFalse;
    rows[2].code = oce_api::RuntimeWarningCode::MovingAverageCoalesced;
    let expectations = [expect(1, ASSERT, None)];
    assert_eq!(
        outcome(&rows, &expectations, 31),
        (vec![false], vec![false, false, false, false])
    );
}

#[test]
fn an_expectation_at_or_after_the_refused_tick_takes_nothing() {
    let rows = [row(0, ASSERT, "b is false"), row(1, ASSERT, "b is false")];
    let expectations = [expect(0, ASSERT, None), expect(1, ASSERT, None)];
    // Only tick 0 ran before the refusal at row 1.
    assert_eq!(
        outcome(&rows, &expectations, 1),
        (vec![true, false], vec![true, false])
    );
}

#[test]
fn a_window_expectation_is_never_matched() {
    let window = BoundExpectation::Window(crate::bind::BoundWindow {
        output: 0,
        from_s: 0.0,
        to_s: 60.0,
        first_tick: 0,
        last_tick: 1,
        check: crate::bind::BoundCheck::Equals(crate::receipt::ReceiptValue::Boolean(true)),
        when: Vec::new(),
    });
    let rows = [row(1, ASSERT, "b is false")];
    assert_eq!(
        outcome(&rows, &[window, expect(1, ASSERT, None)], 31),
        (vec![false, true], vec![true])
    );
}

/// Enumerate *all* assignments, including leaving any selector unsatisfied. No path search,
/// greedy choice, production predicate or production sort. `eligible` is a hand-built edge mask.
fn brute_force(eligible: &[u8], priority: &[usize], row_count: usize) -> Vec<Option<usize>> {
    use std::cmp::Reverse;
    let radix = row_count + 1;
    (0..radix.pow(u32::try_from(eligible.len()).expect("small oracle")))
        .filter_map(|mut digits| {
            let mut used = 0;
            let mut assignment = Vec::new();
            for &allowed in eligible {
                let ordinal = digits % radix;
                digits /= radix;
                if ordinal == row_count {
                    assignment.push(None);
                    continue;
                }
                let bit = 1 << ordinal;
                if used & bit != 0 || allowed & bit == 0 {
                    return None;
                }
                used |= bit;
                assignment.push(Some(ordinal));
            }
            let bits: Vec<_> = priority.iter().map(|&i| assignment[i].is_some()).collect();
            let ordinals: Vec<_> = priority.iter().filter_map(|&i| assignment[i]).collect();
            Some(((ordinals.len(), bits, Reverse(ordinals)), assignment))
        })
        .max_by_key(|(rank, _)| rank.clone())
        .expect("all missing is feasible")
        .1
}

/// Each selector supplies its own eligibility mask; the oracle never calls `matches_selectors`.
fn assert_oracle_pairing(rows: &[DiagnosticRow], selectors: &[(Option<&str>, Option<&str>, u8)]) {
    let expectations: Vec<_> = selectors
        .iter()
        .map(|&(path, message, _)| {
            let mut selector = diagnostic(0, ASSERT, message);
            selector.instance_path = path.map(str::to_owned);
            BoundExpectation::Diagnostic(selector)
        })
        .collect();
    let mut priority = Vec::new();
    for specificity in [2, 1, 0] {
        priority.extend(
            selectors
                .iter()
                .enumerate()
                .filter(|(_, (path, message, _))| {
                    usize::from(path.is_some()) + usize::from(message.is_some()) == specificity
                })
                .map(|(i, _)| i),
        );
    }
    let masks: Vec<_> = selectors.iter().map(|&(_, _, mask)| mask).collect();
    let expected = brute_force(&masks, &priority, rows.len());
    let mut work = 4096;
    assert_eq!(
        pair(rows, &expectations, 1, &mut work)
            .expect("small group")
            .emission,
        expected,
        "{} rows, selectors {selectors:?}",
        rows.len()
    );
}

#[test]
fn crossing_selectors_and_duplicate_emissions_agree_with_exhaustive_assignments() {
    // Rows 0,1 have identical evidence; row 3 deliberately has no resolved path.
    let rows = [
        (Some("p"), "m"),
        (Some("p"), "m"),
        (Some("p"), "n"),
        (None, "m"),
    ]
    .map(|(path, m)| {
        let mut row = row(0, ASSERT, m);
        row.instance_path = path.map(str::to_owned);
        row
    });
    let selectors = [
        (None, None, 0b1111),
        (Some("p"), None, 0b0111),
        (None, Some("m"), 0b1011),
        (Some("p"), Some("m"), 0b0011),
        (Some("q"), None, 0),
    ];
    for first in selectors {
        for second in selectors {
            for third in selectors {
                let chosen = [first, second, third, (None, Some("m"), 0b1011)];
                assert_oracle_pairing(&rows, &chosen);
            }
        }
    }
}

#[test]
fn unequal_group_sizes_and_distinct_paths_agree_with_exhaustive_assignments() {
    let rows = [
        (Some("p1"), "m1"),
        (Some("p1"), "m2"),
        (Some("p2"), "m1"),
        (None, "m2"),
    ]
    .map(|(path, message)| {
        let mut row = row(0, ASSERT, message);
        row.instance_path = path.map(str::to_owned);
        row
    });
    let mut selectors = [
        (Some("p1"), None, 0b0011),
        (None, Some("m1"), 0b0101),
        (Some("p1"), Some("m2"), 0b0010),
        (None, None, 0b1111),
        (Some("p2"), None, 0b0100),
    ];
    // Every prefix of the emissions, including no rows; every nonempty prefix of
    // each declaration order. Mask bit i still denotes the same row in a prefix.
    for _ in 0..selectors.len() {
        for row_count in 0..=rows.len() {
            for selector_count in 1..=selectors.len() {
                assert_oracle_pairing(&rows[..row_count], &selectors[..selector_count]);
            }
        }
        selectors.rotate_left(1);
    }
}

#[test]
fn the_expectation_ceiling_needs_linear_scratch_even_for_a_dense_tick() {
    let count = usize::try_from(crate::VerifyLimits::MAX.max_expectations).expect("fits");
    let expectations: Vec<_> = (0..count).map(|_| expect(0, ASSERT, None)).collect();
    let rows: Vec<_> = (0..count).map(|_| row(0, ASSERT, "duplicate")).collect();
    let limit = crate::VerifyLimits::MAX.max_total_pairing_work;
    let mut work = limit;
    let cost = allocation_counter::measure(|| {
        let pairing = pair(&rows, &expectations, 1, &mut work).expect("default work ceiling");
        assert!(
            pairing
                .emission
                .into_iter()
                .enumerate()
                .all(|(i, row)| row == Some(i))
        );
    });
    let n = u64::try_from(count).expect("small count");
    // At index i: i+1 visits, i+1 candidates and one assignment while augmenting;
    // then one visit, i candidates and one assignment while freezing the ordinal.
    assert_eq!(limit - work, 5 * n + 3 * n * (n - 1) / 2);
    // 4,096 x 4,096 eligible edges; even one bit per edge would exceed this ceiling.
    assert!(cost.bytes_max < 1024 * 1024, "{cost:?}");
}

#[test]
fn an_infeasible_earlier_ordinal_charges_its_displacement_search() {
    // The message selector initially takes row 0. The path selector needs it, so the first
    // augmentation moves the message to row 1. Freezing the message must try row 0 again:
    // the displaced path selector visits both rows and cannot move to row 1.
    let mut rows = [row(0, ASSERT, "m"), row(0, ASSERT, "m")];
    rows[0].instance_path = Some("p".into());
    let mut path = diagnostic(0, ASSERT, None);
    path.instance_path = Some("p".into());
    let expectations = [
        expect(0, ASSERT, Some("m")),
        BoundExpectation::Diagnostic(path),
    ];
    let mut exact = 3 + 8 + 6 + 2;
    assert_eq!(
        pair(&rows, &expectations, 1, &mut exact)
            .expect("exact work")
            .emission,
        [Some(1), Some(0)]
    );
    assert_eq!(exact, 0);
}
