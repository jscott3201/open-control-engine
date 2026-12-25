//! The models of `held_inputs.tsv`. `derive_held_inputs.py` holds the parameters of each scenario
//! too, beside its frames: a difference between the two shows as an observation far from its
//! reference.

use crate::block_harness::{B, BlockCase, Param, ParamValue, Port, R, case};

/// One model of the table and what its rows must show.
pub(super) struct Scenario {
    pub(super) model: BlockCase,
    /// What the state must be seen to do over some interval of the scenario, as the script names it.
    pub(super) required: &'static [&'static str],
    pub(super) frames: usize,
    /// How far an observation may lie from its reference, in units in the last place of the
    /// reference: the errors of the steps and of the arithmetic of the output, a few units over the
    /// whole scenario. A decay is computed as the distance covered from its start, so what is left of
    /// a large start after some time constants keeps the error of the start. `derivative-decay` emits
    /// such a remainder, and in `pid-quasi-steady` and `pid-ratio-rounds-to-one-long-step` the output
    /// is a small sum of larger terms.
    pub(super) units: u64,
}

const REAL_Y: &[Port] = &[Port { name: "y", kind: R }];
const DERIVATIVE_INPUTS: &[Port] = &[
    Port { name: "k", kind: R },
    Port { name: "T", kind: R },
    Port { name: "u", kind: R },
];
const LIMIT_SLEW_RATE_INPUTS: &[Port] = &[Port { name: "u", kind: R }];
const PID_INPUTS: &[Port] = &[
    Port {
        name: "u_s",
        kind: R,
    },
    Port {
        name: "u_m",
        kind: R,
    },
];
const PID_WITH_RESET_INPUTS: &[Port] = &[
    Port {
        name: "u_s",
        kind: R,
    },
    Port {
        name: "u_m",
        kind: R,
    },
    Port {
        name: "trigger",
        kind: B,
    },
];
const RAMP_INPUTS: &[Port] = &[
    Port { name: "u", kind: R },
    Port {
        name: "active",
        kind: B,
    },
];

const fn real(name: &'static str, value: &'static str) -> Param {
    Param {
        name,
        value: ParamValue::Real(value),
    }
}

/// The `controllerType` of a mode; every other parameter a scenario leaves out keeps the class's
/// default.
const fn mode(member: &'static str) -> Param {
    Param {
        name: "controllerType",
        value: ParamValue::Member(member),
    }
}

const PI: Param = mode("Buildings.Controls.OBC.CDL.Types.SimpleController.PI");
const PID: Param = mode("Buildings.Controls.OBC.CDL.Types.SimpleController.PID");

const fn pid(slug: &'static str, params: &'static [Param]) -> BlockCase {
    case(slug, "CDL.Reals.PID", "", PID_INPUTS, params, REAL_Y)
}

const fn pid_with_reset(slug: &'static str, params: &'static [Param]) -> BlockCase {
    case(
        slug,
        "CDL.Reals.PIDWithReset",
        "",
        PID_WITH_RESET_INPUTS,
        params,
        REAL_Y,
    )
}

const fn derivative(slug: &'static str, params: &'static [Param]) -> BlockCase {
    case(
        slug,
        "CDL.Reals.Derivative",
        "",
        DERIVATIVE_INPUTS,
        params,
        REAL_Y,
    )
}

const fn limit_slew_rate(slug: &'static str, params: &'static [Param]) -> BlockCase {
    case(
        slug,
        "CDL.Reals.LimitSlewRate",
        "",
        LIMIT_SLEW_RATE_INPUTS,
        params,
        REAL_Y,
    )
}

const fn ramp(slug: &'static str, params: &'static [Param]) -> BlockCase {
    case(slug, "CDL.Reals.Ramp", "", RAMP_INPUTS, params, REAL_Y)
}

