//! The continuous-loop refusal of issue #1208 (`docs/design/block-wise-hold.md` §8): which
//! feedback loops BUILD refuses as continuous, which still load, which rule fires first, and what
//! the refusal names.

use super::*;

use crate::MAX_CONTINUOUS_LOOP_MEMBERS;

/// What BUILD makes of a model.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Verdict {
    Loads,
    Algebraic,
    Continuous,
}

fn verdict(b: &ModelBuilder) -> Verdict {
    match compile(&b.model, &b.blocks) {
        Ok(_) => Verdict::Loads,
        Err(BuildError::AlgebraicLoop { .. }) => Verdict::Algebraic,
        Err(BuildError::ContinuousLoop { .. }) => Verdict::Continuous,
        Err(other) => panic!("unexpected refusal {other:?}"),
    }
}

fn continuous_loop(b: &ModelBuilder) -> (Vec<String>, usize, Vec<String>) {
    match compile(&b.model, &b.blocks) {
        Err(BuildError::ContinuousLoop {
            members,
            cycle_len,
            state_edges,
        }) => (
            members.into_iter().map(|m| m.0).collect(),
            cycle_len,
            state_edges.into_iter().map(|m| m.0).collect(),
        ),
        other => panic!("expected a continuous loop, got {other:?}"),
    }
}

/// The port of `class` called `name`, as `(direction is input, index)`.
fn port(class: &str, name: &str) -> (bool, usize) {
    let names = oce_blocks::port_names::port_names(class).expect("class has port names");
    if let Some(index) = names.inputs.iter().position(|n| *n == name) {
        return (true, index);
    }
    let index = names.outputs.iter().position(|n| *n == name);
    (
        false,
        index.unwrap_or_else(|| panic!("{class} has no port {name}")),
    )
}

/// Add `class` with `params` and drive every input not in `left_open` from a constant of its
/// kind. Returns the block id and its connectors.
fn block_with_constants(
    b: &mut ModelBuilder,
    class: &str,
    params: &[(&str, Value)],
    left_open: &[&str],
) -> (BlockId, Vec<ConnectorId>, Vec<ConnectorId>) {
    let (id, inputs, outputs) = b.block_real(make(class, params));
    let open: Vec<usize> = left_open.iter().map(|name| port(class, name).1).collect();
    for (index, &input) in inputs.iter().enumerate() {
        if open.contains(&index) {
            continue;
        }
        let (source, k) = match b.model.connectors[input.0 as usize].value_type {
            ValueType::Real => ("CDL.Reals.Sources.Constant", Value::Real(1.0)),
            ValueType::Boolean => ("CDL.Logical.Sources.Constant", Value::Boolean(false)),
            ValueType::Integer => ("CDL.Integers.Sources.Constant", Value::Integer(0)),
            other => panic!("no constant for {other:?}"),
        };
        let (_, _, out) = b.block_real(make(source, &[("k", k)]));
        b.connect(out[0], input);
    }
    (id, inputs, outputs)
}

/// An `IntegratorWithReset` with its reset inputs on constants; `u` is left open.
fn integrator(b: &mut ModelBuilder) -> (BlockId, ConnectorId, ConnectorId) {
    let (id, inputs, outputs) =
        block_with_constants(b, "CDL.Reals.IntegratorWithReset", &[], &["u"]);
    (id, inputs[0], outputs[0])
}

/// A one-input, one-output block with no constants; returns its `u` and `y`.
fn single(
    b: &mut ModelBuilder,
    class: &str,
    params: &[(&str, Value)],
) -> (ConnectorId, ConnectorId) {
    let (_, inputs, outputs) = b.block_real(make(class, params));
    (inputs[0], outputs[0])
}

fn gain(b: &mut ModelBuilder) -> (ConnectorId, ConnectorId) {
    single(
        b,
        "CDL.Reals.MultiplyByParameter",
        &[("k", Value::Real(-0.5))],
    )
}

