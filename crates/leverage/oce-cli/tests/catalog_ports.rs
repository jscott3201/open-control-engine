//! The ports that `oce catalog` shows of a class that does not resolve, over every class: they are
//! shown only where no value can change them (issue #534, choice 4 of the planning project's
//! decision). A new class is held to it the day it enters the catalog.
//!
//! No test can try every value, so two sources that share no code are asked. The class's CDL
//! declaration (the block vocabulary, generated from the vendored upstream document) says which
//! connectors are arrays: a scalar connector is one port whatever the values are. The engine then
//! resolves the class at many values of every parameter. What is left open is a scalar connector that
//! the engine would add or drop at a value that the sweep does not try.

mod support;

use std::collections::BTreeSet;

use oce_api::{
    CatalogDefault, CatalogPortKind, ClassMetadata, ClassParameter, ClassPort, Value, ValueType,
    class_metadata, class_ports, enumeration_by_id,
};
use oce_vocab::{Side, class_vocab};
use serde_json::Value as Json;
use support::oce;

/// A port as name and kind.
type Port = (String, &'static str);

fn listed(side: &Json) -> Vec<Port> {
    let port = |port: &Json| {
        let kind = match port["kind"].as_str().expect("a kind") {
            "Real" => "Real",
            "Integer" => "Integer",
            "Boolean" => "Boolean",
            other => panic!("unknown kind {other}"),
        };
        (port["name"].as_str().expect("a name").to_owned(), kind)
    };
    side.as_array().expect("ports").iter().map(port).collect()
}

fn resolved(side: &[ClassPort]) -> Vec<Port> {
    let port = |port: &ClassPort| {
        let kind = match port.kind {
            CatalogPortKind::Real => "Real",
            CatalogPortKind::Integer => "Integer",
            CatalogPortKind::Boolean => "Boolean",
        };
        (port.name.clone(), kind)
    };
    side.iter().map(port).collect()
}

/// The values the sweep tries for a parameter: some a class refuses, and enough it takes.
fn values(parameter: &ClassParameter) -> Vec<Value> {
    match parameter.value_type {
        ValueType::Real => [-1.0, 0.0, 0.25, 1.0, 2.0, 3.0, 60.0, 1e6]
            .map(Value::Real)
            .to_vec(),
        ValueType::Integer => [-1, 0, 1, 2, 3, 7, 64].map(Value::Integer).to_vec(),
        ValueType::Boolean => vec![Value::Boolean(false), Value::Boolean(true)],
        ValueType::String => ["", "x", "yy"].map(|v| Value::String(v.into())).to_vec(),
        ValueType::Enum(class) => {
            let members = enumeration_by_id(class).expect("a type").members.len();
            (1..=u32::try_from(members).expect("few members"))
                .map(|ordinal| Value::Enum { class, ordinal })
                .collect()
        }
    }
}

/// Every table that gives each required parameter one of its [`values`].
fn required_tables(meta: &'static ClassMetadata) -> Vec<Vec<(&'static str, Value)>> {
    let mut tables = vec![Vec::new()];
    for parameter in &meta.parameters {
        if parameter.default != CatalogDefault::Required {
            continue;
        }
        tables = tables
            .iter()
            .flat_map(|table: &Vec<(&'static str, Value)>| {
                values(parameter).into_iter().map(|value| {
                    let mut table = table.clone();
                    table.push((parameter.name, value));
                    table
                })
            })
            .collect();
    }
    tables
}

/// Hold `shown` to the engine at every value of the sweep.
fn sweep(meta: &'static ClassMetadata, shown: &(Vec<Port>, Vec<Port>)) -> usize {
    let path = meta.class_path;
    let holds = |table: &[(&str, Value)]| {
        let Ok(ports) = class_ports(path, table) else {
            return false;
        };
        let found = (resolved(&ports.inputs), resolved(&ports.outputs));
        assert_eq!(&found, shown, "{path} at {table:?}");
        true
    };
    let taken: Vec<_> = required_tables(meta)
        .into_iter()
        .filter(|table| holds(table))
        .collect();
    // The sweep means something only if each required parameter took at least two values.
    for parameter in &meta.parameters {
        if parameter.default == CatalogDefault::Required {
            let distinct: BTreeSet<String> = taken
                .iter()
                .flatten()
                .filter(|(name, _)| *name == parameter.name)
                .map(|(_, value)| format!("{value:?}"))
                .collect();
            assert!(
                distinct.len() >= 2,
                "{path}.{}: {distinct:?}",
                parameter.name
            );
        }
    }
    // The ports are also shown when an optional value is given beside a missing one.
    let mut count = taken.len();
    for parameter in &meta.parameters {
        if parameter.default != CatalogDefault::Required {
            for value in values(parameter) {
                let mut table = taken[taken.len() / 2].clone();
                table.push((parameter.name, value));
                count += usize::from(holds(&table));
            }
        }
    }
    count
}

#[test]
fn ports_are_shown_without_resolving_only_where_no_value_can_change_them() {
    let report = oce(&["catalog", "--json"], b"").report();
    let classes = report["classes"].as_array().expect("classes");
    assert_eq!(classes.len(), class_metadata().len());
    let (mut shown, mut unknown, mut tables) = (0, 0, 0);
    for (class, meta) in classes.iter().zip(class_metadata()) {
        let path = meta.class_path;
        assert_eq!(class["class_path"], path);
        if class_ports(path, &[]).is_ok() {
            continue;
        }
        let vocab = class_vocab(path).unwrap_or_else(|| panic!("{path} has a declaration"));
        let varies = vocab.connectors.iter().any(|connector| connector.dims > 0);
        for side in ["inputs", "outputs"] {
            assert_eq!(class[side].is_null(), varies, "{path} {side}");
        }
        if varies {
            unknown += 1;
            continue;
        }
        shown += 1;
        let ports = (listed(&class["inputs"]), listed(&class["outputs"]));
        // Each declared connector is one of the ports, and there is no other.
        for (side, ports) in [(Side::Input, &ports.0), (Side::Output, &ports.1)] {
            let declared: BTreeSet<&str> = vocab
                .connectors
                .iter()
                .filter(|connector| connector.side == side)
                .map(|connector| connector.name)
                .collect();
            let names: BTreeSet<&str> = ports.iter().map(|(name, _)| name.as_str()).collect();
            assert_eq!(names, declared, "{path} {side:?}");
            assert_eq!(names.len(), ports.len(), "{path} {side:?}");
        }
        tables += sweep(meta, &ports);
    }
    assert_eq!((shown, unknown), (31, 8));
    assert!(tables > 31 * 3, "only {tables} tables resolved");
}
