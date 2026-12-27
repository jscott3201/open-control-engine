//! The instance namespace against the engine (issue #677): the emitter's rule refuses every
//! namespace whose IRIs the engine reads as relative, and [`emit_validated`] judges exactly the
//! bytes it returns, under the caller's namespace.
//!
//! Until issue #677 the rule asked only for printable ASCII ending in `#`, `/` or `:`, so `#`,
//! `/`, `:`, `_:`, `S231#` and `a#b/` passed and every IRI written under them was refused by the
//! engine as `relative-iri`, while `oce emit`'s stage 2 loaded the document emitted under the
//! default namespace and found nothing.

use crate::support;

use oce_author::{
    Boundary, DEFAULT_NAMESPACE, EmitError, EmitOptions, Sequence, SignalType, Validated, emit,
    emit_validated, parse_text, validate,
};

use support::cxf::load;
use support::{econ_enable, id};

fn options(namespace: &str) -> EmitOptions {
    EmitOptions::new().with_namespace(namespace)
}

/// The codes of the engine's refusal of `bytes`, or `None` when it loads them.
fn refusal_codes(bytes: &[u8]) -> Option<Vec<String>> {
    let mut engine = oce_api::Engine::new();
    match engine.load_cxf(bytes) {
        Ok(_) => None,
        Err(error) => Some(
            error
                .all_diagnostics()
                .map(|d| d.code.as_str().to_owned())
                .collect(),
        ),
    }
}

/// Load `bytes` and require no warning: stage 2 turns every load warning into an error finding,
/// but `stage-zero-hold`, which these sequences cannot raise (they hold no `Stage`).
fn load_warning_free(namespace: &str, bytes: &[u8]) {
    let (_, report) = load(bytes).unwrap_or_else(|e| panic!("{namespace:?} refused: {e}"));
    let codes: Vec<&str> = report.warnings.iter().map(|w| w.code.as_str()).collect();
    assert!(codes.is_empty(), "{namespace:?} warned: {codes:?}");
}

/// The problem the rule states for `namespace`, or `None` when it is accepted.
fn problem(s: &Sequence, namespace: &str) -> Option<String> {
    match emit(s, &options(namespace)) {
        Ok(_) => None,
        Err(EmitError::InvalidNamespace { problem, .. }) => Some(problem.to_owned()),
        Err(other) => panic!("{namespace:?}: {other}"),
    }
}

#[test]
fn emission_checks_the_actual_namespace_before_mapping_diagnostics() {
    let mut sequence = econ_enable();
    sequence.root_prefix = vec!["p".repeat(63); 4].join(".");
    let namespace = format!("urn:{}:", "x".repeat(251));
    assert_eq!(namespace.len(), 256);
    assert!(validate(&sequence).is_empty());
    let options = options(&namespace);
    for error in [
        emit(&sequence, &options).unwrap_err(),
        emit_validated(&sequence, &options).unwrap_err(),
    ] {
        let EmitError::Invalid { 0: findings, .. } = error else {
            panic!("{error:?}")
        };
        assert_eq!(
            support::codes(&findings),
            [("invalid-name", "sequence".into())]
        );
    }
}

#[test]
fn the_issues_namespaces_and_the_s231_scheme_are_refused() {
    let s = econ_enable();
    for namespace in ["#", "/", ":", "_:", "S231#", "a#b/", "#a:", "/x:"] {
        let refused = problem(&s, namespace).unwrap_or_else(|| panic!("{namespace:?} accepted"));
        assert!(
            refused.starts_with("has no scheme"),
            "{namespace:?}: {refused}"
        );
    }
    for namespace in ["1a:", "-a:", "+a:", ".a:", "a_b:", "a/b:", "a#b:", "a%41:"] {
        let refused = problem(&s, namespace).unwrap_or_else(|| panic!("{namespace:?} accepted"));
        assert!(
            refused.starts_with("has no scheme: before its first `:`"),
            "{namespace:?}: {refused}"
        );
    }
    for namespace in ["S231:", "S231:x/", "S231://example.org/"] {
        let refused = problem(&s, namespace).unwrap_or_else(|| panic!("{namespace:?} accepted"));
        assert!(
            refused.starts_with("has the scheme `S231`"),
            "{namespace:?}: {refused}"
        );
    }
    // A scheme is checked before the ending: `urn:plant` keeps its old refusal.
    assert_eq!(
        problem(&s, "urn:plant").as_deref(),
        Some("does not end in `#`, `/` or `:`")
    );
    assert_eq!(
        problem(&s, "plant").as_deref(),
        Some("has no scheme: an absolute IRI starts with one and a `:`")
    );
}