/// The rendering of an unnamed connector or block, as `connector_path` and `block_path` give it.
fn connector_name(b: &ModelBuilder, c: ConnectorId) -> String {
    let connector = &b.model.connectors[c.0 as usize];
    let class = &b.model.blocks[connector.block.0 as usize].class_iri;
    let dir = if connector.dir == Dir::In {
        "in"
    } else {
        "out"
    };
    format!("{class}#b{}.{dir}#c{}", connector.block.0, c.0)
}

fn block_name(b: &ModelBuilder, block: BlockId) -> String {
    format!(
        "{}#b{}",
        b.model.blocks[block.0 as usize].class_iri, block.0
    )
}

/// One row of the class table: a continuous class, its parameters, the ports a loop joins, what
/// a loop through it alone is refused as, and what a loop through it and an integrator is.
struct ClassCase {
    class: &'static str,
    params: Vec<(&'static str, Value)>,
    into: &'static str,
    from: &'static str,
    alone: Verdict,
    with_integrator: Verdict,
}

fn case(
    class: &'static str,
    params: Vec<(&'static str, Value)>,
    into: &'static str,
    from: &'static str,
    alone: Verdict,
    with_integrator: Verdict,
) -> ClassCase {
    ClassCase {
        class,
        params,
        into,
        from,
        alone,
        with_integrator,
    }
}

fn class_cases() -> Vec<ClassCase> {
    use Verdict::{Algebraic, Continuous, Loads};
    vec![
        case(
            "CDL.Reals.IntegratorWithReset",
            vec![],
            "u",
            "y",
            Continuous,
            Continuous,
        ),
        // Declares `u → y` feedthrough until its block-wise hold lands (`FT-EXTRA`), so the
        // algebraic-loop check, which runs first, refuses a loop through it alone.
        case(
            "CDL.Reals.MovingAverage",
            vec![("delta", Value::Real(60.0))],
            "u",
            "y",
            Algebraic,
            Continuous,
        ),
        case("CDL.Reals.PID", vec![], "u_m", "y", Algebraic, Continuous),
        case(
            "CDL.Reals.PIDWithReset",
            vec![],
            "u_m",
            "y",
            Algebraic,
            Continuous,
        ),
        case(
            "CDL.Reals.Derivative",
            vec![],
            "u",
            "y",
            Algebraic,
            Continuous,
        ),
        // An enabled `LimitSlewRate` keeps its feedthrough edge and has no state edge (ruled).
        case(
            "CDL.Reals.LimitSlewRate",
            vec![],
            "u",
            "y",
            Algebraic,
            Continuous,
        ),
        case("CDL.Reals.Ramp", vec![], "u", "y", Algebraic, Continuous),
        // Its `u` is Boolean: the loop leaves the Real graph at the comparison feeding it.
        case(
            "CDL.Logical.TimerAccumulating",
            vec![],
            "u",
            "y",
            Algebraic,
            Loads,
        ),
    ]
}

/// `case`'s block in a loop with nothing else continuous: its output back to its input through a
/// gain, or for a Boolean input through a `GreaterThreshold`.
fn loop_alone(case: &ClassCase) -> ModelBuilder {
    let mut b = ModelBuilder::default();
    let (_, inputs, outputs) = block_with_constants(&mut b, case.class, &case.params, &[case.into]);
    let into = inputs[port(case.class, case.into).1];
    let from = outputs[port(case.class, case.from).1];
    let (u, y) = if b.model.connectors[into.0 as usize].value_type == ValueType::Boolean {
        single(
            &mut b,
            "CDL.Reals.GreaterThreshold",
            &[("t", Value::Real(1.0))],
        )
    } else {
        gain(&mut b)
    };
    b.connect(from, u);
    b.connect(y, into);
    b
}

/// `case`'s block and an integrator in one loop: the integrator's `y` into the block, the
/// block's output into the integrator's `u`.
fn loop_with_integrator(case: &ClassCase) -> ModelBuilder {
    let mut b = ModelBuilder::default();
    let (_, int_u, int_y) = integrator(&mut b);
    let (_, inputs, outputs) = block_with_constants(&mut b, case.class, &case.params, &[case.into]);
    let into = inputs[port(case.class, case.into).1];
    let from = outputs[port(case.class, case.from).1];
    if b.model.connectors[into.0 as usize].value_type == ValueType::Boolean {
        let (u, y) = single(
            &mut b,
            "CDL.Reals.GreaterThreshold",
            &[("t", Value::Real(1.0))],
        );
        b.connect(int_y, u);
        b.connect(y, into);
    } else {
        b.connect(int_y, into);
    }
    b.connect(from, int_u);
    b
}

#[test]
fn each_continuous_class_in_a_loop_is_refused_by_the_rule_the_note_assigns() {
    for case in class_cases() {
        assert_eq!(
            verdict(&loop_alone(&case)),
            case.alone,
            "{} alone",
            case.class
        );
        assert_eq!(
            verdict(&loop_with_integrator(&case)),
            case.with_integrator,
            "{} with an integrator",
            case.class
        );
    }
}

#[test]
fn an_integrator_fed_back_through_a_gain_is_refused_naming_the_cycle_and_its_state_edge() {
    let mut b = ModelBuilder::default();
    let (id, u, y) = integrator(&mut b);
    let (gain_u, gain_y) = gain(&mut b);
    b.connect(y, gain_u);
    b.connect(gain_y, u);
    let (members, cycle_len, state_edges) = continuous_loop(&b);
    let expected: Vec<String> = [u, y, gain_u, gain_y]
        .iter()
        .map(|&c| connector_name(&b, c))
        .collect();
    assert_eq!(members, expected);
    assert_eq!(cycle_len, 4);
    assert_eq!(state_edges, [block_name(&b, id)]);

    let err = compile(&b.model, &b.blocks).unwrap_err().to_string();
    for needle in [
        "continuous loop detected: a cycle of 4 connector(s)",
        "The model is CDL-legal",
        "does not yet solve loops closed through continuous blocks",
        "insert a CDL.Discrete.UnitDelay or a sampler",
        "Cycle members (4 of 4 listed)",
    ] {
        assert!(err.contains(needle), "{needle:?} missing from {err}");
    }
}

#[test]
fn an_integrator_fed_straight_back_into_itself_is_a_two_member_continuous_loop() {
    let mut b = ModelBuilder::default();
    let (id, u, y) = integrator(&mut b);
    b.connect(y, u);
    let (members, cycle_len, state_edges) = continuous_loop(&b);
    assert_eq!(members, [connector_name(&b, u), connector_name(&b, y)]);
    assert_eq!(cycle_len, 2);
    assert_eq!(state_edges, [block_name(&b, id)]);
}

#[test]
fn a_loop_through_two_integrators_names_both_state_edges_in_cycle_order() {
    let mut b = ModelBuilder::default();
    let (first, u1, y1) = integrator(&mut b);
    let (second, u2, y2) = integrator(&mut b);
    b.connect(y1, u2);
    b.connect(y2, u1);
    let (members, cycle_len, state_edges) = continuous_loop(&b);
    let expected: Vec<String> = [u1, y1, u2, y2]
        .iter()
        .map(|&c| connector_name(&b, c))
        .collect();
    assert_eq!(members, expected);
    assert_eq!(cycle_len, 4);
    assert_eq!(state_edges, [block_name(&b, first), block_name(&b, second)]);
}

#[test]
fn a_loop_of_an_integrator_and_algebraic_blocks_is_continuous_and_takes_the_shortest_way_back() {
    // `int.y` reaches `add.u1` directly and `add.u2` through two gains; `add.y` drives `int.u`.
    let mut b = ModelBuilder::default();
    let (_, u, y) = integrator(&mut b);
    let (_, add_in, add_out) = b.block_real(make("CDL.Reals.Add", &[]));
    let (g1_u, g1_y) = gain(&mut b);
    let (g2_u, g2_y) = gain(&mut b);
    b.connect(y, g1_u);
    b.connect(g1_y, g2_u);
    b.connect(g2_y, add_in[1]);
    b.connect(y, add_in[0]);
    b.connect(add_out[0], u);
    let (members, cycle_len, _) = continuous_loop(&b);
    let expected: Vec<String> = [u, y, add_in[0], add_out[0]]
        .iter()
        .map(|&c| connector_name(&b, c))
        .collect();
    assert_eq!(members, expected);
    assert_eq!(cycle_len, 4);
}

#[test]
fn an_algebraic_loop_beside_a_continuous_loop_is_refused_as_algebraic_first() {
    let mut b = ModelBuilder::default();
    let (_, u, y) = integrator(&mut b);
    let (g_u, g_y) = gain(&mut b);
    b.connect(y, g_u);
    b.connect(g_y, u);
    assert_eq!(verdict(&b), Verdict::Continuous);
    let (a_u, a_y) = gain(&mut b);
    let (c_u, c_y) = gain(&mut b);
    b.connect(a_y, c_u);
    b.connect(c_y, a_u);
    assert_eq!(verdict(&b), Verdict::Algebraic);
}

/// An integrator fed back through a gain and `breaker` (a one-input class) between them.
fn integrator_loop_through(breaker: &str, params: &[(&str, Value)]) -> ModelBuilder {
    let mut b = ModelBuilder::default();
    let (_, u, y) = integrator(&mut b);
    let (cut_u, cut_y) = single(&mut b, breaker, params);
    let (g_u, g_y) = gain(&mut b);
    b.connect(y, cut_u);
    b.connect(cut_y, g_u);
    b.connect(g_y, u);
    b
}

#[test]
fn the_same_loop_through_a_unit_delay_or_a_sampled_block_loads() {
    let period = [("samplePeriod", Value::Real(1.0))];
    for breaker in [
        "CDL.Discrete.UnitDelay",
        "CDL.Discrete.ZeroOrderHold",
        "CDL.Discrete.Sampler",
        "CDL.Discrete.FirstOrderHold",
    ] {
        let b = integrator_loop_through(breaker, &period);
        assert_eq!(verdict(&b), Verdict::Loads, "{breaker}");
    }
    // The triggered classes, each trigger on a constant. `TriggeredMax` and
    // `TriggeredMovingMean` declare `u → y` as feedthrough, a sample at the trigger, which the
    // `CDL.Discrete` rule leaves out of the graph.
    for (breaker, params) in [
        ("CDL.Discrete.TriggeredSampler", vec![]),
        ("CDL.Discrete.TriggeredMax", vec![]),
        (
            "CDL.Discrete.TriggeredMovingMean",
            vec![("n", Value::Integer(3))],
        ),
    ] {
        let mut b = ModelBuilder::default();
        let (_, u, y) = integrator(&mut b);
        let (_, inputs, outputs) = block_with_constants(&mut b, breaker, &params, &["u"]);
        b.connect(y, inputs[0]);
        b.connect(outputs[0], u);
        assert_eq!(verdict(&b), Verdict::Loads, "{breaker}");
    }
    // And the control: the same loop through a plain gain instead.
    let b = integrator_loop_through("CDL.Reals.MultiplyByParameter", &[("k", Value::Real(2.0))]);
    assert_eq!(verdict(&b), Verdict::Continuous);
}

#[test]
fn a_loop_through_a_moving_average_and_an_integrator_names_both_state_edges() {
    let mut b = ModelBuilder::default();
    let (int, u, y) = integrator(&mut b);
    let (ma, ma_in, ma_out) = b.block_real(make(
        "CDL.Reals.MovingAverage",
        &[("delta", Value::Real(60.0))],
    ));
    b.connect(y, ma_in[0]);
    b.connect(ma_out[0], u);
    let (_, _, state_edges) = continuous_loop(&b);
    assert_eq!(state_edges, [block_name(&b, int), block_name(&b, ma)]);
}

/// A block of another class whose resolved signature and kind are `inner`'s, with no
/// feedthrough: the class's state edge, read from its path, is then the only way through it.
struct WithoutFeedthrough(Box<dyn Block>);

impl Block for WithoutFeedthrough {
    fn signature(&self) -> &'static BlockSignature {
        self.0.signature()
    }
    fn resolved_signature(&self) -> oce_blocks::ResolvedBlockSignature<'_> {
        self.0.resolved_signature()
    }
    fn kind(&self) -> BlockKind {
        self.0.kind()
    }
    fn feeds_through(&self, _in_idx: usize, _out_idx: usize) -> bool {
        false
    }
}

