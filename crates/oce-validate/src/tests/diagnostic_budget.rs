//! The budget of text each validator pass holds its diagnostics to (issue #726): what fits is
//! listed whole, the first diagnostic that does not fit ends the list, and one closing
//! `resource-limit-exceeded` error, after the sorted diagnostics, counts the rest and refuses the
//! model, warnings included (the ruling of GitHub #713 for the reader's list, mirrored).
//!
//! The list itself is tested in `oce-diag`; these pin what the validator's entry points return.

use super::common::*;
use crate::validate_block_parameters;

/// The budget of message and subject text (`oce_diag::MAX_DIAGNOSTIC_TEXT_BYTES`), restated so
/// this test fails if it moves without review.
const BUDGET: usize = 8 * 1024 * 1024;

/// The closing error for `unlisted` diagnostics, the first of them described as `first`.
fn closing(unlisted: u64, first: &str) -> oce_diag::Diagnostic {
    oce_diag::Diagnostic::error(
        DiagCode::ResourceLimitExceeded,
        format!(
            "{unlisted} more diagnostic(s) are not listed, the first of them {first}: a \
             diagnostic list holds at most 8388608 bytes of message and subject text"
        ),
    )
}

/// The bytes a diagnostic spends of the budget: its message and its subject.
fn text(diag: &oce_diag::Diagnostic) -> usize {
    diag.message.len() + diag.subject.as_deref().map_or(0, str::len)
}

/// Two Real connectors wired together with distinct, short `displayUnit` labels.
fn divergent_pair(first_id: u32) -> [Connector; 2] {
    let display = |unit: &str| RealAttrs {
        display_unit: Some(Arc::from(unit)),
        ..RealAttrs::default()
    };
    [
        real_conn(first_id, first_id, Dir::Out, display("")),
        real_conn(first_id + 1, first_id + 1, Dir::In, display("b")),
    ]
}

fn divergent_model() -> ModelGraph {
    let mut model = ModelGraph::new();
    model.connectors.extend(divergent_pair(0));
    model.connections.push(conn_edge(0, 1));
    model
}

/// The text one divergent pair's warning spends.
fn divergence_text() -> usize {
    let warnings = unify_attributes(&mut divergent_model())
        .expect("a warning")
        .warnings;
    assert_eq!(codes(&warnings), [DiagCode::DisplayUnitDivergence]);
    text(&warnings[0])
}

/// One large warning made of individually bounded labels. `displayUnit` is quoted
/// once per distinct declaration. An eight-digit label and 56 escaped tabs cost
/// 456 bytes, plus two quotes and a comma-space separator. Adjust only the subject
/// to spend the remaining bytes; it fits inside the 512-byte identifier limit.
fn warning_of_size(bytes: usize) -> ModelGraph {
    let mut graph = divergent_model();
    let base = divergence_text() - "connector#0".len();
    let per_label = 8 + 56 * 8 + 4;
    let extra = (bytes - base) / per_label;
    graph.connectors[0].iri = Some(Arc::from("s".repeat((bytes - base) % per_label)));
    for i in 0..extra {
        let id = graph.connectors.len() as u32;
        let label = format!("{i:08}{}", "\t".repeat(56));
        graph.connectors.push(real_conn(
            id,
            id,
            Dir::In,
            RealAttrs {
                display_unit: Some(label.into()),
                ..RealAttrs::default()
            },
        ));
        graph.connections.push(conn_edge(0, id));
    }
    graph
}

#[test]
fn wide_flat_conflicts_count_distinct_labels_but_quote_only_four() {
    let mut graph = ModelGraph::new();
    for i in 0..4096 {
        let label: Arc<str> = format!("{i:04}{}", "\t".repeat(2048)).into();
        graph.connectors.push(real_conn(
            i,
            i,
            if i == 0 { Dir::Out } else { Dir::In },
            RealAttrs {
                unit: Some(label.clone()),
                quantity: Some(label),
                ..Default::default()
            },
        ));
        if i != 0 {
            graph.connections.push(conn_edge(0, i));
        }
    }
    let errors = unify_attributes(&mut graph).unwrap_err().diagnostics;
    assert_eq!(errors.len(), 2);
    for error in errors {
        assert_eq!(error.code, DiagCode::UnitQuantityMismatch);
        assert!(error.message.contains("4092 more"));
        assert!(error.message.contains("connector#0 and connector#1"));
        assert!(error.message.len() < 4096);
    }
}

