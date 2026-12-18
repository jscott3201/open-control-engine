//! The class identity hash (issue #1234): what the canonical content id records for a block's
//! class. It is the signature hash's record without the state length, the state-contract revision
//! and the target-bound flag, so each of those three moves the signature hash alone and every
//! other field moves both.

use crate::class_signature::ClassRecord;
use crate::class_signature_tests::{instance, record};
use crate::{
    BlockKind, DefaultLiteral, DefaultSource, ParamDefault, ParamRule, PortKind, PortNaming,
    class_identity_hash, class_signature_hash, registry,
};

#[test]
fn every_registered_class_has_the_identity_hash_of_its_record() {
    let mut classes = 0;
    for entry in registry::all_entries() {
        let owned = instance(entry.class_path);
        let record = record(&owned);
        assert_eq!(
            class_identity_hash(entry.class_path),
            Some(record.identity_hash()),
            "{}",
            entry.class_path
        );
        // The two hashes are over different bytes, so they are different numbers even for a
        // stateless class that is not target-bound.
        assert_ne!(
            class_identity_hash(entry.class_path),
            class_signature_hash(entry.class_path),
            "{}",
            entry.class_path
        );
        classes += 1;
    }
    assert!(classes > 100, "{classes} classes");
    assert_eq!(class_identity_hash("CDL.Reals.NotAClass"), None);
    assert_eq!(class_identity_hash(""), None);
}

#[test]
fn two_classes_never_share_an_identity_hash() {
    let mut seen = std::collections::BTreeMap::new();
    for entry in registry::all_entries() {
        let hash = class_identity_hash(entry.class_path).unwrap();
        if let Some(other) = seen.insert(hash, entry.class_path) {
            panic!("{other} and {} share {hash:#x}", entry.class_path);
        }
    }
}

#[test]
fn the_state_length_alone_moves_the_signature_hash_and_not_the_identity_hash() {
    for class in [
        "CDL.Discrete.UnitDelay",
        "CDL.Logical.TrueDelay",
        "CDL.Reals.Add",
    ] {
        let owned = instance(class);
        let base = record(&owned);
        for state_len in [0, base.state_len + 1, base.state_len + 7, 1 << 20] {
            if state_len == base.state_len {
                continue;
            }
            let edited = ClassRecord { state_len, ..base };
            assert_ne!(base.hash(), edited.hash(), "{class} at {state_len}");
            assert_eq!(
                base.identity_hash(),
                edited.identity_hash(),
                "{class} at {state_len}"
            );
        }
    }
}

#[test]
fn the_state_contract_revision_alone_moves_the_signature_hash_and_not_the_identity_hash() {
    for class in ["CDL.Discrete.UnitDelay", "CDL.Reals.Add"] {
        let owned = instance(class);
        let base = record(&owned);
        for revision in [base.state_contract_revision + 1, u32::MAX] {
            let edited = ClassRecord {
                state_contract_revision: revision,
                ..base
            };
            assert_ne!(base.hash(), edited.hash(), "{class} at {revision}");
            assert_eq!(base.identity_hash(), edited.identity_hash(), "{class}");
        }
    }
}

#[test]
fn the_target_bound_flag_alone_moves_the_signature_hash_and_not_the_identity_hash() {
    // One class on the list and one off it.
    for class in ["CDL.Reals.Sin", "CDL.Reals.Add"] {
        let owned = instance(class);
        let base = record(&owned);
        let edited = ClassRecord {
            target_bound: !base.target_bound,
            ..base
        };
        assert_ne!(base.hash(), edited.hash(), "{class}");
        assert_eq!(base.identity_hash(), edited.identity_hash(), "{class}");
    }
    assert!(record(&instance("CDL.Reals.Sin")).target_bound);
    assert!(!record(&instance("CDL.Reals.Add")).target_bound);
}

#[test]
fn the_three_omitted_fields_together_still_leave_the_identity_hash() {
    let owned = instance("CDL.Discrete.UnitDelay");
    let base = record(&owned);
    let edited = ClassRecord {
        state_len: base.state_len + 3,
        state_contract_revision: base.state_contract_revision + 1,
        target_bound: !base.target_bound,
        ..base
    };
    assert_ne!(base.hash(), edited.hash());
    assert_eq!(base.identity_hash(), edited.identity_hash());
}

