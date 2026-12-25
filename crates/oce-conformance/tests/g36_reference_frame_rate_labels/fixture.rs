//! The connections and PI blocks of a G36 CXF fixture.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use serde_json::Value;

use super::read_json;

const SIMPLE_CONTROLLER: &str = "Buildings.Controls.OBC.CDL.Types.SimpleController.";

/// Classes whose Real output moves between frames while every input holds, besides the integrating
/// `PID` and `PIDWithReset`.
const MOVING_OUTPUTS: [&str; 11] = [
    "Buildings.Controls.OBC.CDL.Discrete.FirstOrderHold",
    "Buildings.Controls.OBC.CDL.Logical.Timer",
    "Buildings.Controls.OBC.CDL.Logical.TimerAccumulating",
    "Buildings.Controls.OBC.CDL.Reals.Derivative",
    "Buildings.Controls.OBC.CDL.Reals.IntegratorWithReset",
    "Buildings.Controls.OBC.CDL.Reals.LimitSlewRate",
    "Buildings.Controls.OBC.CDL.Reals.MovingAverage",
    "Buildings.Controls.OBC.CDL.Reals.Ramp",
    "Buildings.Controls.OBC.CDL.Reals.Sources.CivilTime",
    "Buildings.Controls.OBC.CDL.Reals.Sources.Ramp",
    "Buildings.Controls.OBC.CDL.Reals.Sources.Sin",
];

/// One integrating PI block in a fixture.
pub(super) struct IntegratingPi {
    pub(super) block: String,
    pub(super) ratio: f64,
    /// Last segments of the classes that move this PI's error between frames.
    pub(super) moving_error: BTreeSet<String>,
    pub(super) reached_outputs: BTreeSet<String>,
}

fn as_list(value: &Value) -> Vec<&Value> {
    match value {
        Value::Null => Vec::new(),
        Value::Array(items) => items.iter().collect(),
        item => vec![item],
    }
}

fn parent(id: &str) -> Option<&str> {
    let (scope, _) = id.rsplit_once('.')?;
    scope.contains('#').then_some(scope)
}

fn type_name(node: &Value) -> &str {
    node["@type"].as_str().unwrap_or("")
}

/// A parameter value: a number, or a `SimpleController` literal.
#[derive(Debug, PartialEq)]
enum Resolved {
    Number(f64),
    Controller(String),
}

pub(super) struct Fixture {
    pub(super) scenario: String,
    root: String,
    nodes: BTreeMap<String, Value>,
    edges: BTreeMap<String, Vec<String>>,
}

impl Fixture {
    pub(super) fn load(path: &Path) -> Self {
        let document = read_json(path);
        let graph = document["@graph"].as_array().expect("fixture graph");
        let scenario = path
            .file_stem()
            .and_then(|stem| stem.to_str())
            .expect("fixture name")
            .to_string();
        let root = graph[0]["@id"].as_str().expect("root id").to_string();
        assert_eq!(
            graph[0]["S231:label"],
            scenario,
            "{} must start with its root block",
            path.display()
        );
        let mut nodes = BTreeMap::new();
        let mut edges: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for node in graph {
            let Some(id) = node["@id"].as_str() else {
                continue;
            };
            for target in as_list(&node["S231:isConnectedTo"]) {
                let target = target["@id"].as_str().expect("connection target id");
                edges
                    .entry(id.to_string())
                    .or_default()
                    .push(target.to_string());
            }
            nodes.insert(id.to_string(), node.clone());
        }
        Self {
            scenario,
            root,
            nodes,
            edges,
        }
    }

    /// Resolve `block.name`, following name references outward through enclosing scopes.
    fn parameter(&self, block: &str, name: &str) -> Option<Resolved> {
        let mut node = self.nodes.get(&format!("{block}.{name}"))?;
        for _ in 0..16 {
            let value = &node["S231:value"];
            let text = value
                .as_str()
                .or_else(|| value["@value"].as_str())
                .unwrap_or_else(|| panic!("{}.{name} has no value", block));
            if let Ok(number) = text.parse::<f64>() {
                return Some(Resolved::Number(number));
            }
            if let Some(literal) = text.strip_prefix(SIMPLE_CONTROLLER) {
                return Some(Resolved::Controller(literal.to_string()));
            }
            // Search the parameter's own scope (its siblings) and then each enclosing scope,
            // never matching the parameter itself (a block's `k` bound to an outer `k`).
            let id = node["@id"].as_str().expect("parameter id");
            let mut scope = parent(id);
            let mut found = None;
            while let Some(candidate) = scope {
                let target_id = format!("{candidate}.{text}");
                if target_id != id
                    && let Some(target) = self.nodes.get(&target_id)
                {
                    found = Some(target);
                    break;
                }
                scope = parent(candidate);
            }
            node = found.unwrap_or_else(|| {
                panic!(
                    "{}: unresolvable parameter reference `{text}` for {block}.{name}",
                    self.scenario
                )
            });
        }
        panic!(
            "{}: parameter chain for {block}.{name} is too deep",
            self.scenario
        )
    }

