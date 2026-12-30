//! A parameter that a block gives twice has `duplicate-parameter` and no other error about its value,
//! whether the block comes from a file or is built in code (issue #1458). `oce-validate`'s
//! `given_twice_tests` holds the rule itself; here both ways in give the same list.
//!
//! A file gives a parameter twice in two ways: it lists one node twice in `S231:hasParameter`, or it
//! lists two nodes whose local names are the same. A node written twice in the graph is another
//! defect, `duplicate-id`, which the reader refuses.

use super::common::*;

/// A block with Real inputs and one output.
struct Block {
    class: &'static str,
    inputs: &'static [(&'static str, ValueType)],
    output: ValueType,
}

const PULSE: Block = Block {
    class: "CDL.Logical.VariablePulse",
    inputs: &[("u", ValueType::Real)],
    output: ValueType::Boolean,
};
const SLEW: Block = Block {
    class: "CDL.Reals.LimitSlewRate",
    inputs: &[("u", ValueType::Real)],
    output: ValueType::Real,
};
const LIMITER: Block = Block {
    class: "CDL.Reals.Limiter",
    inputs: &[("u", ValueType::Real)],
    output: ValueType::Real,
};
const SUM: Block = Block {
    class: "CDL.Reals.MultiSum",
    inputs: &[("u_1", ValueType::Real), ("u_2", ValueType::Real)],
    output: ValueType::Real,
};