#[test]
fn every_scheme_spelling_is_accepted_and_loads() {
    let s = econ_enable();
    for namespace in [
        DEFAULT_NAMESPACE,
        "a:",
        "Z:",
        "a+b.c-d:",
        "urn:#",
        "http:",
        "http://example.org/x/",
        "https://example.org/x#",
        "s231:",
        "S2310:",
        "xS231:",
        "urn:plant:ahu1#",
    ] {
        assert_eq!(problem(&s, namespace), None, "{namespace:?}");
        let bytes = emit(&s, &options(namespace)).expect("accepted");
        load_warning_free(namespace, &bytes);
    }
}

#[test]
fn the_s231_scheme_is_refused_whole_though_the_engine_splits_only_some_of_it() {
    // The rule's conservative side, pinned against the engine. Each namespace below is spelled
    // into the default emission by hand. `S231:` and `S231:x/` load, but as compact IRIs: the
    // model's root is in the vocabulary's namespace, not under the namespace written.
    // `S231://example.org/` is no compact IRI (a suffix that begins with `//` is never split), so
    // it loads as written; the rule refuses it all the same.
    let s = econ_enable();
    let default =
        String::from_utf8(emit(&s, &EmitOptions::new()).expect("default")).expect("UTF-8");
    for (namespace, expanded) in [
        ("S231:", true),
        ("S231:x/", true),
        ("S231://example.org/", false),
    ] {
        assert!(problem(&s, namespace).is_some(), "{namespace:?} accepted");
        let replaced = default.replace(DEFAULT_NAMESPACE, namespace);
        let (_, report) = load(replaced.as_bytes()).unwrap_or_else(|e| panic!("{namespace}: {e}"));
        let root = report.model_id.as_str();
        assert_eq!(
            root.starts_with("http://data.ashrae.org/S231#"),
            expanded,
            "{namespace}: {root}"
        );
        assert_eq!(
            root.starts_with(namespace),
            !expanded,
            "{namespace}: {root}"
        );
    }
}

#[test]
fn the_rule_agrees_with_the_engine_on_every_printable_character() {
    // Each printable ASCII character first in a scheme, later in a scheme, alone before the
    // colon and after it. Accepted: the emitted document loads without a warning. Refused for
    // its scheme: the same document with the default namespace replaced by it textually is
    // refused, and only as `relative-iri`. (`"` and `\` are refused by the character rule first,
    // and would make the textual replacement no JSON at all.)
    let s = econ_enable();
    let default =
        String::from_utf8(emit(&s, &EmitOptions::new()).expect("default")).expect("UTF-8");
    let (mut accepted, mut schemeless) = (0, 0);
    for byte in 0x21_u8..=0x7e {
        let c = char::from(byte);
        for namespace in [
            format!("{c}x:"),
            format!("x{c}:"),
            format!("{c}:"),
            format!("x:{c}#"),
        ] {
            match problem(&s, &namespace) {
                None => {
                    let bytes = emit(&s, &options(&namespace)).expect("accepted");
                    load_warning_free(&namespace, &bytes);
                    accepted += 1;
                }
                Some(refused) if refused.starts_with("has no scheme") => {
                    let replaced = default.replace(DEFAULT_NAMESPACE, &namespace);
                    let codes = refusal_codes(replaced.as_bytes()).unwrap_or_else(|| {
                        panic!("{namespace:?} refused without a scheme, loaded by the engine")
                    });
                    assert!(
                        !codes.is_empty() && codes.iter().all(|code| code == "relative-iri"),
                        "{namespace:?}: {codes:?}"
                    );
                    schemeless += 1;
                }
                Some(_) => {}
            }
        }
    }
    // Pinned so that a widened or narrowed rule is seen here. Of the 94 characters, 9 are
    // refused by the character rule; 52 letters may start a scheme and 65 characters (letters,
    // digits, `+`, `-`, `.`) may follow its first. So: `{c}x:` 52 accepted and 33 without a
    // scheme; `x{c}:` 65, and `x::` whose scheme is `x`, accepted and 19 without; `{c}:` 52 and
    // 33; `x:{c}#` 85 accepted.
    assert_eq!((accepted, schemeless), (255, 85));
}

