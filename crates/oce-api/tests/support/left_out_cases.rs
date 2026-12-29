//! Every rule of a registered class that compares two parameters, with either of them left out and
//! with both left out (issue #1369). `tests/left_out_parameters.rs` gives the cases to a file and to a
//! parameter change, and `src/tests/left_out_parameter_model_tests.rs` to a model built in code, so
//! this file names nothing of the engine.

/// A value of a case.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Given {
    Real(f64),
    Integer(i64),
    Boolean(bool),
    /// A member of `CDL.Types.Extrapolation`, with its ordinal.
    Extrapolation(&'static str, u32),
    /// A member of `CDL.Types.SimpleController`, with its ordinal.
    Controller(&'static str, u32),
}

/// What a change from the sound values of a case to its own does.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Change {
    /// It gets the findings of a load.
    AsALoad,
    /// It needs a reload, because the parameter sets the block's ports.
    Reload,
    /// There is no engine to change: a parameter left out is required.
    NoEngine,
}

/// One block that gives some of the parameters that a rule compares.
pub(crate) struct Case {
    /// Each parameter with a sound value and with the value of the case.
    pub(crate) given: Vec<(&'static str, Given, Given)>,
    /// The findings of the load gate, as `severity code`, in order.
    pub(crate) load: Vec<&'static str>,
    /// Whether the one port on each side does not fit the widths. The importer refuses a file for
    /// that before a rule is read.
    pub(crate) other_ports: bool,
    pub(crate) change: Change,
}

/// The cases of one rule of one class.
pub(crate) struct Rule {
    pub(crate) class: String,
    /// The two parameters it compares.
    pub(crate) compares: [&'static str; 2],
    /// The input ports by name and type, and the first output. `Proof` alone has another one.
    pub(crate) inputs: Vec<(&'static str, &'static str)>,
    pub(crate) output: (&'static str, &'static str),
    /// Both given, then the second, the first and both left out.
    pub(crate) cases: [Case; 4],
}

pub(crate) const REFUSED: &str = "error parameter-out-of-range";
pub(crate) const WARNED: &str = "warning parameter-out-of-range";
pub(crate) const MISSING: &str = "error missing-required-parameter";

use Change::{AsALoad, NoEngine, Reload};
use Given::{Boolean, Controller, Extrapolation, Integer, Real};

type Value = (&'static str, Given, Given);
/// The last three members of a [`Case`].
type Verdict = (Vec<&'static str>, bool, Change);

fn verdict(load: &[&'static str], change: Change) -> Verdict {
    (load.to_vec(), false, change)
}

fn other_ports(load: &[&'static str], change: Change) -> Verdict {
    (load.to_vec(), true, change)
}

/// The cases of a rule about `first` and `second`, with `beside` given in each of them and the
/// verdicts in the order of [`Rule::cases`].
fn rule(
    class: impl Into<String>,
    inputs: &[(&'static str, &'static str)],
    output: (&'static str, &'static str),
    beside: &[Value],
    [first, second]: [Value; 2],
    [both, second_left_out, first_left_out, neither]: [Verdict; 4],
) -> Rule {
    let case = |given: &[Value], (load, other_ports, change): Verdict| Case {
        given: beside.iter().chain(given).copied().collect(),
        load,
        other_ports,
        change,
    };
    Rule {
        class: class.into(),
        compares: [first.0, second.0],
        inputs: inputs.to_vec(),
        output,
        cases: [
            case(&[first, second], both),
            case(&[first], second_left_out),
            case(&[second], first_left_out),
            case(&[], neither),
        ],
    }
}

const KINDS: [&str; 3] = ["Real", "Integer", "Boolean"];
const U: &[(&str, &str)] = &[("u", "Real")];
const PAST_THE_WIDEST: i64 = (1 << 20) + 1;

/// The rules that compare two scalars. `oce-blocks` lists them in `compared_defaults_tests`.
pub(crate) fn scalar_rules() -> Vec<Rule> {
    let missing = || verdict(&[MISSING], NoEngine);
    let both_missing = || verdict(&[MISSING, MISSING], NoEngine);
    let refused = || verdict(&[REFUSED], AsALoad);
    let sound = || verdict(&[], AsALoad);
    let real = |name, sound, bad| (name, Real(sound), Real(bad));
    let mut rules = vec![
        rule(
            "CDL.Reals.Limiter",
            U,
            ("y", "Real"),
            &[],
            [real("uMin", 0.0, 5.0), real("uMax", 1.0, -1.0)],
            [refused(), missing(), missing(), both_missing()],
        ),
        rule(
            "CDL.Reals.Hysteresis",
            U,
            ("y", "Boolean"),
            &[],
            [real("uLow", 0.0, 5.0), real("uHigh", 1.0, -1.0)],
            [refused(), missing(), missing(), both_missing()],
        ),
        rule(
            "CDL.Logical.Proof",
            &[("u_m", "Boolean"), ("u_s", "Boolean")],
            ("yLocFal", "Boolean"),
            &[],
            [real("debounce", 1.0, 5.0), real("feedbackDelay", 2.0, 1.0)],
            [
                verdict(&[WARNED], AsALoad),
                missing(),
                missing(),
                both_missing(),
            ],
        ),
        rule(
            "CDL.Logical.VariablePulse",
            U,
            ("y", "Boolean"),
            &[],
            [real("period", 4.0, 1.0), real("minTruFalHol", 0.04, 40.0)],
            // A hold that is left out is a hundredth of the period, and so always short enough.
            [verdict(&[WARNED], AsALoad), sound(), missing(), missing()],
        ),
        rule(
            "CDL.Integers.Stage",
            U,
            ("y", "Integer"),
            &[real("holdDuration", 1.0, 1.0)],
            [("n", Integer(4), Integer(1000)), real("h", 0.02, 1.0)],
            // An `h` that is left out is 0.02 / n, and so always inside the limit.
            [refused(), sound(), missing(), missing()],
        ),
        rule(
            "CDL.Reals.PID",
            &[("u_s", "Real"), ("u_m", "Real")],
            ("y", "Real"),
            &[],
            [real("yMin", 0.0, 5.0), real("yMax", 1.0, -1.0)],
            [refused(), refused(), refused(), sound()],
        ),
        rule(
            "CDL.Reals.PIDWithReset",
            &[("u_s", "Real"), ("u_m", "Real"), ("trigger", "Boolean")],
            ("y", "Real"),
            &[],
            [real("yMin", 0.0, 5.0), real("yMax", 1.0, -1.0)],
            [refused(), refused(), refused(), sound()],
        ),
    ];
    for class in ["CDL.Reals.PID", "CDL.Reals.PIDWithReset"] {
        let mut inputs = vec![("u_s", "Real"), ("u_m", "Real")];
        if class == "CDL.Reals.PIDWithReset" {
            inputs.push(("trigger", "Boolean"));
        }
        rules.push(rule(
            class,
            &inputs,
            ("y", "Real"),
            // The sound values are those of a controller without a derivative part.
            &[("controllerType", Controller("PI", 2), Controller("PID", 4))],
            [real("Td", 0.1, 5e-13), real("Nd", 10.0, 1e15)],
            [refused(), refused(), refused(), sound()],
        ));
    }
    for class in ["CDL.Reals.MatrixMax", "CDL.Reals.MatrixMin"] {
        rules.push(rule(
            class,
            &[("u_1_1", "Real")],
            ("y_1", "Real"),
            &[],
            [
                ("nRow", Integer(1), Integer(1 << 11)),
                ("nCol", Integer(1), Integer(1 << 10)),
            ],
            [
                other_ports(&[REFUSED], Reload),
                other_ports(&[MISSING], NoEngine),
                other_ports(&[MISSING], NoEngine),
                both_missing(),
            ],
        ));
    }
    for kind in KINDS {
        rules.push(rule(
            format!("CDL.Routing.{kind}VectorReplicator"),
            &[("u_1", kind)],
            ("y_1_1", kind),
            &[],
            [
                ("nin", Integer(1), Integer(PAST_THE_WIDEST)),
                ("nout", Integer(1), Integer(PAST_THE_WIDEST)),
            ],
            // Beside the default of 1 only a width past its own limit makes too many ports, and
            // that is the one finding.
            [
                other_ports(&[REFUSED, REFUSED, REFUSED], Reload),
                other_ports(&[REFUSED], Reload),
                other_ports(&[REFUSED], Reload),
                sound(),
            ],
        ));
    }
    rules
}

/// The rules about two Reals, with values that are equal or exactly at the limit: in the first case
/// two given values, and in the others one that is at the default of the one left out. A rule with a
/// twin that warns about equal limits gives that one warning, and no other rule says anything.
fn rules_at_equality() -> Vec<Rule> {
    let missing = || verdict(&[MISSING], NoEngine);
    let both_missing = || verdict(&[MISSING, MISSING], NoEngine);
    let warned = || verdict(&[WARNED], AsALoad);
    let sound = || verdict(&[], AsALoad);
    let mut rules = scalar_rules();
    rules.retain_mut(|rule| {
        let (given, verdicts) = match rule.class.as_str() {
            // The quotient is at its limit.
            "CDL.Reals.PID" | "CDL.Reals.PIDWithReset" if rule.compares == ["Td", "Nd"] => (
                [Real(2e-13), Real(2.0), Real(1e-12), Real(1e12)],
                [sound(), sound(), sound(), sound()],
            ),
            "CDL.Reals.PID" | "CDL.Reals.PIDWithReset" => (
                [Real(0.5), Real(0.5), Real(1.0), Real(0.0)],
                [warned(), warned(), warned(), sound()],
            ),
            "CDL.Reals.Limiter" | "CDL.Reals.Hysteresis" => (
                [Real(0.5), Real(0.5), Real(1.0), Real(0.0)],
                [warned(), missing(), missing(), both_missing()],
            ),
            "CDL.Logical.Proof" => (
                [Real(2.0), Real(2.0), Real(2.0), Real(2.0)],
                [sound(), missing(), missing(), both_missing()],
            ),
            // The period is twice the hold.
            "CDL.Logical.VariablePulse" => (
                [Real(8.0), Real(4.0), Real(8.0), Real(4.0)],
                [sound(), sound(), missing(), missing()],
            ),
            // The product is at its upper limit.
            "CDL.Integers.Stage" => (
                [Integer(4), Real(0.125), Integer(4), Real(0.125)],
                [sound(), sound(), missing(), missing()],
            ),
            _ => return false,
        };
        let [first, second, first_alone, second_alone] = given;
        let values = [
            vec![first, second],
            vec![first_alone],
            vec![second_alone],
            vec![],
        ];
        for ((case, values), (load, other_ports, change)) in
            rule.cases.iter_mut().zip(values).zip(verdicts)
        {
            // What a class needs beside the two comes first.
            let beside = case.given.len() - values.len();
            for (slot, value) in case.given[beside..].iter_mut().zip(values) {
                slot.2 = value;
            }
            (case.load, case.other_ports, case.change) = (load, other_ports, change);
        }
        true
    });
    rules
}

/// Every case of this file: 14 rules about two scalars, 9 of them at equality, and 11 about an array.
pub(crate) fn all_rules() -> Vec<Rule> {
    let mut rules = scalar_rules();
    rules.extend(rules_at_equality());
    rules.extend(array_rules());
    assert_eq!(rules.len(), 14 + 9 + 11);
    rules
}

/// The rules that compare an array or a table with a parameter. They read the defaults of a
/// length, a shape and an element themselves.
fn array_rules() -> Vec<Rule> {
    let missing = || verdict(&[MISSING], NoEngine);
    let refused = || verdict(&[REFUSED], AsALoad);
    let sound = || verdict(&[], AsALoad);
    let mut rules = Vec::new();
    for (class, kind, gain) in [
        ("CDL.Reals.MultiSum", "Real", Real(1.0)),
        ("CDL.Integers.MultiSum", "Integer", Integer(1)),
    ] {
        rules.push(rule(
            class,
            &[],
            ("y", kind),
            &[],
            [("k_1", gain, gain), ("nin", Integer(0), Integer(0))],
            // The default of `nin` is 0 as well, so it leaves no input for the gain.
            [
                verdict(&[REFUSED], NoEngine),
                verdict(&[REFUSED], NoEngine),
                verdict(&[], Reload),
                sound(),
            ],
        ));
    }
    for kind in KINDS {
        rules.push(rule(
            format!("CDL.Routing.{kind}ExtractSignal"),
            &[("u_1", kind)],
            ("y_1", kind),
            &[],
            [
                ("extract_1", Integer(1), Integer(2)),
                ("nin", Integer(1), Integer(1)),
            ],
            // `nin` and `nout` have a default of 1, and `extract_1` has its index.
            [
                verdict(&[REFUSED], Reload),
                verdict(&[REFUSED], Reload),
                verdict(&[], Reload),
                sound(),
            ],
        ));
        rules.push(rule(
            format!("CDL.Routing.{kind}VectorFilter"),
            &[("u_1", kind)],
            ("y_1", kind),
            &[("nin", Integer(1), Integer(1))],
            [
                ("msk_1", Boolean(true), Boolean(false)),
                ("nout", Integer(1), Integer(1)),
            ],
            // An element of the mask that is left out is true.
            [
                verdict(&[REFUSED], Reload),
                other_ports(&[MISSING], NoEngine),
                verdict(&[], Reload),
                other_ports(&[MISSING], NoEngine),
            ],
        ));
    }
    let cells = |last: f64| {
        [
            ("table_1_1", Real(0.0), Real(0.0)),
            ("table_1_2", Real(1.0), Real(1.0)),
            ("table_2_1", Real(2.0), Real(last)),
            ("table_2_2", Real(0.0), Real(0.0)),
        ]
    };
    for kind in ["Integer", "Boolean"] {
        let package = if kind == "Integer" {
            "Integers"
        } else {
            "Logical"
        };
        rules.push(rule(
            format!("CDL.{package}.Sources.TimeTable"),
            &[],
            ("y_1", kind),
            &cells(2.0),
            [
                ("period", Real(4.0), Real(1.0)),
                ("timeScale", Real(1.0), Real(3.0)),
            ],
            // `timeScale` has a default of 1, so the table ends at 2, after the period of 1.
            [refused(), refused(), missing(), missing()],
        ));
    }
    rules.push(rule(
        "CDL.Reals.Sources.TimeTable",
        &[],
        ("y_1", "Real"),
        &cells(0.0),
        [
            (
                "extrapolation",
                Extrapolation("HoldLastPoint", 1),
                Extrapolation("Periodic", 3),
            ),
            ("timeScale", Real(1.0), Real(3.0)),
        ],
        // The default of `extrapolation` is `Periodic`, and the table spans no time.
        [refused(), refused(), refused(), refused()],
    ));
    rules
}
