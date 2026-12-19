//! Public CXF admission: claim source indices and record ordinals are distinct.
use super::*;

const CLASS: &str = "https://brickschema.org/schema/Brick#Damper_Position_Sensor";
const OTHER: &str = "urn:review:other";

fn opaque() -> J {
    json!({"language":"V","version":"1","format":"application/json",
        "payload":json!({"class":CLASS,"provisional":false}).to_string()})
}
fn point(payload: J) -> J {
    json!({"language":"OCE-Point","version":"1","format":"application/json",
        "payload":payload.to_string()})
}
fn refused(mut r: J, records: J) -> J {
    let mut g: J = serde_json::from_slice(G).unwrap();
    g["@graph"][5]["urn:oce:semantic-records"] = json!(records.to_string());
    let g = bytes(&g);
    r["cxf_sha256"] = json!(digest(&g));
    r["sources"][0][2] = r["cxf_sha256"].clone();
    // Neither missing Real requirements nor a wrong delivery should be
    // diagnosed before the semantic claims have cleared.
    r["host"]["uses"][0][8] = json!([]);
    r["host"]["domains"][0][2] = json!({"kind":"Boolean"});
    let first = bind(&bytes(&r), &g, I).unwrap();
    assert!(!first.eligible());
    r["triples"].as_array_mut().unwrap().reverse();
    r["sources"].as_array_mut().unwrap().reverse();
    let reversed = bind(&bytes(&r), &g, I).unwrap();
    assert_eq!(encode(&first).unwrap(), encode(&reversed).unwrap());
    let row = &json!(first)["rows"][0];
    assert_eq!(row["input"], "urn:gain.u");
    assert_eq!(row["decision"], "insufficient");
    assert_eq!(row["selected"], J::Null);
    assert_eq!(row["sources"], json!(["c", "g"]));
    row.clone()
}
fn claims(class: J) -> J {
    json!([
        class,
        ["equipment", null, null, []],
        ["selector", null, null, []],
        ["sourceUnit", null, null, []],
        ["unit", null, null, []],
        ["derivation", null, null, []]
    ])
}

#[test]
fn tentative_flags_keep_exact_leads_and_original_ordinals() {
    let mut r = request();
    r["host"]["uses"][0][5] = json!(["class"]);
    let mut other = r["triples"][1].clone();
    other[0] = json!("ty");
    other[1] = json!("urn:y");
    other[3] = json!(OTHER);
    r["triples"].as_array_mut().unwrap().push(other);
    let provisional = point(json!({"class":CLASS,"provisional":true}));
    let unspecified = point(json!({"class":OTHER}));
    let x = json!([0,1,true,{"kind":"text","value":CLASS}]);
    let y = json!([0,1,null,{"kind":"text","value":OTHER}]);
    let later = json!([1,3,null,{"kind":"text","value":OTHER}]);
    for (records, origins, leads, reasons, facts) in [
        (
            json!([opaque(), provisional]),
            json!([x]),
            json!(["urn:x"]),
            json!([["provisional", null]]),
            json!(["D", "domain", "dx", "td", "tx", "u"]),
        ),
        (
            json!([opaque(), unspecified]),
            json!([y]),
            json!(["urn:y"]),
            json!([["unspecified", null]]),
            json!(["D", "td", "ty", "u"]),
        ),
        (
            json!([opaque(), provisional, opaque(), unspecified]),
            json!([x, later]),
            json!(["urn:x", "urn:y"]),
            json!([["provisional", null], ["unspecified", null]]),
            json!(["D", "domain", "dx", "td", "tx", "ty", "u"]),
        ),
    ] {
        let row = refused(r.clone(), records);
        assert_eq!(row["claims"], claims(json!(["class", null, null, origins])));
        assert_eq!(row["leads"], leads);
        assert_eq!(row["candidates"], json!([]));
        assert_eq!(row["reasons"], reasons);
        assert_eq!(row["facts"], facts);
    }
}

#[test]
fn opaque_payloads_cannot_confirm_a_mapping_or_discover_hits() {
    for proposed in [false, true] {
        let mut r = request();
        if proposed {
            r["proposals"] = json!([["urn:gain.u", ["urn:x"]]]);
        }
        let row = refused(r, json!([opaque()]));
        assert_eq!(row["claims"], claims(json!(["class", null, null, []])));
        assert_eq!(row["reasons"], json!([["no-confirmed-mapping", null]]));
        assert_eq!(row["candidates"], json!([]));
        assert_eq!(
            row["leads"],
            if proposed {
                json!(["urn:x"])
            } else {
                json!([])
            }
        );
        assert_eq!(
            row["facts"],
            if proposed {
                json!(["D", "domain", "dx", "td", "tx", "u"])
            } else {
                json!(["D", "td", "u"])
            }
        );
    }
}

#[test]
fn confirmed_class_without_required_fields_retains_candidates_not_leads() {
    let row = refused(
        request(),
        json!([opaque(), point(json!({"class":CLASS,"provisional":false}))]),
    );
    assert_eq!(
        row["claims"],
        claims(json!(["class",0,1,[[0,1,false,{"kind":"text","value":CLASS}]]]))
    );
    assert_eq!(row["candidates"], json!(["urn:x"]));
    assert_eq!(row["leads"], json!([]));
    assert_eq!(row["reasons"], json!([["missing-claim", null]]));
    assert_eq!(row["facts"], json!(["D", "domain", "dx", "td", "tx", "u"]));
}
