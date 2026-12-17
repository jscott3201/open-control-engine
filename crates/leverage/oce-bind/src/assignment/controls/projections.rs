//! Ordered role evidence projected past fixed inputs, including rejected leaves.
use super::*;

const Y: &str = "urn:y";
const Z: &str = "urn:z";
const W: &str = "urn:w";

fn fixture() -> Json {
    let mut r = pair();
    for (id, point) in [("k", Z), ("l", W)] {
        let mut u = r["host"]["uses"][0].clone();
        u[0] = json!(id);
        u[1] = json!(format!("urn:{id}"));
        r["host"]["uses"].as_array_mut().unwrap().push(u);
        r["host"]["domains"].as_array_mut().unwrap().push(json!([
            format!("d{id}"),point,{"kind":"Boolean"},[null,null,null,null]
        ]));
        r["triples"].as_array_mut().unwrap().extend([
            json!([format!("t{id}"), point, TYPE, STATUS]),
            json!([format!("n{id}"), N, POINT, point]),
        ]);
    }
    r["proposals"] = json!([
        ["urn:i", [X, Y]],
        ["urn:j", [X, Y]],
        ["urn:k", [Z]],
        ["urn:l", [W]]
    ]);
    r["host"]["constraints"] = json!([
        ["a", "role", "A", ["urn:i", "urn:k", "urn:j"], ["left"]],
        ["b", "role", "A", ["urn:i", "urn:l", "urn:j"], ["right"]],
        [
            "c",
            "distinct",
            "A",
            ["urn:i", "urn:j", "urn:k"],
            ["fixture"]
        ],
        [
            "d",
            "distinct",
            "A",
            ["urn:l", "urn:j", "urn:i"],
            ["fixture"]
        ]
    ]);
    // After removing fixed axes both roles constrain (i,j). Only (X,Y)
    // passes both. (X,X) and (Y,Y) fail both distinct groups, but their
    // missing, opposed and negative role evidence must still be reported.
    r["host"]["pairings"] = json!([
        ["ax", "a", [X, Z, Y], true],
        ["ay", "a", [Y, Z, X], true],
        ["axx", "a", [X, Z, X], false],
        ["ayy", "a", [Y, Z, Y], true],
        ["oppose", "a", [Y, Z, Y], false],
        ["bx", "b", [X, W, Y], true],
        ["by", "b", [Y, W, X], false],
        ["byy", "b", [Y, W, Y], true],
        ["off-axis", "b", [X, Z, Y], false]
    ]);
    r
}

fn decide(r: Json) -> Report {
    let p = projection(vec![("class", Claim::Text(STATUS.into()))]);
    run(r, &p, boolean)
}

fn reverse_facts(r: &mut Json) {
    for key in ["constraints", "pairings", "uses", "domains"] {
        r["host"][key].as_array_mut().unwrap().reverse();
    }
    for key in ["triples", "proposals"] {
        r[key].as_array_mut().unwrap().reverse();
    }
}

#[test]
fn overlapping_distinct_and_same_projection_roles_keep_all_witnesses() {
    let mut r = fixture();
    let out = decide(r.clone());
    assert!(out.eligible());
    let expected = json!([
        [
            ["fact-conflict", Y],
            ["missing-role", X],
            ["no-assignment", Y],
            ["unique", X],
            ["wrong-distinct", X],
            ["wrong-distinct", Y],
            ["wrong-role", X],
            ["wrong-role", Y]
        ],
        [
            ["fact-conflict", Y],
            ["missing-role", X],
            ["no-assignment", X],
            ["unique", Y],
            ["wrong-distinct", X],
            ["wrong-distinct", Y],
            ["wrong-role", X]
        ],
        [
            ["fact-conflict", Z],
            ["unique", Z],
            ["wrong-distinct", Z],
            ["wrong-role", Z]
        ],
        [
            ["missing-role", W],
            ["unique", W],
            ["wrong-distinct", W],
            ["wrong-role", W]
        ]
    ]);
    for (i, row) in out.rows.iter().enumerate() {
        let point = [X, Y, Z, W][i];
        assert_eq!(json!(row.selected), json!({"point":point}));
        assert_eq!(json!(row.reasons), expected[i]);
        assert_eq!(json!(row.sources), json!(["fixture", "g", "left", "right"]));
        assert_eq!(
            json!(row.facts),
            json!([
                "A", "a", "ax", "axx", "ay", "ayy", "b", "bx", "by", "byy", "c", "d", "dk", "dl",
                "dx", "dy", "k", "l", "nk", "nl", "nx", "ny", "oppose", "tk", "tl", "tn", "tx",
                "ty", "u", "v"
            ])
        );
    }
    reverse_facts(&mut r);
    assert_eq!(encode(&out).unwrap(), encode(&decide(r)).unwrap());
}