#[test]
fn a_moving_averages_state_edge_holds_once_its_feedthrough_is_gone() {
    // Today `MovingAverage` feeds `u` through to `y`, so a loop through it alone is refused as an
    // algebraic loop. Its state edge is read from the class path, not the feedthrough: without
    // the feedthrough, the same loop is a continuous loop through its state.
    let mut b = ModelBuilder::default();
    let inner = make("CDL.Reals.MovingAverage", &[("delta", Value::Real(60.0))]);
    let (ma, ma_in, ma_out) = b.block_real(Box::new(WithoutFeedthrough(inner)));
    let (g_u, g_y) = gain(&mut b);
    b.connect(ma_out[0], g_u);
    b.connect(g_y, ma_in[0]);
    let (members, cycle_len, state_edges) = continuous_loop(&b);
    let expected: Vec<String> = [ma_in[0], ma_out[0], g_u, g_y]
        .iter()
        .map(|&c| connector_name(&b, c))
        .collect();
    assert_eq!((members, cycle_len), (expected, 4));
    assert_eq!(state_edges, [block_name(&b, ma)]);
}

#[test]
fn a_loop_into_another_integrators_reset_value_is_continuous_though_read_only_at_a_trigger() {
    // `y_reset_in → y` is declared feedthrough, the value `y` takes at a reset, so §8 counts it
    // whenever the trigger fires or not. The loop closes through the first integrator's state.
    let mut b = ModelBuilder::default();
    let (first, u, y) = integrator(&mut b);
    let (_, inputs, outputs) = block_with_constants(
        &mut b,
        "CDL.Reals.IntegratorWithReset",
        &[],
        &["y_reset_in"],
    );
    let reset_value = inputs[port("CDL.Reals.IntegratorWithReset", "y_reset_in").1];
    b.connect(y, reset_value);
    b.connect(outputs[0], u);
    let (members, cycle_len, state_edges) = continuous_loop(&b);
    let expected: Vec<String> = [u, y, reset_value, outputs[0]]
        .iter()
        .map(|&c| connector_name(&b, c))
        .collect();
    assert_eq!((members, cycle_len), (expected, 4));
    assert_eq!(state_edges, [block_name(&b, first)]);
    // An integrator's own `y` into its own `y_reset_in` closes through feedthrough alone.
    let mut b = ModelBuilder::default();
    let (_, inputs, outputs) = block_with_constants(
        &mut b,
        "CDL.Reals.IntegratorWithReset",
        &[],
        &["y_reset_in"],
    );
    b.connect(outputs[0], inputs[1]);
    assert_eq!(verdict(&b), Verdict::Algebraic);
}

