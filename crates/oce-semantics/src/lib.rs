#![forbid(unsafe_code)]
//! `oce-semantics` — effective-metadata resolution for the Open Control Engine
//! (`05-semantics-and-point-graph.md`).
//!
//! Connector classifications and attributes are independent of requests on root declarations.

pub mod engineering;
pub mod records;
use std::sync::Arc;

use oce_diag::Diagnostic;
#[cfg(test)]
use oce_model::ValueType;
use oce_model::{Attrs, ConnectorId, Dir, ModelGraph};

pub use oce_model::resolved_model::PointType;
use oce_model::resolved_model::PointValueType;

/// A stable resolver key for one connector's effective metadata.
///
/// CXF-loaded connectors use their source IRI; hand-built/no-IRI connectors use their dense
/// [`ConnectorId`] as a deterministic fallback inside this side table. The store projection maps
/// the same rule onto its `DomainKey` string space.
///
/// ```compile_fail,E0004
/// use oce_semantics::PointKey::{self, *};
/// fn inspect(value: PointKey) {
///     match value {
///         Iri(..) | Connector(..) => (),
///     }
/// }
/// ```
///
/// ```
/// use oce_semantics::PointKey::{self, *};
/// fn inspect(value: PointKey) {
///     match value {
///         Iri(..) | Connector(..) => (),
///         _ => (),
///     }
/// }
/// ```
#[non_exhaustive]
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum PointKey {
    // Adding a variant: add it to the `compile_fail` pin above and its compiling counterpart.
    /// Source connector IRI.
    Iri(Arc<str>),
    /// In-memory connector id fallback for models with no source IRI.
    Connector(ConnectorId),
}

impl PointKey {
    /// Build the resolver key for a connector identity pair.
    #[must_use]
    pub fn from_connector(iri: Option<&Arc<str>>, id: ConnectorId) -> Self {
        iri.cloned().map(Self::Iri).unwrap_or(Self::Connector(id))
    }
}

/// Trend interval resolved from CDL semantic metadata. `OnChange` is the `interval=0` COV
/// Effective non-computational metadata for one store-visible point.
///
/// ```compile_fail,E0639
/// use oce_semantics::EffectivePoint;
/// fn rebuild(row: EffectivePoint) { let _ = EffectivePoint { ..row }; }
/// ```
///
/// ```
/// use oce_semantics::EffectivePoint;
/// fn inspect(row: EffectivePoint) { let EffectivePoint { .. } = row; }
/// ```
#[non_exhaustive]
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct EffectivePoint {
    /// Stable metadata key.
    pub key: PointKey,
    /// The connector this metadata describes.
    pub connector_id: ConnectorId,
    /// Native signal class by direction.
    pub point_type: PointType,
    /// Physical quantity, if declared.
    pub quantity: Option<Arc<str>>,
    /// Computation unit, if declared.
    pub unit: Option<Arc<str>>,
    /// Presentation-only display unit, if declared.
    pub display_unit: Option<Arc<str>>,
    /// Human-readable description.
    pub description: Option<Arc<str>>,
}

/// The thin, data-only result of semantic resolution.
///
/// ```compile_fail,E0639
/// use oce_semantics::ResolvedSemantics;
/// fn rebuild(row: ResolvedSemantics) { let _ = ResolvedSemantics { ..row }; }
/// ```
///
/// ```
/// use oce_semantics::ResolvedSemantics;
/// fn inspect(row: ResolvedSemantics) { let ResolvedSemantics { .. } = row; }
/// ```
#[must_use = "the result can hold warnings about the points: read `diagnostics`"]
#[non_exhaustive]
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct ResolvedSemantics {
    /// Effective metadata in connector arena order.
    pub points: Vec<EffectivePoint>,
    /// Should-level diagnostics emitted during resolution. Empty until raw CDL annotation parsing is
    /// wired into `oce-model`.
    pub diagnostics: Vec<Diagnostic>,
}

