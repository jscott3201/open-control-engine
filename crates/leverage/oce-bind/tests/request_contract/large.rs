//! A request with every table and list long, and every name long. The fixtures are small, so a
//! limit the reader does not have could enter the schema and pass them.
use super::*;

/// Rows in every table, and entries in every list but a use's six fields.
const MANY: usize = 150;

fn many<T>(item: impl Fn(usize) -> T) -> Vec<T> {
    (0..MANY).map(item).collect()
}
/// A name of more than 200 characters.
fn name(kind: &str, i: usize) -> String {
    format!("{kind}-{i}-{}", "n".repeat(200))
}
fn iri(kind: &str, i: usize) -> String {
    format!("urn:{}", name(kind, i))
}
fn root() -> String {
    iri("gain", 0)
}
fn input(i: usize) -> String {
    format!("{}.i{i}_u", root())
}

/// The gain subject under a long root, with its one block, input and output repeated: once for
/// each row that binds an input, and once more for each that the host provides.
fn subject() -> Vec<u8> {
    let gain = parse("../gain.cxf.json").to_string();
    let gain: J = serde_json::from_str(&gain.replace("urn:gain", &root())).unwrap();
    let (top, parts) = gain["@graph"].as_array().unwrap().split_first().unwrap();
    let copies = |v: &J| {
        let text = v.to_string();
        let part = format!("{}.", root());
        let copy = |i| text.replace(&part, &format!("{part}i{i}_"));
        let copies = (0..2 * MANY).map(|i| serde_json::from_str(&copy(i)).unwrap());
        let copies: Vec<Vec<J>> = copies.collect();
        json!(copies.concat())
    };
    let mut top = top.clone();
    for list in ["S231:hasInput", "S231:hasOutput", "S231:containsBlock"] {
        top[list] = copies(&top[list]);
    }
    let mut graph = vec![top];
    graph.extend(copies(&json!(parts)).as_array().unwrap().clone());
    let subject = json!({"@context": gain["@context"], "@graph": graph});
    subject.to_string().into_bytes()
}

#[test]
fn every_table_list_and_name_can_be_long() {
    let subject = subject();
    let digest = format!("{:x}", Sha256::digest(&subject));
    let mut r = parse("../request.json");
    let feeds = "https://brickschema.org/schema/Brick#feeds";
    // A list is long in the first row of its table, and short in the others.
    let wide = |i: usize, list: Vec<String>| match i {
        0 => list,
        _ => vec![list[i].clone()],
    };
    let cited = |i| match i {
        0 => many(|s| name("source", s)),
        _ => vec![name("source", 0)],
    };
    // Where entries may repeat, they do.
    let same = |i: usize, kind| vec![iri(kind, 0); if i == 0 { MANY } else { 1 }];
    let enumeration = json!([
        name("Mode", 0),
        many(|code| json!([code, name("id", code), name("symbol", code)]))
    ]);
    let engineering = json!([
        name("quantity", 0),
        name("scale", 0),
        iri("unit", 0),
        enumeration
    ]);
    let none = json!([null, null, null, null]);
    let stated = |i| if i == 0 { &engineering } else { &none };
    r["root"] = json!(root());
    r["scenario"] = json!(name("scenario", 0));
    r["bundle"] = json!(name("bundle", 0));
    r["cxf_sha256"] = json!(digest);
    r["sources"] = json!(many(|i| json!([
        name("source", i),
        name("path", i),
        digest
    ])));
    r["triples"] = json!(many(|i| json!([
        name("triple", i),
        iri("node", i),
        feeds,
        iri("node", 0)
    ])));
    let nodes = || many(|i| iri("node", i));
    r["proposals"] = json!(many(|i| json!([input(i), wide(i, nodes())])));
    let host = json!({
        "scope": many(|i| json!([name("scope", i), "unit", iri("node", i)])),
        "uses": Vec::from_iter((0..2 * MANY).map(|i| {
            let scope = name("scope", i % MANY);
            let fields = ["class", "equipment", "selector", "sourceUnit", "unit", "derivation"];
            let sources = cited(i);
            json!([
                name("use", i), input(i), scope, scope, scope, fields, stated(i),
                sources, sources, sources
            ])
        })),
        "provided": many(|i| json!([
            name("provided", i), input(MANY + i), ["computation", name("computation", i)], cited(i)
        ])),
        "domains": many(|i| {
            let domain = json!({"kind": "Enum", "class": name("Mode", i), "min": 0, "max": i});
            json!([name("domain", i), iri("node", i), domain, stated(i)])
        }),
        "constraints": many(|i| json!([
            name("constraint", i), "pair", name("scope", i), wide(i, many(input)), cited(i)
        ])),
        "pairings": many(|i| json!([
            name("pairing", i), name("constraint", i), same(i, "node"), true
        ])),
        "service": many(|i| json!([name("service", i), iri("node", i), name("scope", i), true])),
        "populations": many(|i| json!([name("population", i), name("scope", i), wide(i, nodes())])),
        "feedback": many(|i| json!([
            name("feedback", i), name("population", i), iri("node", i), true
        ])),
        "methods": many(|i| {
            let operation = match i {
                0 => json!(["computation", name("computation", i)]),
                _ => json!(["function", iri("function", i)]),
            };
            let branch = |b| json!([name("branch", b), "none", same(i + b, "class")]);
            let branches = match i {
                0 => many(branch),
                _ => vec![branch(i)],
            };
            json!([name("method", i), input(i), operation, true, branches, cited(i)])
        }),
        "derivations": many(|i| {
            let group = |g| json!([iri("node", i), name("branch", i), "none", same(i + g, "node")]);
            let groups = match i {
                // All but the first are alike, which is for the matcher to judge.
                0 => many(|g| group(g.min(1))),
                _ => vec![group(i)],
            };
            json!([
                name("derivation", i), iri("output", i), name("scope", i), name("method", i),
                name("population", i), groups, cited(i)
            ])
        }),
    });
    r["host"] = host;
    // The longest IRI the reader takes, to the byte.
    let longest = format!("urn:{}", "n".repeat(1020));
    let scope = r["host"]["scope"].as_array_mut().unwrap();
    scope.push(json!([name("scope", MANY), "site", longest]));
    let bench = Bench {
        subject,
        ..Bench::new("../gain.cxf.json")
    };
    let bytes = r.to_string();
    assert!(schema().accepts(&r));
    assert_eq!(
        bench.report(bytes.as_bytes()).err(),
        None,
        "{} bytes",
        bytes.len()
    );
}
