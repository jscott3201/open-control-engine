//! The typed builder: every refusal it can make without the catalog, and array element naming
//! through `oce_api::param_element_name` (decision 15).

use crate::expected_error::expected;
use crate::support;

use oce_author::{
    Boundary, BuildError, Identifier, IdentifierError, Literal, ProvenanceIdError, SequenceBuilder,
    SignalType, validate, validate_author_side,
};

use support::{codes, econ_enable};

fn builder() -> SequenceBuilder {
    SequenceBuilder::new("s").expect("builder")
}

#[test]
fn the_builder_reproduces_the_worked_example() {
    let built = econ_enable();
    assert_eq!(built.blocks.len(), 2);
    assert_eq!(built.connections.len(), 4);
    assert!(validate(&built).is_empty());
}

#[test]
fn builder_accepts_128_bytes_and_refuses_129_for_every_name_entry_point() {
    for length in [128, 129] {
        let name = "x".repeat(length);
        let input = Boundary::new(Identifier::unchecked(&name), SignalType::Real);
        for error in [
            SequenceBuilder::new(&name).err(),
            builder().input(input).err(),
            builder().block(&name, "CDL.Reals.Abs").err(),
        ] {
            if length == 128 {
                assert_eq!(error, None);
                continue;
            }
            assert_eq!(
                error,
                expected!(BuildError::InvalidName {
                    name: name.clone(),
                    error: expected!(IdentifierError::TooLong { bytes: 129 }),
                })
            );
        }
    }
}

#[test]
fn malformed_and_duplicate_names_are_refused() {
    assert_eq!(
        SequenceBuilder::new("in").err(),
        expected!(BuildError::InvalidName {
            name: "in".to_owned(),
            error: IdentifierError::ReservedWord
        })
    );
    let b = builder().block("a", "CDL.Reals.Abs").expect("block");
    assert_eq!(
        b.clone()
            .parameter("a", SignalType::Real, Literal::Real(1.0))
            .err(),
        expected!(BuildError::DuplicateName {
            name: "a".to_owned()
        })
    );
    assert_eq!(
        b.clone()
            .input(Boundary::new(Identifier::unchecked("a"), SignalType::Real))
            .err(),
        expected!(BuildError::DuplicateName {
            name: "a".to_owned()
        })
    );
    assert_eq!(
        b.clone()
            .output(Boundary::new(
                Identifier::unchecked("x.y"),
                SignalType::Real
            ))
            .err(),
        expected!(BuildError::InvalidName {
            name: "x.y".to_owned(),
            error: expected!(IdentifierError::BadCharacter { offset: 1 })
        })
    );
    assert_eq!(
        b.block("2b", "CDL.Reals.Abs").err(),
        expected!(BuildError::InvalidName {
            name: "2b".to_owned(),
            error: IdentifierError::BadStart
        })
    );
}

#[test]
fn a_malformed_provenance_id_is_refused() {
    assert_eq!(
        builder().derived_from("none").err(),
        expected!(BuildError::InvalidProvenanceId {
            id: "none".to_owned(),
            error: ProvenanceIdError::BadPrefix
        })
    );
    assert!(builder().derived_from("cxf:abc").is_ok());
}

#[test]
fn root_qualifiers_bound_each_segment_and_the_whole_local_prefix() {
    use oce_author::{MAX_IDENTIFIER_BYTES, MAX_TOKEN_BYTES};

    let segment = "a".repeat(MAX_IDENTIFIER_BYTES);
    let mut at_limit = format!("{segment}.");
    at_limit.push_str(&"b".repeat(MAX_TOKEN_BYTES - at_limit.len()));
    for prefix in ["", "g36.source", &at_limit] {
        let model = builder().root_prefix(prefix).unwrap().build();
        assert_eq!(model.root_prefix, prefix);
        let text = oce_author::print_text(&model).unwrap();
        assert_eq!(oce_author::parse_text(&text).unwrap(), model);
    }
    for (invalid, spellable) in [
        (".a", false),
        ("a.", false),
        ("a..b", false),
        ("a.1b", false),
        ("g36.ü", false),
        ("a#b", false),
        ("a/b", false),
        ("a:b", false),
        (format!("{segment}a").as_str(), true),
        (format!("{at_limit}b").as_str(), true),
    ] {
        assert_eq!(
            builder().root_prefix(invalid).err(),
            Some(BuildError::InvalidRootPrefix)
        );
        let mut model = econ_enable();
        model.root_prefix = invalid.to_owned();
        assert_eq!(
            oce_author::print_text(&model).is_ok(),
            spellable,
            "{invalid}"
        );
        assert_eq!(
            codes(&validate_author_side(&model)),
            [("invalid-name", "sequence".into())],
            "{invalid}"
        );
    }
}