#[test]
fn a_loop_that_leaves_the_real_connectors_and_comes_back_loads() {
    // Through a comparison and `BooleanToReal`, or `RealToInteger` and `IntegerToReal`: the
    // Boolean or Integer connector between them carries no edge.
    for path in [
        [
            "CDL.Reals.GreaterThreshold",
            "CDL.Conversions.BooleanToReal",
        ],
        [
            "CDL.Conversions.RealToInteger",
            "CDL.Conversions.IntegerToReal",
        ],
    ] {
        let mut b = ModelBuilder::default();
        let (_, u, y) = integrator(&mut b);
        let (out_u, out_y) = single(&mut b, path[0], &[]);
        let (back_u, back_y) = single(&mut b, path[1], &[]);
        b.connect(y, out_u);
        b.connect(out_y, back_u);
        b.connect(back_y, u);
        assert_eq!(verdict(&b), Verdict::Loads, "{path:?}");
    }
}

/// `n` integrator-and-gain pairs in one ring, the reset inputs of each on shared constants.
fn ring(n: usize) -> (ModelBuilder, Vec<(BlockId, ConnectorId, ConnectorId)>) {
    let mut b = ModelBuilder::default();
    let (_, _, zero) = b.block_real(make(
        "CDL.Reals.Sources.Constant",
        &[("k", Value::Real(0.0))],
    ));
    let (_, _, off) = b.block_real(make(
        "CDL.Logical.Sources.Constant",
        &[("k", Value::Boolean(false))],
    ));
    let mut pairs = Vec::with_capacity(n);
    for _ in 0..n {
        let (id, inputs, outputs) = b.block_real(make("CDL.Reals.IntegratorWithReset", &[]));
        b.connect(zero[0], inputs[1]);
        b.connect(off[0], inputs[2]);
        let (g_u, g_y) = gain(&mut b);
        b.connect(outputs[0], g_u);
        pairs.push((id, inputs[0], g_y));
    }
    for k in 0..n {
        let into = pairs[(k + 1) % n].1;
        b.connect(pairs[k].2, into);
    }
    (b, pairs)
}

