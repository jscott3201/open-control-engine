//! The published schema of the vector format: regenerated and compared byte for byte, walked for
//! keywords outside the strict profile, and checked for its closed objects, its two map shapes
//! and its four `anyOf` sites (vectors note decision 17).

mod support;

use oce_verify::{
    SCHEMA_PROFILE_KEYWORDS, VECTORS_JSON_SCHEMA, VECTORS_SCHEMA, vectors_json_schema,
};
use serde_json::{Value, json};

use support::{compare_or_bless, crate_dir};

#[test]
fn published_schema_matches_the_regenerated_bytes() {
    let generated = vectors_json_schema();
    compare_or_bless(&crate_dir().join("schema/vectors.schema.json"), &generated);
    if !oce_bless::enabled(support::BLESS_SWITCH) {
        assert_eq!(
            VECTORS_JSON_SCHEMA, generated,
            "the compiled-in copy is the file"
        );
    }
}

#[test]
fn schema_generation_is_deterministic() {
    assert_eq!(vectors_json_schema(), vectors_json_schema());
}

#[test]
fn the_comparison_fails_on_one_changed_byte() {
    // The control for the byte comparison above: the same check, given the generated schema with
    // one space more, must fail. Under the bless switch that check writes instead of comparing,
    // so there is nothing to control.
    if oce_bless::enabled(support::BLESS_SWITCH) {
        return;
    }
    let mut edited = vectors_json_schema();
    edited.insert(1, ' ');
    let path = crate_dir().join("schema/vectors.schema.json");
    let outcome = std::panic::catch_unwind(|| compare_or_bless(&path, &edited));
    assert!(
        outcome.is_err(),
        "a one-byte difference fails the comparison"
    );
}

fn published() -> Value {
    serde_json::from_str(VECTORS_JSON_SCHEMA).expect("the published schema is JSON")
}

/// Walk every schema object (not the contents of `properties` maps, `enum` lists or `required`
/// lists, whose keys and items are data) and collect what breaks the profile.
fn profile_violations(schema: &Value, path: &str, out: &mut Vec<String>) {
    let Value::Object(map) = schema else {
        out.push(format!("{path}: a schema must be an object"));
        return;
    };
    for (key, value) in map {
        let here = format!("{path}/{key}");
        if !SCHEMA_PROFILE_KEYWORDS.contains(&key.as_str()) {
            out.push(format!("{here}: keyword outside the strict profile"));
            continue;
        }
        match key.as_str() {
            "$defs" | "properties" => match value {
                Value::Object(children) => {
                    for (name, child) in children {
                        profile_violations(child, &format!("{here}/{name}"), out);
                    }
                }
                _ => out.push(format!("{here}: not an object")),
            },
            "items" => profile_violations(value, &here, out),
            "anyOf" => match value {
                Value::Array(branches) => {
                    for (index, branch) in branches.iter().enumerate() {
                        profile_violations(branch, &format!("{here}/{index}"), out);
                    }
                }
                _ => out.push(format!("{here}: not an array")),
            },
            // `false` closes an object; a schema makes it a map of that shape.
            "additionalProperties" if value != &Value::Bool(false) => {
                if value.is_object() {
                    profile_violations(value, &here, out);
                } else {
                    out.push(format!("{here}: neither false nor a schema"));
                }
            }
            "type" if !value.is_string() => {
                out.push(format!("{here}: one type per schema, never a list or null"));
            }
            _ => {}
        }
    }
    if map.get("type") == Some(&json!("null")) {
        out.push(format!("{path}: null is never a value"));
    }
    if map.get("type") == Some(&json!("object")) {
        let closed = map.get("additionalProperties") == Some(&Value::Bool(false));
        let is_map = map
            .get("additionalProperties")
            .is_some_and(Value::is_object);
        match (map.contains_key("properties"), closed, is_map) {
            (true, true, _) | (false, _, true) => {}
            (true, false, _) => out.push(format!("{path}: an object with properties is closed")),
            (false, _, false) => out.push(format!("{path}: an object is closed or a map")),
        }
        let properties: Vec<&str> = map
            .get("properties")
            .and_then(Value::as_object)
            .map(|p| p.keys().map(String::as_str).collect())
            .unwrap_or_default();
        for key in map
            .get("required")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            if !key.as_str().is_some_and(|k| properties.contains(&k)) {
                out.push(format!(
                    "{path}: `required` names {key}, which is no property"
                ));
            }
        }
    }
}

#[test]
fn published_schema_keeps_to_the_strict_profile() {
    let mut violations = Vec::new();
    profile_violations(&published(), "#", &mut violations);
    assert!(violations.is_empty(), "{violations:#?}");
}