#[test]
fn reversed_role_uses_declared_vote_order_before_sharing_a_projection() {
    let mut r = fixture();
    let original = decide(r.clone());
    // Both varying inputs accept X and Y. Reversing only b's declaration
    // changes the winning leaf; its middle, fixed input still requires W.
    r["host"]["constraints"][1][3]
        .as_array_mut()
        .unwrap()
        .reverse();
    let swapped = decide(r.clone());
    assert!(swapped.eligible());
    for (row, point) in swapped.rows.iter().zip([Y, X, Z, W]) {
        assert_eq!(json!(row.selected), json!({"point":point}));
        assert!(row.facts.contains("bx") && row.facts.contains("by"));
        assert!(!row.facts.contains("off-axis"));
    }
    // Reorient b's evidence as well. Its positive patterns now have to
    // intersect a's forward patterns at exactly the original leaf.
    for vote in r["host"]["pairings"].as_array_mut().unwrap() {
        if vote[1] == "b" {
            vote[2].as_array_mut().unwrap().reverse();
        }
    }
    reverse_facts(&mut r);
    assert_eq!(encode(&original).unwrap(), encode(&decide(r)).unwrap());
}

#[test]
fn losing_a_required_vote_leaves_even_fixed_choices_unresolved() {
    let mut r = fixture();
    r["host"]["pairings"]
        .as_array_mut()
        .unwrap()
        .retain(|p| p[0] != "bx");
    let out = decide(r.clone());
    assert!(!out.eligible());
    for row in &out.rows {
        assert_eq!(row.decision, "insufficient");
        assert!(row.selected.is_none());
        assert!(row.facts.contains("ax") && row.facts.contains("oppose"));
        assert!(!row.facts.contains("bx") && !row.facts.contains("off-axis"));
        assert!(!row.reasons.iter().any(|v| v.0 == "unique"));
    }
    assert_eq!(
        json!(out.rows[1].reasons),
        json!([
            ["fact-conflict", Y],
            ["missing-role", X],
            ["missing-role", Y],
            ["no-assignment", X],
            ["wrong-distinct", X],
            ["wrong-distinct", Y],
            ["wrong-role", X]
        ])
    );
    assert_eq!(
        json!(out.rows[2].reasons),
        json!([
            ["fact-conflict", Z],
            ["wrong-distinct", Z],
            ["wrong-role", Z]
        ])
    );
    reverse_facts(&mut r);
    assert_eq!(encode(&out).unwrap(), encode(&decide(r)).unwrap());
}

#[test]
fn fixed_collisions_exclude_one_choice_or_every_leaf() {
    let mut r = fixture();
    r["host"]["pairings"] = json!([]);
    r["host"]["constraints"] = json!([
        [
            "a",
            "distinct",
            "A",
            ["urn:i", "urn:k", "urn:l"],
            ["fixture"]
        ],
        ["b", "distinct", "A", ["urn:i", "urn:j"], ["fixture"]]
    ]);
    r["proposals"][2][1] = json!([X]);
    let out = decide(r.clone());
    assert!(out.eligible());
    for (row, point) in out.rows.iter().zip([Y, X, X, W]) {
        assert_eq!(json!(row.selected), json!({"point":point}));
    }
    assert_eq!(
        json!(out.rows[3].reasons),
        json!([["unique", W], ["wrong-distinct", W]])
    );
    r["proposals"][3][1] = json!([X]);
    let out = decide(r.clone());
    assert!(out.rows.iter().all(|row| row.decision == "incompatible"));
    assert_eq!(
        json!(out.rows[0].reasons),
        json!([
            ["no-assignment", X],
            ["no-assignment", Y],
            ["wrong-distinct", X],
            ["wrong-distinct", Y]
        ])
    );
    reverse_facts(&mut r);
    assert_eq!(encode(&out).unwrap(), encode(&decide(r)).unwrap());
}