#[test]
fn a_long_cycle_is_named_by_its_first_members_and_its_length() {
    let (b, pairs) = ring(100);
    let (members, cycle_len, state_edges) = continuous_loop(&b);
    assert_eq!(cycle_len, 400);
    assert_eq!(members.len(), MAX_CONTINUOUS_LOOP_MEMBERS);
    // From the first integrator's `u`, around the ring: u, y, gain u, gain y per pair.
    let first = &b.model.blocks[pairs[0].0.0 as usize];
    assert_eq!(members[0], connector_name(&b, first.inputs[0]));
    assert_eq!(members[1], connector_name(&b, first.outputs[0]));
    assert_eq!(members[4], connector_name(&b, pairs[1].1));
    let named: Vec<String> = pairs[..MAX_CONTINUOUS_LOOP_MEMBERS / 4]
        .iter()
        .map(|&(id, _, _)| block_name(&b, id))
        .collect();
    assert_eq!(state_edges, named);
    let message = compile(&b.model, &b.blocks).unwrap_err().to_string();
    assert!(message.contains("(32 of 400 listed)"), "{message}");
    // The message holds the listed members only, so it does not grow with the ring.
    let (big, _) = ring(5_000);
    let big_message = compile(&big.model, &big.blocks).unwrap_err().to_string();
    assert!(
        big_message.contains("(32 of 20000 listed)"),
        "{big_message}"
    );
    assert!(
        big_message.len() < message.len() + 64,
        "{}",
        big_message.len()
    );
}

