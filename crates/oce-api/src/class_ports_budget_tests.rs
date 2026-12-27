//! Pass boundaries through the same query used by stage 1.

use super::*;

#[test]
fn only_valid_tables_spend_ports_and_the_one_off_query_has_no_sequence_cap() {
    let mut budget = ClassPortsBudget::default();
    let class = "CDL.Reals.MultiSum";
    let width = |n| [("nin", Value::Integer(n))];
    for n in [32_767, 32_767] {
        assert_eq!(
            budget.resolve(class, &width(n)),
            class_ports(class, &width(n))
        );
    }
    // No ports left. A rejected table still reports the parameter defect first.
    let invalid = width(1_048_577);
    let refused = budget.resolve(class, &invalid);
    assert!(matches!(
        refused,
        Err(ClassPortsError::InvalidParameters { .. })
    ));
    assert_eq!(refused, class_ports(class, &invalid));
    assert_eq!(budget.constructed.words(), 2 * (32_767 + 4_096));
    assert_eq!(
        budget.resolve(class, &width(0)),
        Err(ClassPortsError::ScalarPortsExceeded {
            attempted: 65_537,
            limit: 65_536,
        })
    );
    let wide = class_ports(class, &width(65_536)).unwrap();
    assert_eq!((wide.inputs.len(), wide.outputs.len()), (65_536, 1));
}

#[test]
fn a_port_refusal_charges_only_the_work_already_constructed() {
    let mut budget = ClassPortsBudget::default();
    budget.resolve("CDL.Reals.Abs", &[]).unwrap();
    assert_eq!(
        budget.resolve("CDL.Reals.MultiMax", &[("nin", Value::Integer(65_536))]),
        Err(ClassPortsError::ScalarPortsExceeded {
            attempted: 65_539,
            limit: 65_536
        })
    );
    assert_eq!((budget.constructed.words(), budget.ports), (8192, 2));
}

#[test]
fn a_naming_collision_keeps_both_charges_but_an_invalid_table_spends_neither() {
    // No registered layout collides for valid parameters. The facade rejects `y` as
    // undeclared, so exercise the naming failure at the post-validation seam.
    let class = "CDL.Reals.MultiMax";
    let params = [("nin", Value::Integer(8)), ("y", Value::Real(0.0))];
    let mut budget = ClassPortsBudget::default();
    assert!(matches!(
        budget.resolve(class, &params),
        Err(ClassPortsError::InvalidParameters { .. })
    ));
    assert_eq!((budget.constructed.words(), budget.ports), (0, 0));
    let table = BlockParams {
        values: params
            .into_iter()
            .map(|(name, value)| (Arc::from(name), value))
            .collect(),
    };
    assert!(
        matches!(probe(oce_blocks::lookup(class).unwrap(), &table, Some(&mut budget)),
        Err(ClassPortsError::NameCollision { name, .. }) if name == "y")
    );
    assert_eq!((budget.constructed.words(), budget.ports), (1, 9));
}

fn at_word_limit() -> ClassPortsBudget {
    let mut budget = ClassPortsBudget::default();
    // Seed only the private word counter using the constructor probe from the CXF
    // tests. The sparse corner is *not* a valid facade table. Avoid creating four
    // million assignments: each probe holds 2*rows cells + offset + kind word.
    let make = oce_blocks::lookup("CDL.Reals.Sources.TimeTable")
        .unwrap()
        .make;
    for rows in [524_287, 524_287, 524_287, 524_284] {
        let block = make(&BlockParams {
            values: vec![(Arc::from(format!("table_{rows}_2")), Value::Real(0.0))],
        });
        budget.constructed.charge(block.as_ref()).unwrap();
    }
    assert_eq!(budget.constructed.words(), 4_194_304 - 6);
    // Default 2x2 identity: four gains and two kind buffers.
    let ports = budget.resolve("CDL.Reals.MatrixGain", &[]).unwrap();
    assert_eq!((ports.inputs.len(), ports.outputs.len()), (2, 2));
    assert_eq!(budget.constructed.words(), 4_194_304);
    budget
}

#[test]
fn a_dense_low_arity_matrix_fits_exactly_then_one_kind_word_crosses() {
    let mut budget = at_word_limit();
    let refused = budget
        .resolve("CDL.Reals.MultiMax", &[("nin", Value::Integer(1))])
        .unwrap_err();
    assert_eq!(
        refused,
        ClassPortsError::ConstructedWordsExceeded {
            attempted: 4_194_305,
            limit: 4_194_304
        }
    );
    assert_eq!(
        refused.to_string(),
        "constructed blocks require 4194305 words through this block (limit 4194304)"
    );
    assert_eq!((budget.constructed.words(), budget.ports), (4_194_304, 4));
}

#[test]
fn invalid_parameters_precede_exhausted_words_which_precede_excess_ports() {
    let mut budget = at_word_limit();
    let class = "CDL.Reals.MultiMax";
    assert!(matches!(
        budget.resolve(class, &[("nin", Value::Integer(1_048_577))]),
        Err(ClassPortsError::InvalidParameters { .. })
    ));
    assert_eq!((budget.constructed.words(), budget.ports), (4_194_304, 4));
    assert_eq!(
        budget.resolve(class, &[("nin", Value::Integer(65_536))]),
        Err(ClassPortsError::ConstructedWordsExceeded {
            attempted: 4_194_304 + 8192,
            limit: 4_194_304
        })
    );
    assert_eq!((budget.constructed.words(), budget.ports), (4_194_304, 4));
}