#[test]
fn the_profile_walk_refuses_each_banned_keyword_and_each_open_object() {
    for banned in [
        "oneOf", "allOf", "pattern", "minItems", "format", "const", "default", "not",
    ] {
        let mut schema = published();
        schema["$defs"]["Step"][banned] = Value::Bool(true);
        let mut violations = Vec::new();
        profile_violations(&schema, "#", &mut violations);
        assert_eq!(
            violations,
            vec![format!(
                "#/$defs/Step/{banned}: keyword outside the strict profile"
            )],
            "{banned}"
        );
    }
    let violations_of = |edit: &dyn Fn(&mut Value)| {
        let mut schema = published();
        edit(&mut schema);
        let mut violations = Vec::new();
        profile_violations(&schema, "#", &mut violations);
        violations
    };
    assert_eq!(
        violations_of(&|s| s["$defs"]["Clock"]["additionalProperties"] = json!(true)),
        [
            "#/$defs/Clock/additionalProperties: neither false nor a schema",
            "#/$defs/Clock: an object with properties is closed"
        ]
    );
    assert_eq!(
        violations_of(&|s| {
            s["$defs"]["Clock"]
                .as_object_mut()
                .expect("object")
                .remove("additionalProperties");
        }),
        ["#/$defs/Clock: an object with properties is closed"]
    );
    assert_eq!(
        violations_of(&|s| s["$defs"]["Clock"]["required"] = json!(["step_s", "stride_s"])),
        ["#/$defs/Clock: `required` names \"stride_s\", which is no property"]
    );
    assert_eq!(
        violations_of(
            &|s| s["$defs"]["Clock"]["properties"]["step_s"]["type"] = json!(["number", "null"])
        ),
        ["#/$defs/Clock/properties/step_s/type: one type per schema, never a list or null"]
    );
    assert_eq!(
        violations_of(&|s| s["$defs"]["Clock"]["properties"]["step_s"]["type"] = json!("null")),
        ["#/$defs/Clock/properties/step_s: null is never a value"]
    );
    assert_eq!(
        violations_of(&|s| s["properties"]["params"] = json!({"type": "object"})),
        ["#/properties/params: an object is closed or a map"]
    );
}

fn defs() -> serde_json::Map<String, Value> {
    published()["$defs"].as_object().expect("$defs").clone()
}

fn strings(value: &Value) -> Vec<&str> {
    value
        .as_array()
        .expect("a list")
        .iter()
        .map(|item| item.as_str().expect("a string"))
        .collect()
}

#[test]
fn the_root_is_the_vector_set_with_its_one_schema_tag() {
    let schema = published();
    assert_eq!(
        schema["$schema"],
        "https://json-schema.org/draft/2020-12/schema"
    );
    assert_eq!(schema["title"], "VectorSet");
    assert_eq!(schema["type"], "object");
    assert_eq!(schema["additionalProperties"], false);
    assert_eq!(
        strings(&schema["required"]),
        ["schema", "clock", "scenarios"]
    );
    let properties: Vec<&str> = schema["properties"]
        .as_object()
        .expect("properties")
        .keys()
        .map(String::as_str)
        .collect();
    assert_eq!(
        properties,
        [
            "clock",
            "envelope",
            "mutants",
            "params",
            "scenarios",
            "schema"
        ]
    );
    assert_eq!(schema["properties"]["envelope"]["type"], "string");
    assert_eq!(
        schema["properties"]["envelope"]["enum"],
        json!(["funnel", "aligned-grid"])
    );
    assert_eq!(schema["properties"]["schema"]["type"], "string");
    assert_eq!(
        schema["properties"]["schema"]["enum"],
        json!([VECTORS_SCHEMA])
    );
    assert_eq!(VECTORS_SCHEMA, "oce/vectors/v1");
    // No key the format does not have: the library contract's dropped `tolerance` among them.
    for absent in ["tolerance", "ttol_s", "atol", "rtol"] {
        assert!(
            !VECTORS_JSON_SCHEMA.contains(&format!("\"{absent}\"")),
            "{absent}"
        );
    }
}

#[test]
fn every_definition_has_the_keys_the_format_gives_it() {
    let defs = defs();
    let names: Vec<&str> = defs.keys().map(String::as_str).collect();
    assert_eq!(
        names,
        [
            "Clock",
            "Diagnostic",
            "Expectation",
            "Input",
            "Instant",
            "Mutant",
            "Of",
            "OfStep",
            "Scenario",
            "Step",
            "ToleranceWindow",
            "Value",
            "Window",
            "Within"
        ]
    );
    // (definition, every property, the required ones in declaration order)
    let objects: [(&str, &[&str], &[&str]); 10] = [
        ("Clock", &["horizon_s", "step_s"], &["step_s", "horizon_s"]),
        (
            "Diagnostic",
            &["block", "code", "instance_path", "message"],
            &["block", "code"],
        ),
        ("Instant", &["at_s", "diagnostic"], &["diagnostic", "at_s"]),
        ("Mutant", &["description", "path"], &["path"]),
        (
            "Scenario",
            &["description", "expect", "inputs", "name", "params"],
            &["name", "inputs", "expect"],
        ),
        ("Step", &["t", "value"], &["t", "value"]),
        (
            "Window",
            &["equals", "from_s", "output", "to_s", "when"],
            &["output", "from_s", "to_s", "equals"],
        ),
        (
            "ToleranceWindow",
            &["from_s", "of", "output", "to_s", "when", "within"],
            &["output", "from_s", "to_s", "within", "of"],
        ),
        ("OfStep", &["t", "value"], &["t", "value"]),
        (
            "Within",
            &["atolx", "atoly", "ltolx", "ltoly", "rtolx", "rtoly"],
            &[],
        ),
    ];
    for (name, properties, required) in objects {
        let def = &defs[name];
        assert_eq!(def["type"], "object", "{name}");
        assert_eq!(def["additionalProperties"], false, "{name}");
        let listed: Vec<&str> = def["properties"]
            .as_object()
            .expect("properties")
            .keys()
            .map(String::as_str)
            .collect();
        assert_eq!(listed, properties, "{name}");
        if required.is_empty() {
            assert!(def.get("required").is_none(), "{name}");
        } else {
            assert_eq!(strings(&def["required"]), required, "{name}");
        }
        assert!(
            def["description"].as_str().is_some_and(|d| !d.is_empty()),
            "{name} is described"
        );
    }
}

