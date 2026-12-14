//! Direction constraints belong to individual owners. Only direct non-block
//! members can claim a role through the owner's derived signature.

use super::*;

const PORT: &str = "http://example.org#R.u";

fn disable(doc: &mut Json, owner: &mut Json) {
    doc["@graph"][0]["S231:hasParameter"] = json!({"@id":"urn:test.flag"});
    doc["@graph"].as_array_mut().unwrap().push(json!({
        "@id":"urn:test.flag","@type":"S231:Parameter",
        "S231:isOfDataType":{"@id":"S231:Boolean"},"S231:value":false
    }));
    owner["S231:isConditionalComponent"] = json!(true);
    owner["S231:conditionalExpression"] = json!("flag");
}

#[test]
fn orphan_and_inactive_owners_cannot_cancel_another_owners_direction() {
    for (inactive, term, expected) in [
        (false, "RealOutput", "an input connector"),
        (true, "RealInput", "an output connector"),
    ] {
        let mut doc = base();
        doc["@graph"][0]["S231:hasInput"] = json!({"@id":PORT});
        let mut owner = json!({
            "@id":"urn:other", "@type":"S231:Block",
            "S231:hasOutput":[{"@id":PORT},{"@id":PORT}]
        });
        if inactive {
            doc["@graph"][0]["S231:containsBlock"] = json!([{"@id":SUB},{"@id":"urn:other"}]);
            disable(&mut doc, &mut owner);
        }
        doc["@graph"].as_array_mut().unwrap().extend([
            owner,
            json!({"@id":PORT,"@type":format!("S231:{term}"),"S231:isOfDataType":{"@id":"S231:Real"}})
        ]);
        let diagnostic = wrong(PORT, "@type", term, expected);
        assert_eq!(refusal(&doc), std::slice::from_ref(&diagnostic));
        doc["@graph"].as_array_mut().unwrap().reverse();
        assert_eq!(refusal(&doc), [diagnostic]);
        assert_eq!(loads(&with(doc, PORT, "@type", json!("S231:Connector"))), 1);
    }
}

#[test]
fn same_owner_dual_listing_still_requires_a_connector() {
    let mut doc = base();
    doc["@graph"][0]["S231:hasInput"] = json!({"@id":ORPHAN});
    doc["@graph"][0]["S231:hasOutput"] = json!({"@id":ORPHAN});
    assert_eq!(
        refusal(&doc),
        [wrong(ORPHAN, "@type", "Parameter", "a connector")]
    );
}

#[test]
fn a_dual_listing_cannot_cancel_a_derived_output_constraint() {
    let mut doc = base();
    let child = doc["@graph"][2].as_object_mut().unwrap();
    child.remove("S231:hasOutput");
    child.remove("S231:hasParameter");
    child.insert("S231:hasInstance".into(), json!([{"@id":K},{"@id":Y}]));
    doc["@graph"][4]["@type"] = json!("S231:RealInput");
    doc["@graph"].as_array_mut().unwrap().push(json!({
        "@id":"urn:orphan","S231:hasInput":{"@id":Y},"S231:hasOutput":{"@id":Y}
    }));
    assert_eq!(
        refusal(&doc),
        [wrong(Y, "@type", "RealInput", "an output connector")]
    );
}

#[test]
fn a_borrowed_port_name_does_not_preempt_member_domain_diagnostics() {
    for (id, member, detail) in [
        (
            "urn:M.other.u",
            json!({"@type":"S231:Parameter"}),
            "member is not a direct member of `urn:M.c`",
        ),
        (
            "urn:M.c.u",
            json!({"@type":"S231:Block","S231:hasInstance":{"@id":"urn:M.c.u.x"}}),
            "member `urn:M.c.u` is itself a block instance",
        ),
    ] {
        let mut doc = json!({
            "@context":{"S231":S231_NS},
            "@graph":[
                {"@id":"urn:M","@type":"S231:Block","S231:containsBlock":{"@id":"urn:M.c"}},
                {"@id":"urn:M.c","@type":"S231:Buildings.Controls.OBC.CDL.Logical.Not",
                 "S231:hasInstance":[{"@id":id},{"@id":"urn:M.c.y"}]},
                member
            ]
        });
        doc["@graph"][2]["@id"] = json!(id);
        assert_eq!(
            refusal(&doc),
            [Diagnostic::error(
                DiagCode::NonSubsetConstruct,
                format!("composite/unsupported-instance-member: {detail}")
            )
            .with_subject(id)]
        );
        let mut owner = doc["@graph"][1].take();
        disable(&mut doc, &mut owner);
        doc["@graph"][1] = owner;
        assert_eq!(loads(&doc), 0);
    }
}
