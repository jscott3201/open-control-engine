//! Independent four-leaf truth table. No producer score, search or vote helpers.
use super::*;

#[test]
fn partial_final_tile_does_not_inherit_a_denial_from_the_first_leaf() {
    let p = projection(vec![("class", Claim::Text(STATUS.into()))]);
    let mut r = pair();
    let points: Vec<_> = (0..33).map(|n| format!("urn:pt{n:02}")).collect();
    for (n, x) in points.iter().enumerate() {
        r["triples"].as_array_mut().unwrap().extend([
            json!([format!("type{n}"), x, TYPE, STATUS]),
            json!([format!("owner{n}"), N, POINT, x]),
        ]);
        r["host"]["domains"]
            .as_array_mut()
            .unwrap()
            .push(json!([format!("domain{n}"),x,{"kind":"Boolean"},[null,null,null,null]]));
    }
    r["proposals"] = json!([["urn:i", points], ["urn:j", points]]);
    // Leaf 1024 = 31 * 33 + 1. Every other pair is explicitly denied.
    let mut votes = vec![];
    for (a, x) in points.iter().enumerate() {
        for (b, y) in points.iter().enumerate() {
            votes.push(json!([
                format!("vote{a}-{b}"),
                "r",
                [x, y],
                a == 31 && b == 1
            ]));
        }
    }
    r["host"]["pairings"] = Json::Array(votes);
    let out = run(r, &p, boolean);
    assert!(out.eligible());
    for (row, j) in out.rows.iter().zip([31, 1]) {
        assert_eq!(json!(row.selected), json!({"point":points[j]}));
        assert!(
            row.reasons
                .contains(&("wrong-pair", Some(points[j].as_str().into())))
        );
    }
}

#[test]
fn projected_obligations_agree_with_exhaustive_leaf_verdicts() {
    let p = projection(vec![("class", Claim::Text(STATUS.into()))]);
    let points = [X, "urn:y"];
    let mut template = pair();
    template["proposals"] = json!([["urn:i", points], ["urn:j", points]]);
    template["host"]["constraints"] = json!([
        ["p", "pair", "A", ["urn:i", "urn:j"], ["fixture"]],
        ["q", "pair", "A", ["urn:i", "urn:j"], ["fixture"]],
        ["r", "role", "A", ["urn:j", "urn:i"], ["fixture"]]
    ]);
    // Enumerate every assignment of absent/yes/no/opposed to the four
    // tuples of p. Vary the second obligation and the reversed role too.
    for bits in 0..256 {
        let mut r = template.clone();
        let mut rows = Vec::new();
        let mut ids = Set::new();
        let mut best = [[0; 2]; 2];
        let mut why = [Set::new(), Set::new()];
        for leaf in 0..4 {
            let (x, y) = (leaf / 2, leaf % 2);
            let mut rank = 2;
            for (id, state) in [
                ("p", (bits >> (2 * leaf)) & 3),
                ("q", if bits % 3 == 0 { 1 } else { (bits + leaf) % 4 }),
                (
                    "r",
                    if bits % 5 == 0 {
                        1
                    } else {
                        (bits / 4 + leaf) % 4
                    },
                ),
            ] {
                let role = id == "r";
                let pair = if role {
                    [points[y], points[x]]
                } else {
                    [points[x], points[y]]
                };
                for (mask, yes) in [(1, true), (2, false)] {
                    if state & mask != 0 {
                        let key = format!("vote-{id}-{leaf}-{mask}");
                        rows.push(json!([key, id, pair, yes]));
                        ids.insert(key);
                    }
                }
                let code = match state {
                    1 => continue,
                    2 => {
                        rank = 0;
                        if role { "wrong-role" } else { "wrong-pair" }
                    }
                    3 => {
                        rank = rank.min(1);
                        "fact-conflict"
                    }
                    _ => {
                        rank = rank.min(1);
                        if role { "missing-role" } else { "missing-pair" }
                    }
                };
                why[0].insert((code, Some(S::from(points[x]))));
                why[1].insert((code, Some(S::from(points[y]))));
            }
            best[0][x] = best[0][x].max(rank);
            best[1][y] = best[1][y].max(rank);
        }
        r["host"]["pairings"] = Json::Array(rows);
        let out = run(r, &p, boolean);
        for (i, row) in out.rows.iter().enumerate() {
            for (j, &rank) in best[i].iter().enumerate() {
                if rank == 0 {
                    why[i].insert(("no-assignment", Some(S::from(points[j]))));
                }
            }
            let decision = match best[i] {
                [2, 2] => {
                    why[i].insert(("multiple", None));
                    "ambiguous"
                }
                [1, _] | [_, 1] => "insufficient",
                [0, 0] => "incompatible",
                [a, _] => {
                    why[i].insert(("unique", Some(S::from(points[usize::from(a == 0)]))));
                    "determinate"
                }
            };
            assert_eq!(row.decision, decision, "table {bits}");
            assert_eq!(row.reasons, why[i], "table {bits}");
            let actual: Set<_> = row
                .facts
                .iter()
                .filter(|s| s.starts_with("vote-"))
                .map(ToString::to_string)
                .collect();
            assert_eq!(actual, ids);
        }
    }
}
