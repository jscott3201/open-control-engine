//! What a refused list says and what an application costs, in allocations and never in time.

use allocation_counter::measure;
use oce_api::Engine;

use super::{apply, apply_to_mutant};
use crate::receipt::ReceiptValue;
use crate::reuse_tests::support::time_tables::{Table, time_table, time_tables};

fn loaded(document: &[u8]) -> Engine {
    let mut engine = Engine::new();
    let _ = engine.load_cxf(document).expect("the tables load");
    engine
}

/// The edits as `apply` takes them: in path order.
fn sorted(edits: &[(String, f64)]) -> Vec<(&str, ReceiptValue)> {
    let mut edits: Vec<_> = edits
        .iter()
        .map(|(path, value)| (path.as_str(), ReceiptValue::Real(*value)))
        .collect();
    edits.sort_by_key(|(path, _)| *path);
    edits
}

/// `count` tables named `t00`, `t01`, … whose second time an edit takes past the third. The model
/// declares them the other way round, so its order, in which the engine gives the causes, is not
/// the order of the paths.
fn falling_tables(count: usize) -> (Vec<u8>, Vec<(String, f64)>) {
    let names: Vec<_> = (0..count)
        .map(|index| (format!("t{index:02}"), format!("y{index:02}")))
        .collect();
    let tables: Vec<_> = names
        .iter()
        .rev()
        .map(|(name, output)| Table {
            name,
            output,
            times: &[0.0, 60.0, 120.0],
            time_scale: 1.0,
            period: 300.0,
        })
        .collect();
    let edits = names
        .iter()
        .map(|(name, _)| (format!("urn:verify:table#top.{name}.table_2_1"), 200.0));
    (time_tables(&tables), edits.collect())
}

/// A table with several errors gives each of them, so one run tells everything to repair.
#[test]
fn the_detail_of_a_refusal_gives_every_error_about_one_block() {
    let document = time_table(&[0.0, 60.0, 120.0], 1.0, 400.0);
    let path = |name: &str| format!("urn:verify:table#top.tab.{name}");
    let edits = [
        (path("table_1_1"), 30.0),
        (path("table_2_1"), 500.0),
        (path("period"), 100.0),
    ];
    // Three errors about a list of three, and one about a single edit.
    for (edits, count) in [(&edits[..], 3), (&edits[1..2], 1)] {
        let edits = sorted(edits);
        let error = apply(&mut loaded(&document), &edits, "s").unwrap_err();
        let detail = error.detail();
        let told = [
            "must have nondecreasing time values",
            "must start at time 0",
            "must be smaller than `period`",
        ];
        for (index, text) in told.iter().enumerate() {
            let expected = usize::from(index < count);
            assert_eq!(detail.matches(text).count(), expected, "{detail}");
        }
        assert!(!detail.contains("more errors"), "{detail}");
    }
}

#[test]
fn a_refusal_carries_the_first_cause_in_path_order_and_tells_the_others() {
    let (document, mut edits) = falling_tables(3);
    // `t00` is sound; `t01` and `t02` are refused, each for its own values.
    edits[0].1 = 90.0;
    edits.push(("urn:verify:table#top.t01.period".to_owned(), 400.0));
    let error = apply(&mut loaded(&document), &sorted(&edits), "scenarios[0]").unwrap_err();
    assert_eq!(
        (error.code(), error.cause(), error.path(), error.subject()),
        (
            "param-refused",
            Some("param-range"),
            Some("urn:verify:table#top.t01.table_2_1"),
            "scenarios[0]"
        )
    );
    let told = |name: &str| {
        format!("a load would refuse the values of 'urn:verify:table#top.{name}.table_2_1'")
    };
    let detail = error.detail();
    assert!(
        detail.starts_with("the engine refuses the edits, "),
        "{detail}"
    );
    let (first, second) = (detail.find(&told("t01")), detail.find(&told("t02")));
    assert!(first.is_some() && first < second, "{detail}");
    assert!(
        !detail.contains("t00") && !detail.contains("more"),
        "{detail}"
    );
}