/// A parameter as both a document and a model hold it.
type Given = (&'static str, Value);

fn real(name: &'static str, number: f64) -> Given {
    (name, Value::Real(number))
}

impl Block {
    /// A document of the block with `nodes` as its parameters: the `@id` of a node and what it holds. A
    /// node that is listed again is written once.
    fn document(&self, nodes: &[(String, Value)]) -> String {
        let reference = |id: &str| format!(r#"{{"@id":"{id}"}}"#);
        let list = |ids: Vec<String>| {
            let ids: Vec<_> = ids.iter().map(|id| reference(id)).collect();
            format!("[{}]", ids.join(","))
        };
        let port = |id: &str, side: &str, value_type: ValueType, to: Option<&str>| {
            let to = to.map(|to| format!(r#","S231:isConnectedTo":{}"#, reference(to)));
            let to = to.unwrap_or_default();
            format!(r#"{{"@id":"{id}","@type":"S231:{value_type:?}{side}"{to}}}"#)
        };
        let of = |owner: &str| {
            list(
                self.inputs
                    .iter()
                    .map(|(name, _)| format!("{owner}.{name}"))
                    .collect(),
            )
        };
        let mut graph = vec![
            format!(
                r#"{{"@id":"urn:S","@type":"S231:Block","S231:containsBlock":{},"S231:hasInput":{},"S231:hasOutput":{}}}"#,
                reference("urn:S.blk"),
                of("urn:S"),
                reference("urn:S.y")
            ),
            format!(
                r#"{{"@id":"urn:S.blk","@type":"http://example.org#Buildings.Controls.OBC.{}","S231:hasParameter":{},"S231:hasInput":{},"S231:hasOutput":{}}}"#,
                self.class,
                list(nodes.iter().map(|(id, _)| id.clone()).collect()),
                of("urn:S.blk"),
                reference("urn:S.blk.y")
            ),
            port("urn:S.blk.y", "Output", self.output, Some("urn:S.y")),
            port("urn:S.y", "Output", self.output, None),
        ];
        for (name, value_type) in self.inputs {
            let inner = format!("urn:S.blk.{name}");
            graph.push(port(
                &format!("urn:S.{name}"),
                "Input",
                *value_type,
                Some(&inner),
            ));
            graph.push(port(&inner, "Input", *value_type, None));
        }
        let mut written = Vec::new();
        for (id, value) in nodes {
            if written.contains(&id) {
                continue;
            }
            written.push(id);
            let literal = match value {
                Value::Real(number) => format!("{number:?}"),
                Value::Integer(number) => number.to_string(),
                other => panic!("{other:?}"),
            };
            graph.push(format!(r#"{{"@id":"{id}","S231:value":{literal}}}"#));
        }
        format!(
            r#"{{"@context":{{"S231":"http://data.ashrae.org/S231#"}},"@graph":[{}]}}"#,
            graph.join(",")
        )
    }

    /// The codes of a file whose block has `given`. A name that comes again with the same value is the same
    /// node listed again, and one with another value is a second node with that local name.
    fn read(&self, given: &[Given]) -> Vec<&'static str> {
        let nodes = given.iter().map(|(name, value)| {
            let same = given.iter().filter(|(other, _)| other == name);
            let first = same.clone().next().expect("itself");
            let owner = if first.1.bit_eq(value) {
                "urn:S.blk"
            } else {
                "urn:S.other"
            };
            (format!("{owner}.{name}"), value.clone())
        });
        let document = self.document(&nodes.collect::<Vec<_>>());
        codes(Engine::new().load_cxf(document.as_bytes()).map(|_| ()))
    }

    /// The codes of the same block built in code.
    fn built(&self, given: &[Given]) -> Vec<&'static str> {
        let mut builder = Mb::new();
        let inputs: Vec<_> = self
            .inputs
            .iter()
            .map(|(_, value_type)| *value_type)
            .collect();
        let given = given.iter();
        let params = given.map(|(name, value)| (Arc::from(*name), value.clone()));
        let (_, inputs, _) = builder.block(self.class, &inputs, &[self.output], params.collect());
        let mut model = builder.finish();
        model.external_inputs = inputs;
        codes(Engine::new().build_model_in_memory(model, None))
    }

    /// The codes of the block with `given`, the same whichever way it comes.
    fn codes(&self, given: &[Given]) -> Vec<&'static str> {
        let read = self.read(given);
        assert_eq!(read, self.built(given), "{} {given:?}", self.class);
        read
    }
}

/// The code of each error, in the order of the report.
fn codes(outcome: Result<(), OcError>) -> Vec<&'static str> {
    let error = outcome.err();
    let found = error.iter().flat_map(|error| error.diagnostics());
    found.map(|found| found.code.as_str()).collect()
}

const TWICE: &str = "duplicate-parameter";

/// The three cases of the issue, and a fourth: the parameter is compared with another one.
#[test]
fn a_file_and_a_model_built_in_code_have_the_same_one_finding() {
    let period = || real("period", 4.0);
    let cases = [
        (
            PULSE,
            period(),
            real("minTruFalHol", 1e308),
            "non-finite-parameter",
            0.5,
        ),
        (
            PULSE,
            period(),
            real("minTruFalHol", -1.0),
            "parameter-out-of-range",
            0.5,
        ),
        (
            SLEW,
            real("fallingSlewRate", -1.0),
            real("raisingSlewRate", 1e308),
            "non-finite-parameter",
            1.0,
        ),
        (
            LIMITER,
            real("uMin", 3.0),
            real("uMax", 1.0),
            "parameter-out-of-range",
            4.0,
        ),
    ];
    for (block, beside, wrong, code, sound) in cases {
        assert_eq!(block.codes(&[beside.clone(), wrong.clone()]), [code]);
        // One node listed twice.
        let listed_twice = [beside.clone(), wrong.clone(), wrong.clone()];
        assert_eq!(block.codes(&listed_twice), [TWICE]);
        // Two nodes of the same local name, in both orders. Each value alone is judged as before.
        let sound = real(wrong.0, sound);
        assert_eq!(block.codes(&[beside.clone(), sound.clone()]), [""; 0]);
        for pair in [[wrong.clone(), sound.clone()], [sound, wrong]] {
            let [first, second] = pair;
            assert_eq!(block.codes(&[beside.clone(), first, second]), [TWICE]);
        }
    }
}

/// An error about another parameter of the block stays.
#[test]
fn an_error_about_another_parameter_stays_in_a_file_too() {
    let hold = || real("minTruFalHol", -1.0);
    let found = PULSE.codes(&[real("period", 4.0), real("deltaU", -1.0), hold(), hold()]);
    assert_eq!(found, [TWICE, "parameter-out-of-range"]);
}

/// Where the length is given twice, no element is refused as past it.
#[test]
fn a_length_that_a_file_gives_twice_refuses_no_element() {
    let elements = [real("k_1", 1.0), real("k_2", 1.0), real("k_3", 1.0)];
    let with = |lengths: &[i64]| {
        let lengths = lengths.iter().map(|n| ("nin", Value::Integer(*n)));
        SUM.codes(&elements.iter().cloned().chain(lengths).collect::<Vec<_>>())
    };
    assert_eq!(with(&[2]), ["parameter-out-of-range"], "`k_3` is past two");
    assert_eq!(with(&[2, 2]), [TWICE]);
}