#[test]
fn warnings_that_fill_the_budget_exactly_pass_and_one_byte_more_refuses_the_model() {
    let warnings = unify_attributes(&mut warning_of_size(BUDGET))
        .expect("exactly the budget")
        .warnings;
    assert_eq!(warnings.len(), 1);
    assert_eq!(text(&warnings[0]), BUDGET);
    let mut over = warning_of_size(BUDGET + 1);
    let subject = over.connectors[0].iri.clone().unwrap();
    let err = unify_attributes(&mut over).expect_err("one byte over");
    assert_eq!(
        err.diagnostics,
        [closing(
            1,
            &format!("`display-unit-divergence` on `{subject}`")
        )]
    );
}

#[test]
fn the_budget_is_spent_by_every_listed_diagnostic_together() {
    for over in [0, 1] {
        let mut model = warning_of_size(BUDGET + over - divergence_text());
        let id = model.connectors.len() as u32;
        let mut pair = divergent_pair(id);
        // Same charge as the probe, lexically after the large warning's subject.
        pair[0].iri = Some(Arc::from("zonnector#2"));
        model.connectors.extend(pair);
        model.connections.push(conn_edge(id, id + 1));
        let result = unify_attributes(&mut model);
        if over == 0 {
            let both = result.expect("together, exactly").warnings;
            assert_eq!(both.len(), 2);
            assert_eq!(both.iter().map(text).sum::<usize>(), BUDGET);
        } else {
            assert_eq!(
                result.unwrap_err().diagnostics,
                [closing(1, "`display-unit-divergence` on `zonnector#2`")]
            );
        }
    }
}

/// A block of an unregistered class, so only the class-independent rules run, carrying the
/// parameter `p` twice: one `duplicate-parameter` error, located on `subject`.
fn duplicate_block(id: u32, subject: &str) -> BlockInstance {
    BlockInstance {
        instance_iri: Some(Arc::from(subject)),
        ..block_with_params(id, "X", &[], &[], vec![rp("p", 1.0), rp("p", 2.0)])
    }
}

#[test]
fn errors_past_the_budget_close_with_a_count_after_the_sorted_ones() {
    let probe = validate(&ModelGraph {
        blocks: vec![duplicate_block(0, "")],
        ..ModelGraph::new()
    })
    .expect_err("a duplicate parameter");
    let message = probe.diagnostics[0].message.len();
    // Each listed error spends 512 bytes. Reverse the subjects so sorting is observable;
    // the next three are counted in raised order, even though they would sort earlier.
    let fit = BUDGET / 512;
    let subject = |i: usize| format!("{i:06}{}", "x".repeat(512 - message - 6));
    let mut blocks: Vec<_> = (0..fit)
        .map(|i| duplicate_block(i as u32, &subject(fit - i)))
        .collect();
    for name in ["urn:c", "urn:b", "urn:d"] {
        blocks.push(duplicate_block(blocks.len() as u32, name));
    }
    let model = ModelGraph {
        blocks,
        ..ModelGraph::new()
    };
    let err = validate(&model).expect_err("duplicates");
    assert_eq!(err.diagnostics.len(), fit + 1);
    for (i, d) in err.diagnostics[..fit].iter().enumerate() {
        assert_eq!(d.subject.as_deref(), Some(subject(i + 1).as_str()));
        assert_eq!(d.code, DiagCode::DuplicateParameter);
    }
    assert_eq!(
        err.diagnostics[fit],
        closing(3, "`duplicate-parameter` on `urn:c`")
    );
    assert_eq!(validate(&model).unwrap_err().diagnostics, err.diagnostics);
}

#[test]
fn a_finding_larger_than_the_whole_budget_leaves_the_closing_error_alone() {
    let mut graph = warning_of_size(BUDGET + 1);
    let long = format!("urn:{}", "k".repeat(BUDGET));
    graph.connectors[0].iri = Some(long.into());
    let err = unify_attributes(&mut graph).expect_err("one oversize finding");
    let quoted = format!("`display-unit-divergence` on `urn:{}…`", "k".repeat(505));
    assert_eq!(err.diagnostics, [closing(1, &quoted)]);
}

#[test]
fn a_block_s_parameters_alone_are_held_to_the_budget() {
    let name: Arc<str> = "p".repeat(513).into();
    let message = format!(
        "block `X` carries duplicate parameter name `{}…`",
        "p".repeat(509)
    );
    let fit = BUDGET / (message.len() + "block#0".len());
    let params = ParamTable {
        values: vec![(name, Value::Real(1.0)); fit + 2],
    };
    let err = validate_block_parameters("X", &params).expect_err("past the budget");
    assert_eq!(err.diagnostics.len(), fit + 1);
    assert!(err.diagnostics[..fit].iter().all(|d| d.message == message));
    assert_eq!(
        err.diagnostics[fit],
        closing(1, "`duplicate-parameter` on `block#0`")
    );
}
