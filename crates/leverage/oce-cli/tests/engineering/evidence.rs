//! Independent tuple and typed claim oracles, including nonunique and opaque sources.
use super::*;

fn record(payload: Value) -> Value {
    json!({"language":"OCE-Point","version":"1","format":"application/json","payload":payload.to_string()})
}

fn with_records(records: &[Value]) -> Value {
    let mut d = gain();
    d["@graph"][5]["urn:oce:semantic-records"] = json!(serde_json::to_string(records).unwrap());
    d
}

#[test]
fn conflict_and_tentative_disagreement_are_independent() {
    let confirmed = record(json!({"label":"A","provisional":false}));
    let confirmed_b = record(json!({"label":"B","provisional":false}));
    let unspecified = record(json!({"label":"B"}));
    let tentative = record(json!({"label":"A","provisional":true}));
    let opaque = json!({"language":"OCE-Point","version":"2","format":"application/json","payload":"not JSON"});
    for (claims, status, effective, conflict, disagreement) in [
        (vec![], "missing", None, false, false),
        (vec![&unspecified], "tentative", None, false, false),
        (
            vec![&unspecified, &tentative],
            "tentative",
            None,
            false,
            true,
        ),
        (
            vec![&tentative, &confirmed, &confirmed],
            "confirmed",
            Some(2),
            false,
            false,
        ),
        (
            vec![&confirmed, &unspecified],
            "confirmed",
            Some(1),
            false,
            true,
        ),
        (
            vec![&confirmed, &confirmed_b],
            "disputed",
            None,
            true,
            false,
        ),
        (
            vec![&confirmed, &confirmed_b, &tentative],
            "disputed",
            None,
            true,
            true,
        ),
    ] {
        let records: Vec<_> = std::iter::once(&opaque).chain(claims).cloned().collect();
        let r = report(&["doc"], &with_records(&records));
        assert_eq!(r["content_id"], ID);
        let e = &r["declarations"][0]["evidence"];
        assert_eq!(e["records"].as_array().unwrap().len(), records.len());
        for (i, original) in records.iter().enumerate() {
            let mut expected = original.clone();
            expected["opaque"] = json!(i == 0);
            expected["ordinal"] = json!(i);
            assert_eq!(e["records"][i], expected);
        }
        let field = &e["fields"]["label"];
        if status == "missing" {
            assert!(field.is_null());
            assert!(e["missing"].as_array().unwrap().contains(&json!("label")));
            continue;
        }
        assert_eq!(field["status"], status);
        assert_eq!(field["effective_ordinal"], json!(effective));
        assert_eq!(field["conflict"], conflict);
        assert_eq!(field["tentative_disagreement"], disagreement);
        for (i, source) in field["sources"].as_array().unwrap().iter().enumerate() {
            assert_eq!(source["ordinal"], i + 1);
            let payload: Value =
                serde_json::from_str(records[i + 1]["payload"].as_str().unwrap()).unwrap();
            assert_eq!(source["provisional"], payload["provisional"]);
            assert_eq!(source["claim"]["value"], payload["label"]);
        }
    }
}

#[test]
fn compound_claims_do_not_collapse_absent_null_or_order() {
    let mut pattern = json!({"aspects":["z","a"],"pattern":"P","property_class":"C","unit":null,"quantitykind":null,"medium":null});
    let first = record(
        json!({"s223":pattern,"tags":["b","a"],"component":"urn:fan","relation":"part","derivation":{"function":"urn:f","inputs":["urn:z","urn:a"]}}),
    );
    pattern["enumerationkind"] = Value::Null;
    let second = record(
        json!({"s223":pattern,"role":{"name":"fan","binds":"rules"},"derivation":{"computation":"calendar","inputs":[]}}),
    );
    pattern["enumerationkind"] = json!("Mode");
    let third = record(json!({"s223":pattern,"belonging":"site"}));
    let r = report(&["doc"], &with_records(&[first, second, third]));
    let fields = &r["declarations"][0]["evidence"]["fields"];
    let patterns = &fields["s223"]["sources"];
    assert!(patterns[0]["claim"].get("enumerationkind").is_none());
    assert_eq!(
        patterns[1]["claim"].get("enumerationkind"),
        Some(&Value::Null)
    );
    assert_eq!(patterns[2]["claim"]["enumerationkind"], "Mode");
    assert_eq!(patterns[0]["claim"]["aspects"], json!(["z", "a"]));
    let selector = &fields["selector"]["sources"];
    assert_eq!(
        selector[0]["claim"],
        json!({"kind":"component","component":"urn:fan","relation":"part"})
    );
    assert_eq!(
        selector[1]["claim"],
        json!({"kind":"role","name":"fan","binds":"rules"})
    );
    assert_eq!(selector[2]["claim"], json!({"kind":"scope","value":"site"}));
    assert_eq!(
        fields["tags"]["sources"][0]["claim"],
        json!({"kind":"tags","values":["b","a"]})
    );
    assert_eq!(
        fields["derivation"]["sources"][0]["claim"],
        json!({"kind":"function","function":"urn:f","inputs":["urn:z","urn:a"]})
    );
    assert_eq!(
        fields["derivation"]["sources"][1]["claim"],
        json!({"kind":"computation","computation":"calendar","inputs":[]})
    );
}

#[test]
fn control_characters_are_data_in_each_field_not_row_separators() {
    let payload = "☃\r\n\u{1b}[31m\u{202e}\u{2028}\u{e0100}\\u{202E}\"";
    let opaque = json!({"language":"V","version":"1","format":"a/b","payload":payload});
    let doc = with_records(&[opaque.clone(), opaque]);
    for json in [true, false] {
        let mut args = vec!["doc", "--from", "cxf", "-"];
        if json {
            args.push("--json");
        }
        let run = oce(&args, &serde_json::to_vec(&doc).unwrap());
        assert_eq!(run.code, 0, "{}", run.stdout_text());
        let s = run.stdout_text();
        assert!(!s.chars().any(|c| c != '\n' && oce_api::is_cxf_invisible(c)));
        if json {
            for r in run.report()["declarations"][0]["evidence"]["records"]
                .as_array()
                .unwrap()
            {
                assert_eq!(r["payload"], payload);
            }
        } else {
            assert_eq!(
                s.lines()
                    .filter(|line| line.contains("opaque=true"))
                    .count(),
                2
            );
            assert!(s.contains(r"\u{000D}\u{000A}\u{001B}"));
            assert!(s.contains(r"\u{202E}\u{2028}\u{E0100}\\u{202E}"));
        }
    }
    let name = "bad\n\u{202e}.oce";
    let run = oce(&["doc", "--render", "always", name], b"");
    assert_eq!(run.code, 2);
    assert_eq!(run.report()["input"], name);
    assert!(!run.stdout_text().contains('\u{202e}'));
    assert!(
        String::from_utf8(run.stderr)
            .unwrap()
            .contains(r"bad\u{000A}\u{202E}.oce")
    );
}
