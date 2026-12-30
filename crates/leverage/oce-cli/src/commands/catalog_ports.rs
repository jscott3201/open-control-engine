//! The ports `oce catalog` shows of a class, and the values it still needs before they resolve
//! (issue #534).
//!
//! `oce_api::class_ports` resolves a class at a parameter table and refuses one that leaves out a
//! required value. Most classes with a required parameter have the same ports at every table, which the
//! catalog lists, so their ports are shown all the same. The ports of the others depend on the values
//! (`nin`, the columns of a table): they stay unknown until the values are given.

use oce_api::{
    CatalogDefault, CatalogPort, CatalogPortKind, CatalogPortNaming, ClassMetadata, ClassParameter,
    ClassPort, ClassPorts, Value, catalog,
};

use super::catalog_params::names_element;

/// One port as the report and the text listing show it.
pub(super) struct PortRow<'a> {
    pub(super) name: &'a str,
    pub(super) kind: CatalogPortKind,
}

/// The ports of a class, in port order.
pub(super) struct PortRows<'a> {
    pub(super) inputs: Vec<PortRow<'a>>,
    pub(super) outputs: Vec<PortRow<'a>>,
}

impl<'a> PortRows<'a> {
    /// The ports resolved at a parameter table.
    pub(super) fn resolved(ports: &'a ClassPorts) -> Self {
        let rows = |side: &'a [ClassPort]| {
            side.iter()
                .map(|port| PortRow {
                    name: &port.name,
                    kind: port.kind,
                })
                .collect()
        };
        Self {
            inputs: rows(&ports.inputs),
            outputs: rows(&ports.outputs),
        }
    }
}

/// The ports of a class whose ports are the same at every parameter table; `None` for a class whose
/// ports depend on a value, and for a class the catalog does not have.
pub(super) fn fixed_ports(class_path: &str) -> Option<PortRows<'static>> {
    let entry = catalog()
        .iter()
        .find(|entry| entry.class_path == class_path)
        .filter(|entry| entry.naming == CatalogPortNaming::Named && !entry.width_driven)?;
    let rows = |side: &'static [CatalogPort]| {
        side.iter()
            .map(|port| {
                Some(PortRow {
                    name: port.name?,
                    kind: port.kind,
                })
            })
            .collect::<Option<Vec<_>>>()
    };
    Some(PortRows {
        inputs: rows(&entry.inputs)?,
        outputs: rows(&entry.outputs)?,
    })
}

/// The required parameters of the class that `table` gives no value, in declaration order. One
/// element given is enough for an array: which others it needs is for the class rules to say.
pub(super) fn missing_values<'a>(
    meta: &'a ClassMetadata,
    table: &[(String, Value)],
) -> Vec<&'a ClassParameter> {
    meta.parameters
        .iter()
        .filter(|parameter| parameter.default == CatalogDefault::Required)
        .filter(|parameter| {
            !table
                .iter()
                .any(|(name, _)| names_element(parameter.name, name))
        })
        .collect()
}