#[test]
fn every_kept_field_moves_both_hashes() {
    let owned = instance("CDL.Reals.Add");
    let base = record(&owned);
    let extra_input = [PortKind::Real, PortKind::Real, PortKind::Real];
    let extra_output = [PortKind::Real, PortKind::Real];
    let retyped_input = [PortKind::Real, PortKind::Integer];
    let retyped_output = [PortKind::Boolean];
    let renamed_input = ["u1", "u3"];
    let renamed_output = ["z"];
    let rule = [ParamRule::RealGreaterThan {
        name: "delta",
        min: 0.0,
    }];
    let literal = [ParamDefault {
        name: "k",
        default: DefaultSource::Literal(DefaultLiteral::Real(1.0)),
    }];
    let required = [ParamDefault {
        name: "k",
        default: DefaultSource::Required,
    }];
    let edits: [(&str, ClassRecord<'_>); 14] = [
        (
            "the class path",
            ClassRecord {
                class_path: "CDL.Reals.Add2",
                ..base
            },
        ),
        (
            "the kind",
            ClassRecord {
                kind: BlockKind::Stateful,
                ..base
            },
        ),
        (
            "a third input",
            ClassRecord {
                inputs: &extra_input,
                ..base
            },
        ),
        (
            "a second output",
            ClassRecord {
                outputs: &extra_output,
                ..base
            },
        ),
        (
            "a retyped input",
            ClassRecord {
                inputs: &retyped_input,
                ..base
            },
        ),
        (
            "a retyped output",
            ClassRecord {
                outputs: &retyped_output,
                ..base
            },
        ),
        (
            "a renamed input",
            ClassRecord {
                input_names: Some(&renamed_input),
                ..base
            },
        ),
        (
            "a renamed output",
            ClassRecord {
                output_names: Some(&renamed_output),
                ..base
            },
        ),
        (
            "dropped port names",
            ClassRecord {
                input_names: None,
                output_names: None,
                ..base
            },
        ),
        (
            "the naming policy",
            ClassRecord {
                naming: PortNaming::Positional,
                ..base
            },
        ),
        (
            "the width-driven flag",
            ClassRecord {
                width_driven: !base.width_driven,
                ..base
            },
        ),
        (
            "the reserved flag",
            ClassRecord {
                reserved: !base.reserved,
                ..base
            },
        ),
        (
            "a parameter rule",
            ClassRecord {
                rules: &rule,
                ..base
            },
        ),
        (
            "a parameter default",
            ClassRecord {
                defaults: &literal,
                ..base
            },
        ),
    ];
    for (what, edited) in edits {
        assert_ne!(base.hash(), edited.hash(), "{what}: signature hash");
        assert_ne!(
            base.identity_hash(),
            edited.identity_hash(),
            "{what}: identity hash"
        );
    }
    // A default's source is identity too: the same name, required or literal.
    let with_literal = ClassRecord {
        defaults: &literal,
        ..base
    };
    let with_required = ClassRecord {
        defaults: &required,
        ..base
    };
    assert_ne!(with_literal.hash(), with_required.hash());
    assert_ne!(with_literal.identity_hash(), with_required.identity_hash());
}

#[test]
fn a_derived_default_formula_moves_neither_hash() {
    let owned = instance("CDL.Reals.PIDWithReset");
    let base = record(&owned);
    let reworded: Vec<ParamDefault> = base
        .defaults
        .iter()
        .map(|d| match d.default {
            DefaultSource::Derived { .. } => ParamDefault {
                name: d.name,
                default: DefaultSource::Derived {
                    formula: "reworded documentation",
                },
            },
            _ => *d,
        })
        .collect();
    assert!(
        base.defaults
            .iter()
            .zip(&reworded)
            .any(|(a, b)| match (a.default, b.default) {
                (DefaultSource::Derived { formula: a }, DefaultSource::Derived { formula: b }) =>
                    a != b,
                _ => false,
            })
    );
    let edited = ClassRecord {
        defaults: &reworded,
        ..base
    };
    assert_eq!(base.hash(), edited.hash());
    assert_eq!(base.identity_hash(), edited.identity_hash());
}

/// `SampleTrigger`'s signature hash in the blobs of releases 0.5.0 and 0.6.0, when the class
/// stored one state word (`oce-api`'s `content_id_state_layout.rs` reads the same value out of
/// the frozen 0.6.0 blob).
const SAMPLE_TRIGGER_WITH_ONE_STATE_WORD: u64 = 0x7e9a_42ca_e1e2_f6b9;

#[test]
fn sample_trigger_of_release_0_6_0_differs_from_todays_in_its_state_length_alone() {
    // A real pair of layouts of one class: since issue #835 the class stores two state words, with
    // the ports, rules and defaults it had. Today's record with one word is the released hash, so
    // nothing else in the record moved, and the two layouts have one identity hash.
    let owned = instance("CDL.Logical.Sources.SampleTrigger");
    let now = record(&owned);
    assert_eq!(now.state_len, 2);
    let released = ClassRecord {
        state_len: 1,
        ..now
    };
    assert_eq!(released.hash(), SAMPLE_TRIGGER_WITH_ONE_STATE_WORD);
    assert_ne!(now.hash(), SAMPLE_TRIGGER_WITH_ONE_STATE_WORD);
    assert_eq!(released.identity_hash(), now.identity_hash());
    assert_eq!(
        class_identity_hash("CDL.Logical.Sources.SampleTrigger"),
        Some(released.identity_hash())
    );
}