#[test]
fn any_of_appears_only_over_values_inputs_and_expectations() {
    let defs = defs();
    let with_any_of: Vec<&str> = defs
        .iter()
        .filter(|(_, def)| def.get("anyOf").is_some())
        .map(|(name, _)| name.as_str())
        .collect();
    assert_eq!(with_any_of, ["Expectation", "Input", "Of", "Value"]);
    assert_eq!(VECTORS_JSON_SCHEMA.matches("\"anyOf\"").count(), 4);
    let number = json!({"type": "number"});
    let boolean = json!({"type": "boolean"});
    assert_eq!(defs["Value"]["anyOf"], json!([number, boolean]));
    assert_eq!(
        defs["Input"]["anyOf"],
        json!([number, boolean, {"type": "array", "items": {"$ref": "#/$defs/Step"}}])
    );
    assert_eq!(
        defs["Expectation"]["anyOf"],
        json!([
            {"$ref": "#/$defs/Window"},
            {"$ref": "#/$defs/ToleranceWindow"},
            {"$ref": "#/$defs/Instant"}
        ])
    );
    // An expected signal is a number or a list of steps: never a boolean.
    assert_eq!(
        defs["Of"]["anyOf"],
        json!([number, {"type": "array", "items": {"$ref": "#/$defs/OfStep"}}])
    );
    // Fourteen strings (the tag, the envelope, a mutant's path and description, a scenario's name
    // and description, the output of each window form, the names of each window form's `when`,
    // a diagnostic's block, code, instance path and message), none of them a value; and no null or integer type
    // anywhere.
    for (name, count) in [("string", 14), ("null", 0), ("integer", 0)] {
        let in_types = VECTORS_JSON_SCHEMA
            .matches(&format!("\"type\": \"{name}\""))
            .count();
        assert_eq!(in_types, count, "{name}");
    }
}

#[test]
fn the_two_map_shapes_are_inputs_and_params() {
    let schema = published();
    let defs = defs();
    let value_map = json!({"$ref": "#/$defs/Value"});
    for params in [
        &schema["properties"]["params"],
        &defs["Scenario"]["properties"]["params"],
    ] {
        assert_eq!(params["type"], "object");
        assert_eq!(params["additionalProperties"], value_map);
        assert!(params.get("properties").is_none());
    }
    let inputs = &defs["Scenario"]["properties"]["inputs"];
    assert_eq!(inputs["type"], "object");
    assert_eq!(
        inputs["additionalProperties"],
        json!({"$ref": "#/$defs/Input"})
    );
    assert_eq!(
        VECTORS_JSON_SCHEMA
            .matches("\"additionalProperties\": {")
            .count(),
        3
    );
    // Times, tolerances and expected values are plain numbers.
    for (def, key) in [
        ("Clock", "step_s"),
        ("Clock", "horizon_s"),
        ("Step", "t"),
        ("Window", "from_s"),
        ("Window", "to_s"),
        ("ToleranceWindow", "from_s"),
        ("ToleranceWindow", "to_s"),
        ("OfStep", "t"),
        ("OfStep", "value"),
        ("Within", "atolx"),
        ("Within", "rtoly"),
        ("Instant", "at_s"),
    ] {
        assert_eq!(
            defs[def]["properties"][key]["type"], "number",
            "{def}.{key}"
        );
    }
    assert_eq!(
        defs["Scenario"]["properties"]["expect"]["items"],
        json!({"$ref": "#/$defs/Expectation"})
    );
    assert_eq!(
        schema["properties"]["scenarios"]["items"],
        json!({"$ref": "#/$defs/Scenario"})
    );
}

#[test]
fn the_selectable_warning_codes_are_exactly_the_facade_contracts_codes() {
    let descriptor = oce_api::contract_descriptors()
        .iter()
        .find(|descriptor| descriptor.domain == oce_api::ContractDomain::Assertions)
        .expect("assertions contract");
    let assertions: Value = serde_json::from_str(descriptor.schema).expect("assertions JSON");
    assert_eq!(
        defs()["Diagnostic"]["properties"]["code"]["enum"],
        assertions["types"]["AssertEvent"]["code"]
    );
}
