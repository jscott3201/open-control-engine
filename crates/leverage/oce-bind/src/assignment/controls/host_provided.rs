//! Which classes a host may declare, over class pairs that no reviewed index holds. The public
//! entry points take one index, in which only the software signal itself passes today.
use super::*;
const OCO: &str = "https://w3id.org/open-control/brick#";
const TEXT: &str = "computed by the host";
fn oco(name: &str) -> String {
    format!("{OCO}{name}")
}
/// The pairs, each as (child, parent) of names below `oco:`.
fn index(pairs: &[(&str, &str)]) -> Index {
    let edges: Vec<_> = pairs.iter().map(|(a, b)| [oco(a), oco(b)]).collect();
    serde_json::from_value(
        json!({"schema":"oce/equipment/v1","brick_sha256":"","oco_sha256":"","edges":edges}),
    )
    .unwrap()
}
fn claims(class: &str) -> Projection {
    projection(vec![
        ("class", Claim::Text(oco(class))),
        ("derivation", Claim::Computation(TEXT.into(), vec![])),
    ])
}
/// The rows of one provided input for each class, over these pairs.
fn decide(index: &Index, classes: &[&str], charged: usize) -> Result<Vec<Row>> {
    let path = |i: usize| format!("urn:i{i}");
    let mut r = detached();
    r["triples"] = json!([]);
    r["host"]["scope"] = json!([]);
    r["host"]["domains"] = json!([]);
    let none = [Json::Null, Json::Null, Json::Null, Json::Null];
    let n = classes.len();
    r["host"]["uses"] = (0..n)
        .map(|i| {
            json!([
                format!("u{i}"),
                path(i),
                null,
                null,
                null,
                ["class"],
                none,
                ["g"],
                [],
                []
            ])
        })
        .collect();
    r["host"]["provided"] = (0..n)
        .map(|i| json!([format!("p{i}"), path(i), ["computation", TEXT], ["c"]]))
        .collect();
    let r: Request = serde_json::from_value(r).unwrap();
    let mut site = Site::new(&r, index);
    site.equipment.spend(charged);
    let claims: Vec<_> = classes.iter().map(|class| claims(class)).collect();
    let defs = r.host.uses.iter().zip(&claims).map(|(u, claims)| {
        let native = Native {
            domain: boolean(),
            quantity: None,
            unit: None,
            projection: claims,
        };
        (&*u.input, native)
    });
    components(&r, &mut site, defs.collect())
}
/// Whether the class passes, and the positions of the pairs that its row cites.
fn passes(index: &Index, class: &str) -> (bool, Vec<usize>) {
    let rows = decide(index, &[class], 0).unwrap();
    let row = &rows[0];
    let mut facts = row.facts.clone();
    let own = Arc::make_mut(&mut facts);
    assert!(own.remove("p0") && own.remove("u0"));
    let pairs = own.iter().map(|id| id.strip_prefix("index:").unwrap());
    let mut pairs: Vec<usize> = pairs.map(|i| i.parse().unwrap()).collect();
    pairs.sort_unstable();
    let answer = (row.decision, json!(row.reasons), &row.selected);
    if row.selected.is_some() {
        let selected = Some(json!({"provided":"p0"}));
        let declared = json!([["host-declared", null]]);
        assert_eq!(answer, ("provided", declared, &selected));
        (true, pairs)
    } else {
        let wrong = json!([["wrong-class", null]]);
        assert_eq!(answer, ("incompatible", wrong, &None));
        (false, pairs)
    }
}

