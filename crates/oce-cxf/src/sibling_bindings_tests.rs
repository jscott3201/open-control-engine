//! A leaf's table read as its sibling scope resolves every name as the indexed entries it replaces
//! (`sibling_bindings.rs`, issue #864): each test pushes the same bindings into both and compares
//! every lookup, so a drift in the name index or the latest-wins rule fails here.

use std::sync::Arc;

use oce_expr::EvalResult;
use oce_model::Value;

use crate::scope_chain::{Bindings, IndexedEntries};
use crate::sibling_bindings::SiblingBindings;

/// The value a lookup found, as an integer, or `None` for no binding.
fn read(bindings: &dyn Bindings, name: &str) -> Option<i64> {
    match bindings.lookup(name) {
        Some(EvalResult::Scalar(Value::Integer(v))) => Some(*v),
        Some(other) => panic!("unexpected binding {other:?}"),
        None => None,
    }
}

/// Push `bindings` into a table and into indexed entries alike, checking after each push that
/// every name pushed so far, and `probes`, read the same from both.
fn assert_reads_alike(bindings: &[(String, i64)], probes: &[&str]) -> SiblingBindings {
    assert_reads_alike_from(SiblingBindings::default(), bindings, probes)
}

/// [`assert_reads_alike`] from the empty table `table`.
fn assert_reads_alike_from(
    mut table: SiblingBindings,
    bindings: &[(String, i64)],
    probes: &[&str],
) -> SiblingBindings {
    let mut entries = IndexedEntries::default();
    for (pushed, (name, value)) in bindings.iter().enumerate() {
        table.push(Arc::from(name.as_str()), Value::Integer(*value));
        entries.push(
            Arc::from(name.as_str()),
            EvalResult::Scalar(Value::Integer(*value)),
        );
        let names = bindings[..=pushed].iter().map(|(name, _)| name.as_str());
        for name in names.chain(probes.iter().copied()) {
            assert_eq!(
                read(&table, name),
                entries.lookup(name).map(|value| match value {
                    EvalResult::Scalar(Value::Integer(v)) => *v,
                    other => panic!("unexpected binding {other:?}"),
                }),
                "{name} after {} pushes",
                pushed + 1
            );
        }
    }
    table
}

#[test]
fn the_latest_row_of_a_name_is_its_binding() {
    let bindings: Vec<(String, i64)> = [("a", 1), ("b", 2), ("a", 3), ("c", 4), ("b", 5)]
        .iter()
        .map(|&(name, value)| (name.to_owned(), value))
        .collect();
    let table = assert_reads_alike(&bindings, &["", "d", "a_1"]);
    assert_eq!(read(&table, "a"), Some(3));
    assert_eq!(read(&table, "b"), Some(5));
    assert_eq!(read(&table, "d"), None);
}

#[test]
fn every_row_stays_in_the_table_in_push_order() {
    // The table keeps every row, shadowed ones included: it is the model's parameter table.
    let bindings: Vec<(String, i64)> = (0..100)
        .map(|i| (format!("k_{}", i % 7), i64::from(i)))
        .collect();
    let table = assert_reads_alike(&bindings, &[]).into_table();
    let rows: Vec<(String, i64)> = table
        .iter()
        .map(|(name, value)| match value {
            Value::Integer(v) => (name.to_string(), *v),
            other => panic!("unexpected row {other:?}"),
        })
        .collect();
    assert_eq!(rows, bindings);
}

#[test]
fn the_index_reads_alike_across_its_growth() {
    // Thousands of names, pushed one at a time and in reserved runs, with names repeated across
    // the runs, cross every growth of the index.
    let mut bindings = Vec::new();
    for i in 0..3_000 {
        bindings.push((format!("p{}", i % 1_000), i));
    }
    let probes = ["p1000", "p", "q0", "p01"];
    assert_reads_alike(&bindings, &probes);
    let mut table = SiblingBindings::default();
    let mut entries = IndexedEntries::default();
    for run in 0..4 {
        table.reserve(1_500);
        for i in 0..1_500 {
            let name = format!("r_{}", (run * 700 + i) % 2_000);
            table.push(Arc::from(name.as_str()), Value::Integer(i64::from(run * i)));
            entries.push(
                Arc::from(name.as_str()),
                EvalResult::Scalar(Value::Integer(i64::from(run * i))),
            );
        }
        for i in 0..2_100 {
            let name = format!("r_{i}");
            assert_eq!(
                table.lookup(&name).map(|v| format!("{v:?}")),
                entries.lookup(&name).map(|v| format!("{v:?}")),
                "{name} after run {run}"
            );
        }
    }
}

#[test]
fn sparse_reads_across_row_pages_keep_values_and_shadowing_in_push_order() {
    let mut table = SiblingBindings::default();
    table.reserve(4097);
    for i in 0..8193 {
        table.push(Arc::from(format!("a{i}")), Value::Integer(i));
    }
    assert!(table.read.iter().all(|page| page.get().is_none()));
    for i in [0, 63, 64, 4096, 4097, 5120, 5121, 8192] {
        assert_eq!(read(&table, &format!("a{i}")), Some(i));
    }
    assert_eq!(
        table
            .read
            .iter()
            .filter(|page| page.get().is_some())
            .count(),
        5
    );
    table.push(Arc::from("a4096"), Value::Integer(-1));
    assert_eq!(read(&table, "a4096"), Some(-1));
    let rows = table.into_table();
    assert_eq!(rows.len(), 8194);
    for (i, (name, value)) in rows[..8193].iter().enumerate() {
        assert_eq!(&**name, format!("a{i}"));
        assert!(value.bit_eq(&Value::Integer(i as i64)));
    }
    assert!(rows[8193].1.bit_eq(&Value::Integer(-1)));
}

#[test]
fn a_row_read_twice_is_made_once() {
    // A row's binding is made when an expression first reads it and kept: a second read returns
    // the same allocation.
    let mut table = SiblingBindings::default();
    table.reserve(2);
    table.push(Arc::from("a"), Value::Real(1.5));
    table.push(Arc::from("b"), Value::Boolean(true));
    let first = table.lookup("a").expect("bound");
    let second = table.lookup("a").expect("bound");
    assert!(std::ptr::eq(first, second));
    assert!(matches!(first, EvalResult::Scalar(Value::Real(v)) if *v == 1.5));
    assert!(matches!(
        table.lookup("b"),
        Some(EvalResult::Scalar(Value::Boolean(true)))
    ));
}

#[test]
fn an_empty_table_binds_nothing() {
    let table = SiblingBindings::default();
    assert!(table.lookup("a").is_none());
    assert!(table.lookup("").is_none());
    assert!(table.into_table().is_empty());
}

#[test]
fn a_table_past_the_index_reads_alike_by_its_scan() {
    // The scan a table falls back to when a row lands past the index's positions, which the
    // resolver's budgets keep it from reaching: the same latest-wins answers, a row read twice
    // made once.
    let bindings: Vec<(String, i64)> = (0..300)
        .map(|i| (format!("s_{}", i % 37), i64::from(i)))
        .collect();
    let table = assert_reads_alike_from(SiblingBindings::unindexed(), &bindings, &["s_37", ""]);
    let first = table.lookup("s_3").expect("bound");
    assert!(std::ptr::eq(first, table.lookup("s_3").expect("bound")));
    assert_eq!(table.into_table().len(), 300);
}