pub(super) const SCENARIOS: &[Scenario] = &[
    Scenario {
        model: derivative("derivative-decay", &[real("y_start", "0.25")]),
        required: &["start", "decay", "complete"],
        frames: 11,
        units: 32,
    },
    Scenario {
        model: derivative(
            "derivative-floored-time-constant",
            &[real("y_start", "0.0")],
        ),
        required: &["start", "steady", "decay", "complete"],
        frames: 7,
        units: 4,
    },
    Scenario {
        model: derivative("derivative-overflow", &[real("y_start", "0.0")]),
        required: &["start", "decay", "infinite", "complete", "nan"],
        frames: 11,
        units: 4,
    },
    Scenario {
        model: limit_slew_rate(
            "limit-slew-rate-switch",
            &[
                real("raisingSlewRate", "0.7"),
                real("fallingSlewRate", "-0.3"),
                real("Td", "10.0"),
            ],
        ),
        required: &["start", "limited", "switch", "switch-complete", "decay"],
        frames: 12,
        units: 4,
    },
    Scenario {
        model: limit_slew_rate(
            "limit-slew-rate-lag",
            &[
                real("raisingSlewRate", "1.0"),
                real("fallingSlewRate", "-1.0"),
                real("Td", "10.0"),
            ],
        ),
        required: &["start", "decay", "complete"],
        frames: 8,
        units: 4,
    },
    Scenario {
        model: limit_slew_rate(
            "limit-slew-rate-extremes",
            &[
                real("raisingSlewRate", "1.0e307"),
                real("fallingSlewRate", "-2.0e307"),
                real("Td", "1.0"),
            ],
        ),
        required: &["start", "limited", "switch", "nan"],
        frames: 11,
        units: 4,
    },
    Scenario {
        model: ramp(
            "ramp-active",
            &[
                real("raisingSlewRate", "0.5"),
                real("fallingSlewRate", "-0.25"),
                real("Td", "2.0"),
            ],
        ),
        required: &["inactive", "reinitialised", "limited", "switch", "decay"],
        frames: 11,
        units: 4,
    },
    Scenario {
        model: ramp(
            "ramp-default-time-constant",
            &[
                real("raisingSlewRate", "1.0"),
                real("fallingSlewRate", "-1.0"),
                real("Td", "0.001"),
            ],
        ),
        required: &["limited", "switch", "decay", "complete", "nan"],
        frames: 12,
        units: 4,
    },
    Scenario {
        model: pid("pid-pi-limits", &[PI, real("xi_start", "5.0")]),
        required: &[
            "start",
            "between",
            "upper",
            "lower",
            "one-switch",
            "two-switches",
        ],
        frames: 11,
        units: 4,
    },
    Scenario {
        model: pid(
            "pid-zero-error-leave",
            &[PID, real("xi_start", "0.5"), real("yd_start", "1.0")],
        ),
        required: &["one-switch"],
        frames: 3,
        units: 4,
    },
    Scenario {
        model: pid(
            "pid-ratio-rounds-to-one",
            &[
                PID,
                real("Ti", "1.7029928831400891"),
                real("Ni", "0.5"),
                real("Td", "17.02992883140089"),
                real("Nd", "20.0"),
                real("xi_start", "0.5"),
                real("yd_start", "2.0"),
            ],
        ),
        required: &["one-switch"],
        frames: 3,
        units: 4,
    },
    Scenario {
        model: pid(
            "pid-ratio-rounds-to-one-long-step",
            &[
                PID,
                real("Ti", "1.7029928831400891"),
                real("Ni", "0.5"),
                real("Td", "17.02992883140089"),
                real("Nd", "20.0"),
                real("xi_start", "2.0"),
            ],
        ),
        required: &["one-switch", "two-switches"],
        frames: 4,
        units: 32,
    },
    Scenario {
        model: pid(
            "pid-ratio-near-one",
            &[
                PID,
                real("Td", "4.5000000045"),
                real("xi_start", "0.5"),
                real("yd_start", "1.0"),
            ],
        ),
        required: &["one-switch"],
        frames: 3,
        units: 4,
    },
    Scenario {
        model: pid(
            "pid-equal-time-constants",
            &[
                PID,
                real("Ti", "0.1"),
                real("Ni", "1.0"),
                real("Td", "0.1"),
                real("Nd", "1.0"),
                real("xi_start", "2.0"),
                real("yd_start", "-0.1"),
            ],
        ),
        required: &["two-switches"],
        frames: 2,
        units: 4,
    },
    Scenario {
        model: pid(
            "pid-quasi-steady",
            &[
                PID,
                real("Ti", "1.0"),
                real("Ni", "1.0e-12"),
                real("Td", "10000.0"),
                real("Nd", "10.0"),
                real("yd_start", "10.01"),
            ],
        ),
        required: &["one-switch", "three-switches"],
        frames: 3,
        units: 16,
    },
    Scenario {
        model: pid(
            "pid-scaled-amplitudes",
            &[
                PID,
                real("yMin", "-1.7e308"),
                real("yMax", "-1.6e308"),
                real("xi_start", "1.5e308"),
            ],
        ),
        required: &["upper", "one-switch", "three-switches"],
        frames: 4,
        units: 4,
    },
    Scenario {
        model: pid(
            "pid-four-switches",
            &[
                PID,
                real("Ti", "20.0"),
                real("Ni", "1.0"),
                real("Td", "10.0"),
                real("Nd", "10.0"),
                real("xi_start", "-2.8"),
                real("yd_start", "3.0"),
            ],
        ),
        required: &["one-switch", "four-switches"],
        frames: 4,
        units: 4,
    },
    Scenario {
        model: pid_with_reset(
            "pid-with-reset",
            &[
                PID,
                real("k", "0.37"),
                real("Ti", "3.0"),
                real("Td", "1.3"),
                real("Ni", "0.8"),
                real("Nd", "4.0"),
                real("yMin", "-2.0"),
                real("yMax", "5.0"),
                real("xi_start", "0.4"),
                real("yd_start", "0.3"),
                real("r", "2.0"),
                Param {
                    name: "reverseActing",
                    value: ParamValue::Boolean("false"),
                },
                real("y_reset", "1.1"),
            ],
        ),
        required: &["between", "reset", "one-switch", "nan"],
        frames: 10,
        units: 4,
    },
    Scenario {
        model: pid_with_reset("pid-with-reset-pi", &[PI, real("y_reset", "0.6")]),
        required: &["between", "nan", "reset"],
        frames: 7,
        units: 4,
    },
];