#[test]
fn emit_validated_returns_the_bytes_emit_writes_and_validates_findings() {
    for name in [
        "econ_enable",
        "every_element",
        "cooling_only_system_requests",
    ] {
        let text = std::fs::read_to_string(support::fixture(&format!("text/{name}.oce")))
            .expect("the fixture");
        let s = parse_text(&text).expect("the fixture parses");
        for namespace in [
            DEFAULT_NAMESPACE,
            "urn:plant:ahu1#",
            "https://example.org/site/",
        ] {
            let mut s = s.clone();
            if s.origin_root.is_some() {
                assert!(matches!(
                    emit_validated(&s, &options(namespace)),
                    Err(EmitError::InvalidNamespace { .. })
                ));
                s.rebase(namespace, |_, _, _| true).unwrap();
            }
            let Validated {
                bytes, findings, ..
            } = emit_validated(&s, &options(namespace)).expect("emitted");
            assert_eq!(
                bytes,
                emit(&s, &options(namespace)).expect("emitted"),
                "{name}"
            );
            assert_eq!(findings, validate(&s), "{name} under {namespace}");
            assert!(load(&bytes).is_ok(), "{name}");
        }
    }
}

#[test]
fn stage_two_maps_the_engines_findings_back_under_the_callers_namespace() {
    // The engine names the unused input by the IRI written under the caller's namespace; the
    // finding is still about `spare`, as under the default.
    let mut s = econ_enable();
    s.inputs.push(Boundary::new(id("spare"), SignalType::Real));
    let expected = validate(&s);
    assert_eq!(expected.len(), 1);
    assert_eq!(expected[0].subject, "spare");
    for namespace in ["urn:plant:ahu1#", "a:", "https://example.org/x/y/"] {
        let validated = emit_validated(&s, &options(namespace)).expect("stage 1 passes");
        assert_eq!(validated.findings, expected, "{namespace}");
        let (_, report) = load(&validated.bytes).expect("loads with a warning");
        let subjects: Vec<String> = report
            .warnings
            .iter()
            .map(|w| format!("{:?}", w.subject))
            .collect();
        assert!(
            subjects
                .iter()
                .any(|subject| subject.contains(&format!("{namespace}econ_enable.spare"))),
            "{namespace}: {subjects:?}"
        );
    }
}

#[test]
fn emit_validated_refuses_as_emit_does_and_in_its_order() {
    let mut s = econ_enable();
    s.blocks[0].class_path = "CDL.Reals.Nope".to_owned();
    // The namespace first, then stage 1 with every finding.
    assert!(matches!(
        emit_validated(&s, &options("#")),
        Err(EmitError::InvalidNamespace { .. })
    ));
    match emit_validated(&s, &EmitOptions::new()) {
        Err(EmitError::Invalid { 0: findings, .. }) => {
            assert_eq!(findings, oce_author::validate_author_side(&s));
        }
        other => panic!("{other:?}"),
    }
}