#[test]
fn a_guarded_block_and_its_sparse_bounds_match_the_authored_declarations() {
    use oce_author::{Bound, PortBounds};

    let port = PortBounds::new(support::id("y"), None, Some(Bound::Integer(2)));
    assert_eq!(
        builder().port_bounds("abs", port.clone()).err(),
        expected!(BuildError::UnknownBlock {
            block: "abs".to_owned()
        })
    );
    let model = builder()
        .guarded_block("abs", "CDL.Reals.Abs", "have")
        .unwrap()
        .port_bounds("abs", port)
        .unwrap()
        .parameter("have", SignalType::Boolean, Literal::Boolean(false))
        .unwrap()
        .build();
    let text = "sequence s\nderived_from none\nparam have : Boolean = false\nblock abs = CDL.Reals.Abs @if \"have\"\nport abs.y @max 2\n";
    assert_eq!(oce_author::parse_text(text).unwrap(), model);
    assert!(validate_author_side(&model).is_empty());
}

#[test]
fn neither_the_provenance_keyword_nor_the_cdl_extends_is_a_declared_name() {
    // Issue #529: `derived_from` is a text-form statement word, so no declared name may take it
    // (a connection from it would read as a statement); `extends` is still refused, as the
    // Modelica reserved word CDL composite inheritance uses (OBC specification §7.15).
    assert!(oce_author::TEXT_FORM_KEYWORDS.contains(&"derived_from"));
    assert!(!oce_author::TEXT_FORM_KEYWORDS.contains(&"extends"));
    assert!(oce_author::MODELICA_RESERVED_WORDS.contains(&"extends"));
    for (name, error) in [
        ("derived_from", IdentifierError::Keyword),
        ("extends", IdentifierError::ReservedWord),
    ] {
        assert_eq!(
            SequenceBuilder::new(name).err(),
            expected!(BuildError::InvalidName {
                name: name.to_owned(),
                error
            }),
            "{name}"
        );
        assert_eq!(
            builder().block(name, "CDL.Reals.Abs").err(),
            expected!(BuildError::InvalidName {
                name: name.to_owned(),
                error
            }),
            "{name}"
        );
        let mut s = econ_enable();
        s.blocks[0].name = Identifier::unchecked(name);
        assert!(
            codes(&validate_author_side(&s)).contains(&("invalid-name", name.to_owned())),
            "{name}: {:?}",
            codes(&validate_author_side(&s))
        );
    }
    // Neither is refused as a name the catalog gives (a port or a catalog parameter).
    for name in ["derived_from", "extends"] {
        assert_eq!(oce_author::check_identifier_syntax(name), Ok(()), "{name}");
    }
}

#[test]
fn a_malformed_semantic_field_is_refused() {
    let mut boundary = Boundary::new(Identifier::unchecked("u"), SignalType::Real);
    boundary.unit = Some(String::new());
    let error = builder().input(boundary).expect_err("refused");
    assert!(
        matches!(error, BuildError::InvalidSemanticPoint { ref name, ref problem, .. } if name == "u" && problem.starts_with("`unit`")),
        "{error}"
    );
}

#[test]
fn assignments_need_a_declared_block_and_references_a_declared_parameter() {
    assert_eq!(
        builder().assign("nope", "k", Literal::Real(1.0)).err(),
        expected!(BuildError::UnknownBlock {
            block: "nope".to_owned()
        })
    );
    let b = builder()
        .block("c", "CDL.Reals.Sources.Constant")
        .expect("block");
    assert_eq!(
        b.clone().assign_ref("c", "k", "p").err(),
        expected!(BuildError::UnknownReference {
            name: "p".to_owned()
        })
    );
    assert_eq!(
        b.clone().assign("c", "k.x", Literal::Real(1.0)).err(),
        expected!(BuildError::InvalidParameterName {
            name: "k.x".to_owned(),
            error: expected!(IdentifierError::BadCharacter { offset: 1 })
        })
    );
    let b = b
        .parameter("p", SignalType::Real, Literal::Real(2.0))
        .expect("param");
    assert!(b.assign_ref("c", "k", "p").is_ok());
}