    fn connectors_of(&self, block: &str, kind: &str) -> Vec<String> {
        let prefix = format!("{block}.");
        self.nodes
            .iter()
            .filter(|(id, node)| {
                id.strip_prefix(&prefix)
                    .is_some_and(|rest| !rest.contains('.'))
                    && type_name(node).ends_with(kind)
            })
            .map(|(id, _)| id.clone())
            .collect()
    }

    fn outputs_of(&self, block: &str) -> Vec<String> {
        self.connectors_of(block, "Output")
    }

    fn real_inputs_of(&self, block: &str) -> Vec<String> {
        self.connectors_of(block, "RealInput")
    }

    /// Root output names reachable from `block`'s outputs through connections and blocks.
    fn reached_root_outputs(&self, block: &str) -> BTreeSet<String> {
        let mut stack = self.outputs_of(block);
        let mut seen = BTreeSet::new();
        let mut reached = BTreeSet::new();
        while let Some(connector) = stack.pop() {
            if !seen.insert(connector.clone()) {
                continue;
            }
            let node = self.nodes.get(&connector);
            let kind = node.map_or("", type_name);
            let owner = parent(&connector).unwrap_or("");
            if owner == self.root && kind.ends_with("Output") {
                reached.insert(connector[self.root.len() + 1..].to_string());
            }
            if owner != self.root && kind.ends_with("Input") {
                stack.extend(self.outputs_of(owner));
            }
            stack.extend(self.edges.get(&connector).into_iter().flatten().cloned());
        }
        reached
    }

    /// Whether `block` is a `PID` or `PIDWithReset` whose controller type integrates.
    fn integrates(&self, block: &str) -> bool {
        let kind = self.nodes.get(block).map_or("", type_name);
        if !(kind.ends_with("CDL.Reals.PID") || kind.ends_with("CDL.Reals.PIDWithReset")) {
            return false;
        }
        let controller = match self.parameter(block, "controllerType") {
            None => "PI".to_string(),
            Some(Resolved::Controller(literal)) => literal,
            Some(other) => panic!("{block} controllerType resolved to {other:?}"),
        };
        if matches!(controller.as_str(), "PI" | "PID") {
            return true;
        }
        assert!(
            matches!(controller.as_str(), "P" | "PD"),
            "{block}: unrecognised controllerType {controller}"
        );
        false
    }

    /// Last segments of the classes whose moving outputs reach `block`'s `u_s` or `u_m` through
    /// connections and Real inputs of blocks. The walk ends at a moving output.
    fn moving_error_sources(&self, block: &str) -> BTreeSet<String> {
        let mut feeds: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
        for (from, targets) in &self.edges {
            for target in targets {
                feeds.entry(target).or_default().push(from);
            }
        }
        let mut stack = vec![format!("{block}.u_s"), format!("{block}.u_m")];
        for input in &stack {
            assert!(self.nodes.contains_key(input), "fixture has no {input}");
        }
        let mut seen = BTreeSet::new();
        let mut moving = BTreeSet::new();
        while let Some(connector) = stack.pop() {
            if !seen.insert(connector.clone()) {
                continue;
            }
            let kind = self.nodes.get(&connector).map_or("", type_name);
            let owner = parent(&connector).unwrap_or("");
            if owner != self.root && kind.ends_with("RealOutput") {
                let class = self.nodes.get(owner).map_or("", type_name);
                let class = class.split_once('#').map_or(class, |(_, name)| name);
                if MOVING_OUTPUTS.contains(&class) || self.integrates(owner) {
                    let name = class.rsplit('.').next().expect("a class name");
                    moving.insert(name.to_string());
                } else {
                    stack.extend(self.real_inputs_of(owner));
                }
            }
            let sources = feeds.get(connector.as_str()).into_iter().flatten();
            stack.extend(sources.map(|from| (*from).to_string()));
        }
        moving
    }

    pub(super) fn integrating_pis(&self, frame_step: f64) -> Vec<IntegratingPi> {
        let mut out = Vec::new();
        for id in self.nodes.keys().filter(|id| self.integrates(id)) {
            let number = |name: &str, default: f64| match self.parameter(id, name) {
                None => default,
                Some(Resolved::Number(value)) => value,
                Some(other) => panic!("{id}.{name} resolved to {other:?}"),
            };
            let k = number("k", 1.0);
            let ti = number("Ti", 0.5);
            assert!(k > 0.0 && ti > 0.0, "{id}: non-positive k={k} or Ti={ti}");
            out.push(IntegratingPi {
                block: id.clone(),
                ratio: k * frame_step / ti,
                moving_error: self.moving_error_sources(id),
                reached_outputs: self.reached_root_outputs(id),
            });
        }
        out
    }
}
