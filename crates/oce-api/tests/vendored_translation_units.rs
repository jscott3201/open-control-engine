//! What reading the upstream unit spellings changes for the host, on the vendored modelica-json
//! translations that load (issue #631; design note `docs/design/unit-spellings.md`, decision 4).
//!
//! Seven G36 translations load. Relative to the unit-only reader, five gain point metadata;
//! four of those also change boundary identity. Overrides gains point fields alone.
//!
//! The rows are stated by hand from the documents. Each row below is a connector whose own node
//! carries a `qudt:hasUnit` in the vendored file (the three `conErr` members of `ReliefDamper`),
//! or whose connected cluster holds a node that does: the source of a root output that declares
//! a unit (`swi.y` drives `yRelDam`, declared `unit:UNITLESS`), and the inputs that source also
//! drives. A display unit does not propagate, so only the three declaring `ReliefDamper` rows
//! carry one. Root inputs now share declarations with their targets. TimeSuppression's
//! formerly ID-only units reach TSet and TZon, once each despite fan-out.
//!
//! The content ids are the engine's own output, pinned so that a change to what these documents
//! read as shows as a one-line diff. They are a determinism pin, not an oracle. They move with a
//! pin advance of the vendored tree, and with any change to the content-id encoding.

use std::collections::BTreeMap;
use std::path::PathBuf;

use oce_api::{Engine, PointDirection};

/// The class base every translation's `@id` shares.
const BASE: &str = "http://example.org#Buildings.Controls.OBC.ASHRAE.G36.";

/// One translation that loads: its path under the G36 directory, its class path under
/// [`BASE`], how many point rows it has, its rows that carry a unit as
/// `(connector, unit, display unit)`, and its content id.
struct Translation {
    file: &'static str,
    class: &'static str,
    rows: usize,
    with_unit: &'static [(&'static str, &'static str, Option<&'static str>)],
    content_id: &'static str,
}

const TRANSLATIONS: [Translation; 7] = [
    Translation {
        file: "AHUs/MultiZone/VAV/SetPoints/ReliefDamper.jsonld",
        class: "AHUs.MultiZone.VAV.SetPoints.ReliefDamper",
        rows: 13,
        with_unit: &[
            ("conErr.u2", "Pa", Some("Pa")),
            ("conErr.y", "Pa", Some("Pa")),
            ("conP.u_m", "Pa", None),
            // The root input: the row shows `conErr.u1`, the port it drives.
            ("dpBui", "Pa", Some("Pa")),
            ("dpBuiSetPoi.y", "Pa", None),
            ("swi.y", "1", None),
        ],
        content_id: "oce:canon1:f71a9e7c4cb771c00d95285459e240ff60922fd07fd823391d1e4db9d0dd0353",
    },
    Translation {
        file: "AHUs/MultiZone/VAV/SetPoints/ReliefFan.jsonld",
        class: "AHUs.MultiZone.VAV.SetPoints.ReliefFan",
        rows: 46,
        with_unit: &[
            ("div1.u1", "Pa", None),
            ("dpBui", "Pa", None),
            ("movMea.y", "Pa", None),
            ("pro1.y", "1", None),
        ],
        content_id: "oce:canon1:3a4f3fc59d855e44da3e77455a1c00e96ef8448a713a64f38e85d4e5e24647e8",
    },
    Translation {
        file: "AHUs/MultiZone/VAV/SetPoints/SupplySignals.jsonld",
        class: "AHUs.MultiZone.VAV.SetPoints.SupplySignals",
        rows: 24,
        with_unit: &[
            ("conSigCoo.u", "1", None),
            ("TAirSup", "K", None),
            ("TAirSupSet", "K", None),
            ("conSigCoo.y", "1", None),
            ("conSigHea.u", "1", None),
            ("conSigHea.y", "1", None),
            ("swi.y", "1", None),
        ],
        content_id: "oce:canon1:5d33d033f1211aca155ece5963b5eb75f6079b10feb3b7f47c6311775b9a0f7e",
    },
    Translation {
        file: "Generic/TimeSuppression.jsonld",
        class: "Generic.TimeSuppression",
        rows: 56,
        with_unit: &[("TSet", "K", None), ("TZon", "K", None)],
        content_id: "oce:canon1:ba1adf7d2874549b791fb3d0b37c960778d40748fa5ea5b9e8b801919ba3148f",
    },
    Translation {
        file: "TerminalUnits/Reheat/Subsequences/Overrides.jsonld",
        class: "TerminalUnits.Reheat.Subsequences.Overrides",
        rows: 26,
        with_unit: &[
            ("pro.y", "1", None),
            ("swi1.y", "1", None),
            ("uDam", "1", None),
            ("uVal", "1", None),
        ],
        content_id: "oce:canon1:d60aa8aa0bd97ddd407592aad67efbb7677a5521e82ccdb87bf0af016c86e104",
    },
    Translation {
        file: "ThermalZones/ControlLoops.jsonld",
        class: "ThermalZones.ControlLoops",
        rows: 37,
        with_unit: &[
            ("cooConSig.y", "1", None),
            ("heaConSig.y", "1", None),
            ("TCooSet", "K", None),
            ("THeaSet", "K", None),
            ("TZon", "K", None),
        ],
        content_id: "oce:canon1:ad949aef21e0ecd71039f8502ba46ecd75b61cbc465417eca10b23ec4256ba77",
    },
    // The seventh carries no unit in any spelling: nothing about it moved.
    Translation {
        file: "ThermalZones/ZoneStates.jsonld",
        class: "ThermalZones.ZoneStates",
        rows: 30,
        with_unit: &[],
        content_id: "oce:canon1:ee958621896550252916b21a9ff69090522c94058c8599a08c61b49eb8dbfa24",
    },
];

