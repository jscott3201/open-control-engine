//! Dictionary excerpts from library ebeca1a8, points/ahu.points.json. Exercise
//! the producer mapping without shipping a rule or resolving a vocabulary.
use oce_api::{
    Engine,
    semantic::{Claim, PROPERTY},
};
use serde_json::{Value, json};

const AGGREGATE: &str = r#"{"name":"Max_Zone_Damper_Position","label":"zone_dmpr_pos_max","class":"https://w3id.org/open-control/brick#Max_Zone_Damper_Position","equipment":"https://brickschema.org/schema/Brick#Air_Handling_Unit","sourceUnit":"%","unit":"http://qudt.org/vocab/unit/PERCENT","derivation":{"function":"https://w3id.org/open-control/brick#MaximumValue","inputs":["https://brickschema.org/schema/Brick#Damper_Position_Sensor"]},"provisional":true}"#;
const LOCAL_DAY: &str = r#"{"name":"SoftwareSignal__local_day","label":"local_day","class":"https://w3id.org/open-control/brick#SoftwareSignal","provisional":true,"role":{"name":"local_day","binds":"AHU-0023, AHU-0024: Pair the site's civil day with the sample gate for this instance's supply temperature or static pressure setpoint respectively."},"derivation":{"inputs":[],"computation":"Host calendar input for daily AHU reset diagnostics. Use consecutive local dates in one configured time zone; a 23 or 25 hour day advances the ordinal once. Do not use elapsed UTC days, a day-of-month, or an hourly pulse."}}"#;
const SAMPLE: &str = r#"{"name":"SoftwareSignal__sample_ok","label":"sample_ok","provisional":true,"role":{"name":"sample_ok","binds":"AHU-0023, AHU-0024: Pair the site's civil day with the sample gate for this instance's supply temperature or static pressure setpoint respectively."},"derivation":{"inputs":["https://brickschema.org/schema/Brick#Supply_Air_Temperature_Setpoint","https://brickschema.org/schema/Brick#Supply_Air_Static_Pressure_Setpoint","https://brickschema.org/schema/Brick#Fan_On_Off_Status","https://brickschema.org/schema/Brick#Speed_Sensor"],"computation":"Instance-specific host quality and fan gate: one fresh valid setpoint observation in the slot and independent fan proof, or measured speed above 20% only if no proof is installed. An off fan, bad or stale evidence, or a missing observation makes this false; keep clocking the date. This is not a physical point."}}"#;

#[test]
fn library_obligations_remain_provisional_without_injecting_a_calculation_unit() {
    let mut engine = Engine::new();
    let mut editions = Vec::new();
    for (sequence, name, kind, payload) in [
        ("ahu_0031", "Max_Zone_Damper_Position", "Real", AGGREGATE),
        (
            "ahu_0023",
            "SoftwareSignal__local_day",
            "Integer",
            LOCAL_DAY,
        ),
        ("ahu_0024", "SoftwareSignal__sample_ok", "Boolean", SAMPLE),
    ] {
        let root = format!("urn:open-control-library:bundle:{sequence}");
        let id = format!("{root}.{name}");
        let mut doc: Value = serde_json::from_str(include_str!(
            "../../oce-cxf/tests/fixtures/declared_output_attrs.jsonld"
        ))
        .unwrap();
        let source = doc
            .to_string()
            .replace("http://example.org#DeclaredOutputAttrs", &root)
            .replace(".uPass", &format!(".{name}"));
        doc = serde_json::from_str(&source).unwrap();
        for n in doc["@graph"].as_array_mut().unwrap() {
            if n["@id"] == id {
                n["@type"] = json!(format!("S231:{kind}Input"));
                n["S231:isOfDataType"] = json!({"@id":format!("S231:{kind}")});
                n[PROPERTY]=json!(json!([{"language":"OCE-Point","version":"1","format":"application/json","payload":payload}]).to_string());
            } else if n["@id"] == format!("{root}.yPass") {
                *n = json!({"@id":format!("{root}.yPass"),"@type":format!("S231:{kind}Output"),"S231:isOfDataType":{"@id":format!("S231:{kind}")}});
            }
        }
        let (_, loaded) = engine.load_cxf(&serde_json::to_vec(&doc).unwrap()).unwrap();
        let interface = loaded.interface.unwrap();
        assert_eq!(&*interface.root, root);
        let d = &interface.declarations[0];
        assert_eq!(&*d.iri, id);
        assert_eq!(d.records[0].payload, payload);
        assert!(
            d.projection
                .values()
                .all(|e| e.effective.is_none() && e.sources[0].provisional == Some(true))
        );
        let derivation = &d.projection["derivation"].sources[0].claim;
        if kind == "Real" {
            assert_eq!(
                derivation,
                &Claim::Function(
                    "https://w3id.org/open-control/brick#MaximumValue".into(),
                    vec!["https://brickschema.org/schema/Brick#Damper_Position_Sensor".into()]
                )
            );
        } else {
            assert!(
                matches!(derivation,Claim::Computation(_,inputs) if inputs.len()==if kind=="Integer"{0}else{4})
            );
            assert!(
                matches!(&d.projection["selector"].sources[0].claim,Claim::Role(role,binds) if name.ends_with(role)&&binds.contains("sample gate"))
            );
        }
        let bytes = engine.export_cxf().unwrap().bytes;
        let output: Value = serde_json::from_slice(&bytes).unwrap();
        let subject = output["@graph"]
            .as_array()
            .unwrap()
            .iter()
            .find(|n| n["@id"] == id)
            .unwrap();
        assert!(subject.get("S231:unit").is_none());
        let _ = engine.load_cxf(&bytes).unwrap();
        assert_eq!(engine.export_cxf().unwrap().bytes, bytes);
        editions.push(interface);
    }
    assert_eq!(editions[0].declarations[0].records[0].payload, AGGREGATE);
    assert!(oce_api::catalog().iter().all(|c| {
        c.semantic_records().is_empty()
            && c.inputs
                .iter()
                .chain(&c.outputs)
                .all(|p| p.semantic_records().is_empty())
    }));
}