/// A semantics-resolution error (typed; never a panic).
#[derive(Clone, Debug, thiserror::Error)]
#[non_exhaustive]
pub enum SemanticsError {
    /// A vendor annotation was malformed.
    #[error("annotation parse error: {detail}")]
    #[non_exhaustive]
    Annotation {
        /// What is malformed.
        detail: String,
    },
}

/// Resolve a model's vendor annotations into effective per-point metadata (resolved once at
/// ingest; never resolved on read — Integration Brief §1.3).
///
/// This M3 resolver is intentionally thin and data-only: `oce-model` currently carries typed
/// connector attributes but not raw `__cdl(...)` annotation blobs, so it derives only the effective
/// metadata available from connector attrs, direction, signal type, and defaults. String connectors
/// are metadata-only and are not returned as points.
///
/// # Errors
/// Returns [`SemanticsError`] if an annotation is malformed.
pub fn resolve(model: &ModelGraph) -> Result<ResolvedSemantics, SemanticsError> {
    let mut points = Vec::with_capacity(model.connectors.len());
    for connector in &model.connectors {
        let Some(signal) = PointValueType::signal(connector.value_type) else {
            continue;
        };
        let (quantity, unit, display_unit) = match &connector.attrs {
            Attrs::Real(attrs) => (
                attrs.quantity.clone(),
                attrs.unit.clone(),
                attrs.display_unit.clone(),
            ),
            Attrs::Integer(_) | Attrs::Boolean(_) | Attrs::String(_) | Attrs::Enum(_) => {
                (None, None, None)
            }
        };
        points.push(EffectivePoint {
            key: PointKey::from_connector(connector.iri.as_ref(), connector.id),
            connector_id: connector.id,
            point_type: signal_class(connector.dir, signal),
            quantity,
            unit,
            display_unit,
            description: None,
        });
    }
    Ok(ResolvedSemantics {
        points,
        diagnostics: Vec::new(),
    })
}

/// Classify a native signal independently of physical deployment.
#[must_use]
pub fn signal_class(dir: Dir, value_type: PointValueType) -> PointType {
    match (dir, value_type) {
        (Dir::In, PointValueType::Bool) => PointType::Di,
        (Dir::Out, PointValueType::Bool) => PointType::Do,
        (Dir::In, PointValueType::Enum(_)) => PointType::Ei,
        (Dir::Out, PointValueType::Enum(_)) => PointType::Eo,
        (Dir::In, PointValueType::Real | PointValueType::Int) => PointType::Ai,
        (Dir::Out, PointValueType::Real | PointValueType::Int) => PointType::Ao,
    }
}

#[cfg(test)]
mod tests {
    //! Resolver side-table tests.

    use super::*;
    use oce_model::{
        BlockId, BlockInstance, Connector, EnumClassId, NoAttrs, ParamTable, RealAttrs, Value,
    };

    const EFFECTIVE_METADATA_GOLDEN: &str =
        include_str!("tests/fixtures/golden/effective_metadata.txt");

    /// Recorded before the field got its name (issue #1387).
    #[test]
    fn an_annotation_error_keeps_its_text_and_has_no_cause() {
        let error = SemanticsError::Annotation {
            detail: "missing `]`".to_owned(),
        };
        assert_eq!(error.to_string(), "annotation parse error: missing `]`");
        assert!(std::error::Error::source(&error).is_none());
    }

    #[test]
    fn resolve_derives_effective_metadata_without_mutating_model() {
        let model = representative_model();
        let before = render_model(&model);

        let resolved = resolve(&model).expect("metadata resolves");

        assert_eq!(render_model(&model), before, "resolve must be data-only");
        assert_eq!(
            render_effective_metadata(&resolved),
            EFFECTIVE_METADATA_GOLDEN
        );
        assert!(resolved.diagnostics.is_empty());
    }