#[test]
fn a_class_passes_by_a_chain_and_cites_the_shortest_one() {
    let named = index(&[
        ("Observation", "SoftwareSignal"),
        ("Observation_Continuity", "Detour"),
        ("Detour", "Longer"),
        ("Longer", "SoftwareSignal"),
        ("Observation_Continuity", "Observation"),
        ("Unrelated", "Observation"),
        ("Elsewhere", "Other"),
    ]);
    assert_eq!(passes(&named, "SoftwareSignal"), (true, vec![]));
    assert_eq!(passes(&named, "Observation"), (true, vec![0]));
    assert_eq!(passes(&named, "Observation_Continuity"), (true, vec![0, 4]));
    // No chain to the software signal: every pair reached, and none for a class without pairs.
    assert_eq!(passes(&named, "Elsewhere"), (false, vec![6]));
    assert_eq!(passes(&named, "Other"), (false, vec![]));
    assert_eq!(passes(&named, "Unknown"), (false, vec![]));
    // Two chains of one length: the one with the smaller class.
    let tied = index(&[
        ("X", "B"),
        ("X", "A"),
        ("B", "SoftwareSignal"),
        ("A", "SoftwareSignal"),
    ]);
    assert_eq!(passes(&tied, "X"), (true, vec![1, 3]));
}

#[test]
fn a_chain_is_stopped_at_the_derived_signal() {
    let index = index(&[
        ("DerivedSignal", "SoftwareSignal"),
        ("Zone_Fraction", "Statistic"),
        ("Statistic", "DerivedSignal"),
        // A second chain, which leads around the derived signal.
        ("Mixed", "Statistic"),
        ("Mixed", "Observation"),
        ("Observation", "SoftwareSignal"),
        ("Mixed", "SoftwareSignal"),
    ]);
    assert_eq!(passes(&index, "DerivedSignal"), (false, vec![0]));
    assert_eq!(passes(&index, "Statistic"), (false, vec![0, 2]));
    assert_eq!(passes(&index, "Zone_Fraction"), (false, vec![0, 1, 2]));
    assert_eq!(passes(&index, "Observation"), (true, vec![5]));
    // The reviewed index holds no pair for a class like this one, so it does not pass there,
    // whichever chain is shorter. Pairs that broke that rule do not let it pass either.
    assert_eq!(passes(&index, "Mixed"), (false, vec![0, 2, 3, 4, 5, 6]));
}

#[test]
fn a_cycle_ends_and_proves_nothing_by_itself() {
    let mut pairs = vec![("A", "B"), ("B", "C"), ("C", "A"), ("C", "C")];
    let closed = index(&pairs);
    for class in ["A", "B", "C"] {
        assert_eq!(passes(&closed, class), (false, vec![0, 1, 2, 3]));
    }
    // One way out of the cycle, for each class in it.
    pairs.push(("B", "SoftwareSignal"));
    let open = index(&pairs);
    assert_eq!(passes(&open, "A"), (true, vec![0, 4]));
    assert_eq!(passes(&open, "B"), (true, vec![4]));
    assert_eq!(passes(&open, "C"), (true, vec![0, 2, 4]));
    // A cycle through the software signal does not let its parent pass by going round.
    let above = index(&[("SoftwareSignal", "Point"), ("Point", "DerivedSignal")]);
    assert_eq!(passes(&above, "SoftwareSignal"), (true, vec![]));
    assert_eq!(passes(&above, "Point"), (false, vec![1]));
}

#[test]
fn the_longest_chain_an_index_can_hold_passes_and_the_budget_bounds_every_walk() {
    // 32,768 pairs in one chain, which is the limit on the index.
    const LONGEST: usize = 32_768;
    let names: Vec<_> = (0..LONGEST).map(|i| format!("C{i}")).collect();
    let above = names[1..].iter().map(String::as_str);
    let parents = above.chain(["SoftwareSignal"]);
    let pairs: Vec<_> = names.iter().map(String::as_str).zip(parents).collect();
    let index = index(&pairs);
    let (passed, cited) = passes(&index, "C0");
    assert!(passed && cited.iter().copied().eq(0..LONGEST));
    // One budget for all walks: 262,144 pairs examined, and one more is refused.
    let spent = 262_144 - LONGEST;
    assert!(decide(&index, &["C0"], spent).is_ok());
    let over = decide(&index, &["C0"], spent + 1).unwrap_err();
    assert_eq!(over, limit("traversal"));
    // A class is walked once, however many inputs claim it.
    assert!(decide(&index, &["C0"; 50], spent).is_ok());
    // Each distinct class has a walk of its own. The ninth of these does not fit.
    let classes: Vec<_> = names[..9].iter().map(String::as_str).collect();
    assert!(decide(&index, &classes[..8], 0).is_ok());
    assert_eq!(decide(&index, &classes, 0).unwrap_err(), over);
}