/// Edits of one block are judged together, so the first of those that the errors read is only a
/// place to start. An edit that is sound is not among them: where one edit alone is at fault, the
/// error names it, also behind sound ones in path order.
#[test]
fn a_refusal_names_the_one_edit_of_a_block_that_is_at_fault() {
    let document = time_table(&[0.0, 60.0, 120.0], 1.0, 300.0);
    let path = |name: &str| format!("urn:verify:table#top.tab.{name}");
    let refused_path = |times: &[(&str, f64)]| {
        let edits = times.iter().map(|(name, value)| (path(name), *value));
        let edits: Vec<_> = edits.collect();
        let error = apply(&mut loaded(&document), &sorted(&edits), "s").unwrap_err();
        assert_eq!(error.cause(), Some("param-range"));
        error.path().expect("a path").to_owned()
    };
    let sound = [("period", 400.0), ("table_1_2", 5.0), ("table_3_1", 130.0)];
    for (name, value) in [("table_2_1", -1.0), ("table_1_1", 10.0)] {
        let edits = [&sound[..], &[(name, value)]].concat();
        assert_eq!(refused_path(&edits), path(name));
    }
    // The last time and the period are at fault together.
    let both = [("period", 400.0), ("table_1_2", 5.0), ("table_3_1", 500.0)];
    assert_eq!(refused_path(&both), path("period"));
}

/// A mutant that lacks a parameter and refuses other values gives both causes.
#[test]
fn a_mutant_tells_the_parameter_it_lacks_beside_the_values_it_refuses() {
    let (document, mut edits) = falling_tables(2);
    edits[0].0 = "urn:verify:table#top.gone.table_2_1".to_owned();
    let mut engine = loaded(&document);
    let error = apply_to_mutant(
        &mut engine,
        &sorted(&edits),
        "mutants[0]",
        "m.cxf.json",
        "s",
    )
    .unwrap_err();
    assert_eq!(
        (error.code(), error.cause(), error.path()),
        (
            "mutant-param-refused",
            Some("param-path-unknown"),
            Some("urn:verify:table#top.gone.table_2_1")
        )
    );
    let detail = error.detail();
    assert!(
        detail.contains("`m.cxf.json`") && detail.contains("`s`"),
        "{detail}"
    );
    assert!(detail.contains("t01.table_2_1"), "{detail}");
}

#[test]
fn the_detail_of_a_refusal_gives_eight_errors_and_counts_the_others() {
    let (document, edits) = falling_tables(20);
    let error = apply(&mut loaded(&document), &sorted(&edits), "s").unwrap_err();
    let detail = error.detail();
    assert_eq!(detail.matches("a load would refuse").count(), 8, "{detail}");
    assert!(detail.ends_with("; and 12 more errors"), "{detail}");
}

/// The work budget charges each application of a list as one load of the document
/// (`crate::budget`). The longest list that a scenario can have, 256 edits of the set and 256 of its
/// own, stays within two loads, also where each edit depends on the one before it: in path order,
/// `table_10_1` first, almost every time of the table waits for another one. What it costs is a
/// matter of the table: 512 edits take what one takes and a record for each.
#[test]
fn the_longest_list_costs_at_most_two_of_the_loads_it_is_charged_as() {
    for rows in [512, 1_000, 5_000] {
        let times: Vec<f64> = (0..rows).map(|row| f64::from(row) * 60.0).collect();
        let document = time_table(&times, 1.0, 1e6);
        // Each time but the first moves past the next one.
        let edits: Vec<_> = (2..=rows)
            .rev()
            .take(512)
            .map(|row| {
                let path = format!("urn:verify:table#top.tab.table_{row}_1");
                (path, f64::from(row) * 60.0 + 30.0)
            })
            .collect();
        let cost_of = |edits: &[(String, f64)]| {
            let mut engine = loaded(&document);
            let edits = sorted(edits);
            measure(|| apply(&mut engine, &edits, "s").expect("admitted"))
        };
        let load = measure(|| drop(loaded(&document)));
        assert!(edits.len() >= 511);
        let (all, one) = (cost_of(&edits), cost_of(&edits[..1]));
        assert!(
            all.bytes_total < 2 * load.bytes_total && all.count_total < 2 * load.count_total,
            "{rows} rows: {all:?} for the edits, {load:?} for the load"
        );
        let records = 256 * edits.len() as u64;
        assert!(
            all.bytes_total < one.bytes_total + records && all.count_total < one.count_total + 64,
            "{rows} rows: {all:?} for the edits, {one:?} for one of them"
        );
    }
}
