//! Independent decoded tuples, conflict table and hostile grammar controls.
use super::*;
use oce_model::interface::Claim;
use serde_json::json;

fn known(s: &str) -> SemanticRecord {
    SemanticRecord {
        language: "OCE-Point".into(),
        version: "1".into(),
        format: "application/json".into(),
        payload: s.into(),
    }
}
fn opaque(s: &str) -> SemanticRecord {
    SemanticRecord {
        language: "V".into(),
        version: "1".into(),
        format: "a/b".into(),
        payload: s.into(),
    }
}
fn check(s: &str) -> Result<Projection> {
    RecordBudget::default().check(&[known(s)])
}

#[test]
fn statuses_resolve_each_claim_independently_in_either_order() {
    let a = r#"{"label":"A","provisional":false}"#;
    let b = r#"{"label":"B","provisional":false}"#;
    let t = r#"{"label":"A","name":"gap","provisional":true}"#;
    let u = r#"{"label":"B"}"#;
    for (rows, effective, conflict, disagreement) in [
        (vec![a, a], Some("A"), false, false),
        (vec![a, u], Some("A"), false, true),
        (vec![b, t], Some("B"), false, true),
        (vec![a, b, t], None, true, true),
        (vec![a, b], None, true, false),
        (vec![t, u], None, false, true),
        (vec![t, t], None, false, false),
        (vec![u, u], None, false, false),
    ] {
        for rows in [rows.clone(), rows.into_iter().rev().collect()] {
            let mut records = vec![opaque("not JSON")];
            records.extend(rows.iter().map(|s| known(s)));
            let p = RecordBudget::default().check(&records).unwrap();
            let e = &p["label"];
            assert_eq!(
                e.sources.iter().map(|s| s.ordinal).collect::<Vec<_>>(),
                (1..=rows.len()).collect::<Vec<_>>()
            );
            assert_eq!(
                e.effective.map(|i| e.sources[i].claim.clone()),
                effective.map(|s| Claim::Text(s.into()))
            );
            assert_eq!(
                (e.conflict, e.tentative_disagreement),
                (conflict, disagreement)
            );
            assert!(p.get("name").is_none_or(|e| e.effective.is_none()));
        }
    }
}