fn load(translation: &Translation) -> Engine {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../third_party/modelica-buildings-cdl/cxf/Buildings/Controls/OBC/ASHRAE/G36")
        .join(translation.file);
    let bytes = std::fs::read(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
    let mut engine = Engine::new();
    let (report, _) = engine
        .load_cxf(&bytes)
        .unwrap_or_else(|error| panic!("{} must load: {error}", translation.file));
    assert_eq!(
        report.warnings,
        Vec::new(),
        "{} newly warns",
        translation.file
    );
    engine
}

#[test]
fn effective_units_and_display_units_match_the_declared_signals() {
    let mut units: BTreeMap<&str, usize> = BTreeMap::new();
    let mut display_units: BTreeMap<&str, usize> = BTreeMap::new();
    let mut documents_with_a_unit = 0;
    for translation in &TRANSLATIONS {
        let engine = load(translation);
        let mut rows = engine.io().to_vec();
        rows.sort_by(|a, b| a.path.cmp(&b.path));
        assert_eq!(rows.len(), translation.rows, "{}", translation.file);
        let found: Vec<(String, String, Option<String>)> = rows
            .iter()
            .filter(|row| row.unit.is_some() || row.display_unit.is_some())
            .map(|row| {
                (
                    row.path.clone(),
                    row.unit.clone().expect("no row has a display unit alone"),
                    row.display_unit.clone(),
                )
            })
            .collect();
        let mut expected: Vec<(String, String, Option<String>)> = translation
            .with_unit
            .iter()
            .map(|(connector, unit, display)| {
                (
                    format!("{BASE}{}.{connector}", translation.class),
                    (*unit).to_owned(),
                    display.map(str::to_owned),
                )
            })
            .collect();
        expected.sort();
        assert_eq!(found, expected, "{}", translation.file);
        documents_with_a_unit += usize::from(!translation.with_unit.is_empty());
        for (_, unit, display) in translation.with_unit {
            *units.entry(unit).or_default() += 1;
            if let Some(display) = display {
                *display_units.entry(display).or_default() += 1;
            }
        }
    }
    assert_eq!(documents_with_a_unit, 6);
    assert_eq!(units, BTreeMap::from([("1", 13), ("Pa", 8), ("K", 7)]));
    assert_eq!(display_units, BTreeMap::from([("Pa", 3)]));
}

#[test]
fn only_the_declared_pressure_and_temperature_signals_carry_quantities() {
    use PointDirection::{In, Out};
    let pressure = "http://qudt.org/vocab/quantitykind#Pressure";
    let temperature = "http://qudt.org/vocab/quantitykind#ThermodynamicTemperature";
    let mut expected = BTreeMap::new();
    for (class, paths, kind) in [
        (
            "AHUs.MultiZone.VAV.SetPoints.ReliefFan",
            &[("dpBui", In), ("movMea.y", Out), ("div1.u1", In)][..],
            pressure,
        ),
        (
            "AHUs.MultiZone.VAV.SetPoints.SupplySignals",
            &[("TAirSup", In), ("TAirSupSet", In)][..],
            temperature,
        ),
        (
            "Generic.TimeSuppression",
            &[("TSet", In), ("TZon", In)][..],
            temperature,
        ),
        (
            "ThermalZones.ControlLoops",
            &[("TCooSet", In), ("THeaSet", In), ("TZon", In)][..],
            temperature,
        ),
    ] {
        for &(path, direction) in paths {
            expected.insert(format!("{BASE}{class}.{path}"), (direction, kind));
        }
    }
    for translation in &TRANSLATIONS {
        for row in load(translation).io().to_vec() {
            assert_eq!(
                row.quantity.as_deref().map(|kind| (row.direction, kind)),
                expected.remove(&row.path),
                "{}",
                row.path
            );
        }
    }
    assert!(expected.is_empty(), "{expected:?}");
}

#[test]
fn each_loading_translation_has_its_pinned_content_id() {
    for translation in &TRANSLATIONS {
        assert_eq!(
            load(translation).content_id().expect("content id").as_str(),
            translation.content_id,
            "{}",
            translation.file
        );
    }
}

#[test]
fn a_translation_exports_its_units_in_the_s231_spelling_and_reimports_to_the_same_content() {
    // Decision 3: the exporter writes bare strings under `S231:unit` and `S231:displayUnit`.
    // Before, these exports carried no unit at all.
    let mut complete = Vec::new();
    for translation in TRANSLATIONS
        .iter()
        .filter(|translation| !translation.with_unit.is_empty())
    {
        let engine = load(translation);
        let export = match engine.export_cxf() {
            Ok(report) => report,
            Err(error) => {
                assert_eq!(
                    error.diagnostics()[0].code,
                    oce_diag::DiagCode::IoIdentityLoss
                );
                continue;
            }
        };
        let text = std::str::from_utf8(&export.bytes).expect("UTF-8");
        for absent in [
            "qudt:hasUnit",
            "hasDisplayUnit",
            "unit:",
            "hasQuantityKind",
            "qudt.org/vocab/unit",
        ] {
            assert!(
                !text.contains(absent),
                "{} exports `{absent}`",
                translation.file
            );
        }
        // Where the export is the whole model it carries the units, and re-import reads the
        // same strings. A partial export omits the blocks the exporter defers, with a warning
        // for each; that is the exporter's subset, unchanged, and what it omits may be every
        // block that carried a unit.
        if export.complete().is_ok() {
            complete.push(translation.class);
            assert!(text.contains("\"S231:unit\":"), "{}", translation.file);
            let mut again = Engine::new();
            again
                .load_cxf(&export.bytes)
                .unwrap_or_else(|error| panic!("{} re-imports: {error}", translation.file));
            assert_eq!(
                again.content_id().expect("content id"),
                engine.content_id().expect("content id"),
                "{}",
                translation.file
            );
            assert_eq!(
                again.io().to_vec(),
                engine.io().to_vec(),
                "{}",
                translation.file
            );
            assert_eq!(
                again.export_cxf().unwrap().bytes,
                export.bytes,
                "{}",
                translation.file
            );
        }
    }
    // TimeSuppression now has unit-bearing points and joins the complete-export cases.
    assert_eq!(
        complete,
        [
            "Generic.TimeSuppression",
            "TerminalUnits.Reheat.Subsequences.Overrides"
        ]
    );
}