#[test]
fn the_reviewed_index_lets_no_class_but_the_software_signal_pass() {
    // An index with a named subclass moves this test. It then needs a class that passes.
    let reviewed: Index =
        serde_json::from_slice(include_bytes!("../../../tests/equipment.json")).unwrap();
    let mut walks = equipment::Equipment::new(&reviewed.edges);
    let mut facts = Set::new();
    for (child, parent) in &reviewed.edges {
        for class in [child, parent] {
            assert_eq!(walks.declarable(class, &mut facts), Ok(false), "{class}");
        }
    }
    let software = oco("SoftwareSignal").into();
    let mut none = Set::new();
    assert_eq!(walks.declarable(&software, &mut none), Ok(true));
    assert!(none.is_empty());
}

#[test]
fn a_provided_input_costs_no_search_and_blocks_no_other() {
    // One provided input beside a pair whose search is one attempt for each of two points.
    let mut r = pair();
    let use_row = json!([
        "w",
        "urn:k",
        null,
        null,
        null,
        ["class"],
        [null, null, null, null],
        ["g"],
        [],
        []
    ]);
    r["host"]["uses"].as_array_mut().unwrap().push(use_row);
    r["host"]["provided"] = json!([["pw", "urn:k", ["computation", TEXT], ["c"]]]);
    // A point of the class, which a search would charge as one attempt.
    let point = json!(["tk", "urn:k1", TYPE, oco("SoftwareSignal")]);
    r["triples"].as_array_mut().unwrap().push(point);
    let r: Request = serde_json::from_value(r).unwrap();
    let pinned = serde_json::from_slice(include_bytes!("../../../tests/equipment.json")).unwrap();
    let mut site = Site::new(&r, &pinned);
    let status = projection(vec![("class", Claim::Text(STATUS.into()))]);
    let software = claims("SoftwareSignal");
    let defs: Map<_, _> = [("urn:i", &status), ("urn:j", &status), ("urn:k", &software)]
        .into_iter()
        .map(|(path, projection)| {
            let native = Native {
                domain: boolean(),
                quantity: None,
                unit: None,
                projection,
            };
            (path, native)
        })
        .collect();
    let uses: Map<S, &Use> = r.host.uses.iter().map(|u| (u.input.clone(), u)).collect();
    let alone = |path: &str| {
        uses.clone()
            .into_iter()
            .filter(|(k, _)| &**k == path)
            .collect()
    };
    // What the accounting after a report overflow charges, and what it leaves out.
    let mut charged = 0;
    account(&mut site, &alone("urn:k"), &defs, &mut charged).unwrap();
    assert_eq!(charged, 0);
    account(&mut site, &alone("urn:i"), &defs, &mut charged).unwrap();
    assert_eq!(charged, 1);
    let rows = components(&r, &mut site, defs).unwrap();
    let decisions: Vec<_> = rows.iter().map(|row| (&*row.input, row.decision)).collect();
    let expected = [
        ("urn:i", "determinate"),
        ("urn:j", "determinate"),
        ("urn:k", "provided"),
    ];
    assert_eq!(decisions, expected);
    assert_eq!(json!(rows[2].facts), json!(["pw", "w"]));
    assert_eq!(json!(rows[2].sources), json!(["c", "g"]));
}