#[test]
fn array_elements_are_named_by_the_facade_template() {
    let s = builder()
        .block("sum", "CDL.Reals.MultiSum")
        .and_then(|b| b.assign("sum", "nin", Literal::Integer(2)))
        .and_then(|b| b.assign_element("sum", "k_<i>", &[1], Literal::Real(1.0)))
        .and_then(|b| b.assign_element("sum", "k_<i>", &[2], Literal::Real(-1.0)))
        .and_then(|b| b.block("gain", "CDL.Reals.MatrixGain"))
        .and_then(|b| b.assign_element("gain", "K_<row>_<col>", &[2, 1], Literal::Real(3.0)))
        .expect("builds")
        .build();
    let names: Vec<&str> = s
        .blocks
        .iter()
        .flat_map(|b| b.assignments.iter().map(|a| a.name.as_str()))
        .collect();
    assert_eq!(names, vec!["nin", "k_1", "k_2", "K_2_1"]);
    for (indices, name) in [(&[1usize][..], "k_1"), (&[2][..], "k_2")] {
        assert_eq!(
            oce_api::param_element_name("k_<i>", indices).as_deref(),
            Some(name)
        );
    }
    assert!(
        validate(&s).iter().all(|f| f.code != "unknown-parameter"),
        "{:#?}",
        validate(&s)
    );
    for (template, indices) in [
        ("k_<i>", &[0usize][..]),
        ("k_<i>", &[1, 1][..]),
        ("K_<row>_<col>", &[1][..]),
    ] {
        assert_eq!(
            builder()
                .block("b", "CDL.Reals.MultiSum")
                .and_then(|b| b.assign_element("b", template, indices, Literal::Real(1.0)))
                .err(),
            expected!(BuildError::InvalidElementIndex {
                template: template.to_owned(),
                indices: indices.to_vec()
            })
        );
    }
}

#[test]
fn array_element_names_are_checked_against_the_class_templates() {
    let with = |name: &str| {
        let mut s = econ_enable();
        let mut sum = oce_author::Block::new(support::id("sum"), "CDL.Reals.MultiSum");
        sum.assignments.push(oce_author::Assignment::new(
            support::id("nin"),
            Literal::Integer(2),
        ));
        sum.assignments.push(oce_author::Assignment::new(
            Identifier::unchecked(name),
            Literal::Real(1.0),
        ));
        s.blocks.push(sum);
        codes(&validate_author_side(&s))
    };
    assert_eq!(with("k_2"), vec![]);
    for unknown in ["k_0", "k_02", "k", "k_", "k_1_1", "K_1"] {
        assert_eq!(
            with(unknown),
            vec![("unknown-parameter", format!("sum.{unknown}"))],
            "{unknown}"
        );
    }
    // An element past the configured width is refused: the load gate's vector rule, which
    // `class_ports` runs, judges every element against the resolved length (GitHub #626). Before
    // that, `k_3` on `nin = 2` passed both stages and the engine dropped it.
    assert_eq!(
        with("k_3"),
        vec![("parameter-out-of-range", "sum.k_3".to_owned())]
    );
}

#[test]
fn connection_endpoints_are_checked() {
    for (source, target) in [("a.b.c", "y"), ("", "y"), ("u", "1b.u"), ("u", "b.")] {
        assert!(
            matches!(
                builder().connect(source, target),
                Err(BuildError::MalformedEndpoint { .. })
            ),
            "{source} -> {target}"
        );
    }
    assert!(builder().connect("u", "b.u").is_ok());
}

#[test]
fn errors_display_what_is_wrong() {
    let error = SequenceBuilder::new("1x").expect_err("refused");
    assert_eq!(
        error.to_string(),
        "name `1x`: a name starts with an ASCII letter or `_`"
    );
}