#[test]
fn component_relations_roles_and_scopes_share_one_selector() {
    let role = known(r#"{"role":{"name":"fan","binds":"supply"},"provisional":false}"#);
    let site = known(r#"{"belonging":"site","provisional":false}"#);
    for relation in ["part", "own equipment", "serving equipment"] {
        let component = known(
            &json!({"component":"urn:fan","relation":relation,"provisional":false}).to_string(),
        );
        let p = check(&component.payload).unwrap();
        let e = &p["selector"];
        assert_eq!(
            e.sources[e.effective.unwrap()].claim,
            Claim::Component("urn:fan".into(), relation.into())
        );
        for (a, b) in [(&component, &role), (&component, &site), (&role, &site)] {
            for pair in [[a.clone(), b.clone()], [b.clone(), a.clone()]] {
                let p = RecordBudget::default().check(&pair).unwrap();
                let e = &p["selector"];
                assert!(e.conflict && e.effective.is_none() && !e.tentative_disagreement);
                assert_eq!(
                    e.sources.iter().map(|s| s.ordinal).collect::<Vec<_>>(),
                    [0, 1]
                );
            }
        }
    }
}

#[test]
fn known_is_closed_and_future_or_remote_text_is_inert() {
    for s in [
        "{}",
        "[]",
        "null",
        r#"{"@context":"https://example.org"}"#,
        r#"{"provisional":false}"#,
        r#"{"class":"../local"}"#,
        r#"{"unit":"urn:bad space"}"#,
        r#"{"name":" "}"#,
        r#"{"name":null}"#,
        r#"{"tags":[]}"#,
        r#"{"role":{"name":"local"}}"#,
        r#"{"component":"urn:fan"}"#,
        r#"{"belonging":"site","role":{"name":"n","binds":"b"}}"#,
        r#"{"s223":{"pattern":"P"}}"#,
        r#"{"derivation":{"function":"urn:f","inputs":[]}}"#,
        r#"{"derivation":{"computation":"x","function":"urn:f","inputs":["urn:i"]}}"#,
        r#"{"derivation":{"computation":"x","inputs":["urn:i","urn:i"]}}"#,
        r#"{"derivation":{"computation":"x"}}"#,
    ] {
        assert_eq!(check(s).unwrap_err().kind, Fault::Projection, "{s}");
        let mut r = known(s);
        r.version = "01".into();
        assert!(RecordBudget::default().check(&[r]).unwrap().is_empty());
    }
    for s in [
        r#"{"name":"A","\u006eame":"B"}"#,
        r#"{"role":{"binds":"X","binds":"Y"}}"#,
    ] {
        assert_eq!(check(s).unwrap_err().kind, Fault::Duplicate);
    }
    for scope in ["site", "space"] {
        let p = check(&json!({"belonging":scope,"tags":["b","a","b"]}).to_string()).unwrap();
        assert_eq!(p["selector"].sources[0].claim, Claim::Scope(scope.into()));
        assert_eq!(
            p["tags"].sources[0].claim,
            Claim::Tags(vec!["b".into(), "a".into(), "b".into()])
        );
    }
    let pattern = r#"{"s223":{"pattern":"P","property_class":"c","medium":null,"unit":null,"quantitykind":null,"aspects":["derived"],"enumerationkind":null}}"#;
    let p = check(pattern).unwrap();
    assert!(
        matches!(&p["s223"].sources[0].claim,Claim::Pattern(s) if s.enumerationkind==Some(None)&&s.aspects==["derived"])
    );
}

#[test]
fn limits_are_inclusive_and_refusals_are_atomic() {
    for (n, key) in [
        (128, "language"),
        (128, "version"),
        (128, "format"),
        (4096, "payload"),
    ] {
        for extra in [0, 1] {
            let mut r = opaque("x");
            let s = "x".repeat(n + extra);
            match key {
                "language" => r.language = s,
                "version" => r.version = s,
                "format" => r.format = format!("a/{}", &s[2..]),
                _ => r.payload = s,
            }
            let result = RecordBudget::default().check(&[r]);
            if extra == 0 {
                result.unwrap();
            } else {
                assert_eq!(result.unwrap_err().kind, Fault::Limit)
            }
        }
    }
    let mut b = RecordBudget::default();
    assert_eq!(b.check(&vec![opaque("t"); 17]).unwrap_err().ordinal, 16);
    for _ in 0..256 {
        b.check(&vec![opaque("t"); 16]).unwrap();
    }
    assert_eq!(b.check(&[opaque("t")]).unwrap_err().kind, Fault::Limit);
    let mut b = RecordBudget::default();
    let r = opaque(&"x".repeat(4091));
    for _ in 0..255 {
        b.check(std::slice::from_ref(&r)).unwrap();
    }
    let mut over = r.clone();
    over.payload.push('x');
    assert_eq!(b.check(&[over]).unwrap_err().field, "payload");
    b.check(&[r]).unwrap();
    assert_eq!(b.bytes, 1 << 20);
    let full = format!("[]{}", " ".repeat((1 << 19) - 2));
    b.decode(&full).unwrap();
    assert_eq!(b.decode(&(full + " ")).unwrap_err().field, "array");
    for (n, field) in [
        (256, "name"),
        (1024, "binds"),
        (1024, "computation"),
        (16, "tags"),
    ] {
        for delta in [0, 1] {
            let s = "x".repeat(n + delta);
            let object = match field {
                "name" => json!({"name":s}),
                "binds" => json!({"role":{"name":"r","binds":s}}),
                "computation" => json!({"derivation":{"inputs":[],"computation":s}}),
                _ => json!({"tags":vec!["x";n+delta]}),
            };
            let result = check(&object.to_string());
            if delta == 0 {
                result.unwrap();
            } else {
                assert_eq!(result.unwrap_err().kind, Fault::Limit)
            }
        }
    }
    for n in [8, 9] {
        let s = format!("{}null{}", "[".repeat(n), "]".repeat(n));
        let result = json::payload(&s, 0);
        if n == 8 {
            result.unwrap();
        } else {
            assert_eq!(result.unwrap_err().field, "depth")
        }
    }
    for n in [255, 256] {
        let mut v = serde_json::Map::new();
        for i in 0..n {
            v.insert(i.to_string(), json!(null));
        }
        let result = json::payload(&json!(v).to_string(), 0);
        if n == 255 {
            result.unwrap();
        } else {
            assert_eq!(result.unwrap_err().field, "values")
        }
    }
}

#[test]
fn decoded_duplicate_keys_bad_headers_and_lone_surrogates_are_refused() {
    let mut b = RecordBudget::default();
    for (s, kind) in [
        (r#"[{"payload":"x","pay\u006coad":"y"}]"#, Fault::Duplicate),
        (r#"[{"language":"\ud800"}]"#, Fault::Encoding),
        (r#"[{"payload":null}]"#, Fault::Shape),
        (r#"[{"extra":"n"}]"#, Fault::Shape),
        ("[{}]", Fault::Shape),
        ("[] trailing", Fault::Shape),
        ("null", Fault::Shape),
    ] {
        assert_eq!(b.decode(s).unwrap_err().kind, kind)
    }
    for fmt in [
        "a", "a/", "/b", "a/b/c", "a/b;v=1", " a/b", "a/b ", "a/é", "a/\r",
    ] {
        let mut r = opaque("x");
        r.format = fmt.into();
        assert_eq!(b.check(&[r]).unwrap_err().kind, Fault::Shape)
    }
    assert_eq!(b.check(&[opaque("")]).unwrap_err().field, "payload");
    assert_eq!(b.count, 0);
}