#[test]
fn the_named_cycle_does_not_depend_on_the_order_connections_are_stored_in() {
    let (b, _) = ring(20);
    let first = compile(&b.model, &b.blocks).unwrap_err().to_string();
    let again = compile(&b.model, &b.blocks).unwrap_err().to_string();
    assert_eq!(first, again);
    let (mut reversed, _) = ring(20);
    reversed.model.connections.reverse();
    assert_eq!(
        compile(&reversed.model, &reversed.blocks)
            .unwrap_err()
            .to_string(),
        first
    );
    let (mut rotated, _) = ring(20);
    rotated.model.connections.rotate_left(7);
    assert_eq!(
        compile(&rotated.model, &rotated.blocks)
            .unwrap_err()
            .to_string(),
        first
    );
}

#[test]
fn of_two_loops_the_one_through_the_block_first_in_declaration_order_is_named() {
    let mut b = ModelBuilder::default();
    let (first, u1, y1) = integrator(&mut b);
    let (g1_u, g1_y) = gain(&mut b);
    b.connect(y1, g1_u);
    b.connect(g1_y, u1);
    let (second, u2, y2) = integrator(&mut b);
    let (g2_u, g2_y) = gain(&mut b);
    b.connect(y2, g2_u);
    b.connect(g2_y, u2);
    assert_eq!(continuous_loop(&b).2, [block_name(&b, first)]);
    // Swap the two integrators' declaration order: the other loop is named.
    let (a, c) = (first.0 as usize, second.0 as usize);
    let (da, dc) = (b.model.blocks[a].decl_order, b.model.blocks[c].decl_order);
    b.model.blocks[a].decl_order = dc;
    b.model.blocks[c].decl_order = da;
    assert_eq!(continuous_loop(&b).2, [block_name(&b, second)]);
}