    fn representative_model() -> ModelGraph {
        let block = BlockId(0);
        let real_attrs = RealAttrs {
            quantity: Some(Arc::from("ThermodynamicTemperature")),
            unit: Some(Arc::from("K")),
            display_unit: Some(Arc::from("degC")),
            min: Some(250.0),
            max: Some(330.0),
            nominal: Some(293.15),
            unbounded: Some(false),
        };
        let connectors = vec![
            Connector::new(ConnectorId(0), block, Dir::In, ValueType::Real, 0)
                .with_attrs(Attrs::Real(real_attrs))
                .expect("real attrs match")
                .with_iri("iri:zone_temp"),
            Connector::new(ConnectorId(1), block, Dir::In, ValueType::Integer, 1)
                .with_attrs(Attrs::Integer(Default::default()))
                .expect("integer attrs match"),
            Connector::new(ConnectorId(2), block, Dir::Out, ValueType::Boolean, 2)
                .with_attrs(Attrs::Boolean(NoAttrs))
                .expect("boolean attrs match")
                .with_iri("iri:enabled"),
            Connector::new(ConnectorId(3), block, Dir::Out, ValueType::String, 3)
                .with_attrs(Attrs::String(NoAttrs))
                .expect("string attrs match")
                .with_iri("iri:label"),
            Connector::new(
                ConnectorId(4),
                block,
                Dir::Out,
                ValueType::Enum(EnumClassId(7)),
                4,
            )
            .with_attrs(Attrs::Enum(NoAttrs))
            .expect("enum attrs match")
            .with_iri("iri:mode_ordinal"),
        ];
        ModelGraph {
            interface: None,
            signals: Vec::new(),
            blocks: vec![BlockInstance {
                id: block,
                class_iri: Arc::from("CDL.Test.Semantics"),
                inputs: vec![ConnectorId(0), ConnectorId(1)],
                outputs: vec![ConnectorId(2), ConnectorId(3), ConnectorId(4)],
                params: ParamTable {
                    values: vec![(Arc::from("k"), Value::Real(1.0))],
                },
                decl_order: 0,
                instance_iri: Some(Arc::from("iri:block")),
            }],
            connectors,
            connections: Vec::new(),
            external_inputs: vec![ConnectorId(0), ConnectorId(1)],
            boundary_inputs: vec![],
            boundary_outputs: vec![],
        }
    }

    fn render_effective_metadata(resolved: &ResolvedSemantics) -> String {
        let mut out = String::new();
        out.push_str("diagnostics=");
        out.push_str(&resolved.diagnostics.len().to_string());
        out.push('\n');
        for point in &resolved.points {
            out.push_str(&format!(
                "connector={} key={} type={:?} quantity={:?} unit={:?} display_unit={:?} description={:?}\n",
                point.connector_id.0,
                render_key(&point.key),
                point.point_type,
                point.quantity.as_deref(),
                point.unit.as_deref(),
                point.display_unit.as_deref(),
                point.description.as_deref()
            ));
        }
        out
    }

    fn render_key(key: &PointKey) -> String {
        match key {
            PointKey::Iri(iri) => iri.to_string(),
            PointKey::Connector(id) => format!("conn#{}", id.0),
        }
    }

    fn render_model(model: &ModelGraph) -> String {
        let mut out = String::new();
        for block in &model.blocks {
            out.push_str(&format!(
                "block={} class={} iri={:?}\n",
                block.id.0,
                block.class_iri,
                block.instance_iri.as_deref()
            ));
        }
        for connector in &model.connectors {
            out.push_str(&format!(
                "connector={} block={} dir={:?} type={:?} decl={} iri={:?} attrs={:?}\n",
                connector.id.0,
                connector.block.0,
                connector.dir,
                connector.value_type,
                connector.decl_order,
                connector.iri.as_deref(),
                connector.attrs
            ));
        }
        out
    }
}
