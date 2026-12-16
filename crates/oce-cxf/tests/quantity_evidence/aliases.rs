//! Exact terms take priority. Probes for a damaged spelling never repair one.
use super::*;

fn claims() -> [(&'static str, String, Json, &'static str); 3] {
    [
        (
            "delta flag",
            format!("{QUDT_SLASH}isDeltaQuantity"),
            json!(true),
            "PressureDifference",
        ),
        (
            "literal name",
            format!("{S231}hasQuantityKind"),
            json!("Custom"),
            "Custom",
        ),
        (
            "kind name",
            format!("{QUDT_HASH}hasQuantityKind"),
            json!({"@id":"q:Pressure"}),
            "http://qudt.org/vocab/quantitykind/Pressure",
        ),
    ]
}

fn source(name: &str) -> Json {
    if name == "delta flag" {
        pressure()
    } else {
        base(QUDT_HASH)
    }
}

#[test]
fn outer_spaces_do_not_erase_an_exact_inner_term() {
    for (name, predicate, value, _) in claims() {
        let mut doc = source(name);
        doc["@context"][name] = json!(predicate);
        for key in [
            format!(" {name}"),
            format!("{name} "),
            format!("  {name}  "),
        ] {
            refused(
                &with(doc.clone(), PORT, &key, value.clone()),
                MalformedDocument,
            );
            loaded(&with(doc.clone(), PARAMETER, &key, json!([1])));
        }
    }
}

#[test]
fn one_wrapper_probes_the_actual_inner_term_before_compaction() {
    for (name, predicate, value, _) in claims() {
        let mut doc = source(name);
        doc["@context"][name] = json!(predicate);
        for key in [
            format!("<{name}>"),
            format!("_:{name}"),
            format!(" <{name}> "),
            format!("< {name} >"),
        ] {
            refused(
                &with(doc.clone(), PORT, &key, value.clone()),
                MalformedDocument,
            );
            loaded(&with(doc.clone(), ORPHAN, &key, json!([1])));
        }
    }
}

#[test]
fn the_exact_padded_key_wins_even_when_trimming_exposes_a_native_property() {
    for (name, predicate, value, label) in claims() {
        for alias in [" display Unit ", " quantity ", " <unit> ", " delta flag "] {
            let mut doc = source(name);
            doc["@context"][alias] = json!(predicate);
            doc = with(doc, PARAMETER, alias, json!([1]));
            let graph = loaded(&with(doc, PORT, alias, value.clone()));
            assert_eq!(terms(&graph, PORT), (None, Some(label.into()), None));
            assert!(graph.signals.iter().flatten().any(|end| {
                end.iri.as_ref() == PORT
                    && end
                        .declarations
                        .iter()
                        .any(|d| d.key.as_ref() == alias && d.token.as_ref() == value.to_string())
            }));
        }
    }
}

#[test]
fn generic_guards_still_apply_to_malformed_or_unrelated_terms() {
    let mut doc = pressure();
    doc["@context"][" display Unit "] = json!("urn:vendor:label");
    refused(
        &with(doc, PORT, " display Unit ", json!(true)),
        MalformedDocument,
    );
    let mut doc = pressure();
    doc["@context"]["delta flag"] = json!(format!("{QUDT_SLASH}isDeltaQuantity"));
    refused(
        &with(doc.clone(), PORT, "delta\u{200b} flag", json!(true)),
        MalformedDocument,
    );
    let scoped = with(
        with(doc, PORT, "delta flag ", json!(true)),
        PORT,
        "@context",
        json!({}),
    );
    refused(&scoped, NonSubsetConstruct);
}

#[test]
fn no_recursive_unwrapping_keyword_expansion_or_fuzzy_alias_repair() {
    let mut doc = pressure();
    doc["@context"]["delta flag"] = json!(format!("{QUDT_SLASH}isDeltaQuantity"));
    for key in [
        "@delta flag",
        "<<delta flag>>",
        "_:<delta flag>",
        "del ta flag",
        "delta  flag",
    ] {
        assert_eq!(
            terms(&loaded(&with(doc.clone(), PORT, key, json!(true))), PORT).1,
            Some(format!("{Q}Pressure"))
        );
    }
    for key in [" delta flag ", "<delta flag>"] {
        let mut shadow = doc.clone();
        shadow["@context"][key] = json!("urn:vendor:flag");
        assert_eq!(
            terms(&loaded(&with(shadow, PORT, key, json!(true))), PORT).1,
            Some(format!("{Q}Pressure"))
        );
    }
    doc["@context"]["deltaflag"] = json!(format!("{QUDT_HASH}isDeltaQuantity"));
    doc["@context"]["delta flag"] = json!("urn:vendor:flag");
    for key in ["<delta flag>", "_:delta flag", " delta flag "] {
        assert_eq!(
            terms(&loaded(&with(doc.clone(), PORT, key, json!(true))), PORT).1,
            Some(format!("{Q}Pressure"))
        );
    }
}