#[test]
fn an_open_chain_of_continuous_blocks_loads() {
    let mut b = ModelBuilder::default();
    let mut previous = None;
    for _ in 0..10 {
        let (_, u, y) = integrator(&mut b);
        match previous {
            Some(y_before) => b.connect(y_before, u),
            None => {
                let (_, _, source) = b.block_real(make(
                    "CDL.Reals.Sources.Constant",
                    &[("k", Value::Real(1.0))],
                ));
                b.connect(source[0], u);
            }
        }
        previous = Some(y);
    }
    assert_eq!(verdict(&b), Verdict::Loads);
}

#[test]
fn a_loop_through_array_ports_is_refused_through_the_element_it_uses() {
    // `int.y → rep.u`, `rep.y[3] → sum.u[2]`, `sum.y → int.u`: the loop runs through one element
    // of each array port, the other sum elements on constants and the other replicas unread.
    let mut b = ModelBuilder::default();
    let (_, u, y) = integrator(&mut b);
    let (_, rep_in, rep_out) = b.block_real(make(
        "CDL.Routing.RealScalarReplicator",
        &[("nout", Value::Integer(3))],
    ));
    let (_, sum_in, sum_out) =
        b.block_real(make("CDL.Reals.MultiSum", &[("nin", Value::Integer(3))]));
    for &element in &[sum_in[0], sum_in[2]] {
        let (_, _, k) = b.block_real(make(
            "CDL.Reals.Sources.Constant",
            &[("k", Value::Real(1.0))],
        ));
        b.connect(k[0], element);
    }
    b.connect(y, rep_in[0]);
    b.connect(rep_out[2], sum_in[1]);
    b.connect(sum_out[0], u);
    let (members, cycle_len, _) = continuous_loop(&b);
    let expected: Vec<String> = [u, y, rep_in[0], rep_out[2], sum_in[1], sum_out[0]]
        .iter()
        .map(|&c| connector_name(&b, c))
        .collect();
    assert_eq!(members, expected);
    assert_eq!(cycle_len, 6);
    // Through a unit delay on the array path instead, it loads.
    let mut b = ModelBuilder::default();
    let (_, u, y) = integrator(&mut b);
    let (_, rep_in, rep_out) = b.block_real(make(
        "CDL.Routing.RealScalarReplicator",
        &[("nout", Value::Integer(2))],
    ));
    let (delay_u, delay_y) = single(
        &mut b,
        "CDL.Discrete.UnitDelay",
        &[("samplePeriod", Value::Real(1.0))],
    );
    b.connect(y, rep_in[0]);
    b.connect(rep_out[1], delay_u);
    b.connect(delay_y, u);
    assert_eq!(verdict(&b), Verdict::Loads);
}
