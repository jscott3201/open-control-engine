//! The runs of the PID pilots of issue #1216: their controllers, frame periods and committed files.

use super::super::pilots::{Bound, CURVED, Instance, Run};
use super::readings::Law;
use crate::block_harness::{B, Param, ParamValue, Port, R, case};

/// The files of `fixtures/open_modelica/reals_pid/` that the test writes with
/// `OCE_BLESS_HELD_INPUTS=1`.
pub(super) const SWEEP: &str =
    include_str!("../../fixtures/open_modelica/reals_pid/pid_step.sweep.csv");
pub(super) const MISTAKES: &str =
    include_str!("../../fixtures/open_modelica/reals_pid/pid_step.mistakes.csv");

/// The bound of `crossing` at tolerance 1e-12: [`CURVED`], which the other runs keep, 6 times.
///
/// The output of its second controller shows an error of the filter `k*Nd = 6` times, whether the
/// solver's steps make it or the late table. The factor follows from the parameters, not from the
/// sweep, which leaves 5.2e-10 at 14.25 s.
///
/// The filter is not all of that. The integrator of this controller runs from -6 to 8.6, cvode weighs an
/// error by the size of the state, and the output shows the integrator's error once: 3.3e-10 of the
/// 5.2e-10. The other 2.0e-10 is the filter's, 3.3e-11 in its state.
const SCALED: Bound = Bound {
    delay: 6.0 * CURVED.delay,
    solver: 6.0 * CURVED.solver,
};

/// One pilot at one spacing of its rows.
pub(super) struct PidRun {
    /// The start of its files' names in `reals_pid/`.
    pub(super) stem: &'static str,
    pub(super) model: &'static str,
    pub(super) source: &'static str,
    /// A `PID`, then a `PIDWithReset` that acts directly: its mirror, but for `crossing`.
    pub(super) instances: &'static [Instance; 2],
    /// The same two controllers for the textbook form.
    pub(super) laws: &'static [Law; 2],
    /// The rows of its tables, `row_period` seconds apart from `start` on.
    pub(super) rows: usize,
    pub(super) start: f64,
    pub(super) row_period: f64,
    /// The frame periods the engine runs at, in rows. The inputs change only at frames of every one.
    pub(super) frames: &'static [usize],
    /// One run per solver tolerance, loosest first.
    pub(super) runs: &'static [Run; 4],
    /// The raw result of the last of `runs`.
    pub(super) raw: &'static str,
    /// The exact answers, from `tools/pid-held-input-step/pilots.py`.
    pub(super) reference: &'static str,
    pub(super) provenance: &'static str,
    /// The bound of the solver at its tightest tolerance, against the reference and the engine.
    pub(super) bound: Bound,
}

const fn real(name: &'static str, value: &'static str) -> Param {
    Param {
        name,
        value: ParamValue::Real(value),
    }
}

const PID_MODE: Param = Param {
    name: "controllerType",
    value: ParamValue::Member("Buildings.Controls.OBC.CDL.Types.SimpleController.PID"),
};
const DIRECT: Param = Param {
    name: "reverseActing",
    value: ParamValue::Boolean("false"),
};

const U_S: Port = Port {
    name: "u_s",
    kind: R,
};
const U_M: Port = Port {
    name: "u_m",
    kind: R,
};
const TRIGGER: Port = Port {
    name: "trigger",
    kind: B,
};
const Y: Port = Port { name: "y", kind: R };

const fn controller(params: &'static [Param], declaration: &'static str) -> Instance {
    Instance {
        case: case(
            "openmodelica_reals_pid_step",
            "CDL.Reals.PID",
            "external",
            &[U_S, U_M],
            params,
            &[Y],
        ),
        declaration,
        columns: &["y"],
    }
}

const fn resettable(params: &'static [Param], declaration: &'static str) -> Instance {
    Instance {
        case: case(
            "openmodelica_reals_pid_with_reset_step",
            "CDL.Reals.PIDWithReset",
            "external",
            &[U_S, U_M, TRIGGER],
            params,
            &[Y],
        ),
        declaration,
        columns: &["y_resettable"],
    }
}

/// The default PI, from `xi_start = 0`.
const DEFAULT: Law = Law {
    k: 1.0,
    ti: 0.5,
    td: None,
    ni: 0.9,
    nd: 10.0,
    r: 1.0,
    limits: [0.0, 1.0],
    direction: 1.0,
    xi_start: 0.0,
    yd_start: 0.0,
    y_reset: None,
};

const RELEASED: ([Instance; 2], [Law; 2]) = (
    [
        controller(&[], "Reals.PIDcontroller\"everyparameteratitsdefault"),
        resettable(
            &[DIRECT, real("xi_start", "1.0")],
            "Reals.PIDWithResetresettable(reverseActing=false,xi_start=1)",
        ),
    ],
    [
        DEFAULT,
        Law {
            direction: -1.0,
            xi_start: 1.0,
            y_reset: Some(1.0),
            ..DEFAULT
        },
    ],
);

const CROSSING: ([Instance; 2], [Law; 2]) = (
    [
        controller(
            &[real("xi_start", "3.0")],
            "Reals.PIDcontroller(xi_start=3)",
        ),
        resettable(
            &[
                PID_MODE,
                real("k", "2.0"),
                real("Ti", "1.25"),
                real("Td", "1.5"),
                real("r", "0.5"),
                real("yMax", "1.5"),
                real("yMin", "-0.5"),
                real("Ni", "0.25"),
                real("Nd", "3.0"),
                real("xi_start", "-6.0"),
                real("yd_start", "3.0"),
                DIRECT,
                real("y_reset", "0.25"),
            ],
            "Reals.PIDWithResetresettable(controllerType=Buildings.Controls.OBC.CDL.Types\
             .SimpleController.PID,k=2,Ti=1.25,Td=1.5,r=0.5,yMax=1.5,yMin=-0.5,Ni=0.25,Nd=3,\
             xi_start=-6,yd_start=3,reverseActing=false,y_reset=0.25)",
        ),
    ],
    [
        Law {
            xi_start: 3.0,
            ..DEFAULT
        },
        // No parameter at its default, and the filter slower than the anti-windup.
        Law {
            k: 2.0,
            ti: 1.25,
            td: Some(1.5),
            ni: 0.25,
            nd: 3.0,
            r: 0.5,
            limits: [-0.5, 1.5],
            direction: -1.0,
            xi_start: -6.0,
            yd_start: 3.0,
            y_reset: Some(0.25),
        },
    ],
);

const FOUR_SWITCHES: ([Instance; 2], [Law; 2]) = (
    [
        controller(
            &[
                PID_MODE,
                real("Ti", "20.0"),
                real("Td", "10.0"),
                real("Ni", "1.0"),
                real("xi_start", "-2.8"),
                real("yd_start", "3.0"),
            ],
            "Reals.PIDcontroller(controllerType=Buildings.Controls.OBC.CDL.Types.SimpleController\
             .PID,Ti=20,Td=10,Ni=1,xi_start=-2.8,yd_start=3)",
        ),
        resettable(
            &[
                PID_MODE,
                real("Ti", "20.0"),
                real("Td", "10.0"),
                real("Ni", "1.0"),
                real("xi_start", "3.8"),
                real("yd_start", "-3.0"),
                DIRECT,
            ],
            "Reals.PIDWithResetresettable(controllerType=Buildings.Controls.OBC.CDL.Types\
             .SimpleController.PID,Ti=20,Td=10,Ni=1,xi_start=3.8,yd_start=-3,reverseActing=false)",
        ),
    ],
    [
        FOUR,
        Law {
            direction: -1.0,
            xi_start: 3.8,
            yd_start: -3.0,
            y_reset: Some(3.8),
            ..FOUR
        },
    ],
);

const FOUR: Law = Law {
    ti: 20.0,
    td: Some(10.0),
    ni: 1.0,
    xi_start: -2.8,
    yd_start: 3.0,
    ..DEFAULT
};

const ZERO_ERROR: ([Instance; 2], [Law; 2]) = (
    [
        controller(
            &[PID_MODE, real("xi_start", "0.5"), real("yd_start", "1.0")],
            "Reals.PIDcontroller(controllerType=Buildings.Controls.OBC.CDL.Types.SimpleController\
             .PID,xi_start=0.5,yd_start=1)",
        ),
        resettable(
            &[
                PID_MODE,
                real("xi_start", "0.5"),
                real("yd_start", "-1.0"),
                DIRECT,
            ],
            "Reals.PIDWithResetresettable(controllerType=Buildings.Controls.OBC.CDL.Types\
             .SimpleController.PID,xi_start=0.5,yd_start=-1,reverseActing=false)",
        ),
    ],
    [
        KICKED,
        Law {
            direction: -1.0,
            yd_start: -1.0,
            y_reset: Some(0.5),
            ..KICKED
        },
    ],
);

const KICKED: Law = Law {
    td: Some(0.1),
    xi_start: 0.5,
    yd_start: 1.0,
    ..DEFAULT
};

macro_rules! fixture {
    ($($part:literal),+) => {
        include_str!(concat!("../../fixtures/open_modelica/reals_pid/", $($part),+))
    };
}

macro_rules! tolerance {
    ($stem:literal, $tolerance:literal) => {
        Run {
            tolerance: $tolerance,
            canonical: fixture!($stem, ".tol-", $tolerance, ".canonical.csv"),
            log: fixture!($stem, ".tol-", $tolerance, ".run.log"),
        }
    };
}

macro_rules! run {
    ($stem:literal, $model:literal, $controllers:expr, $rows:literal, $start:literal, $period:literal, $frames:expr, $bound:expr) => {
        PidRun {
            stem: $stem,
            model: $model,
            source: include_str!(concat!(
                "../../../../../tools/openmodelica-event-reference/events/",
                $model,
                ".mo"
            )),
            instances: &$controllers.0,
            laws: &$controllers.1,
            rows: $rows,
            start: $start,
            row_period: $period,
            frames: $frames,
            runs: &[
                tolerance!($stem, "1e-6"),
                tolerance!($stem, "1e-8"),
                tolerance!($stem, "1e-10"),
                tolerance!($stem, "1e-12"),
            ],
            raw: fixture!($stem, ".tol-1e-12.raw.csv"),
            reference: fixture!($stem, ".reference.csv"),
            provenance: fixture!($stem, ".provenance.json"),
            bound: $bound,
        }
    };
}

macro_rules! zero_error {
    ($stem:literal, $period:literal) => {
        run!(
            $stem,
            "PIDZeroErrorPilot",
            ZERO_ERROR,
            11,
            0.0,
            $period,
            &[1],
            CURVED
        )
    };
}

pub(super) const RUNS: [PidRun; 8] = [
    run!(
        "released",
        "PIDReleasedPilot",
        RELEASED,
        49,
        0.0,
        0.25,
        &[1, 4, 8],
        CURVED
    ),
    run!(
        "crossing",
        "PIDCrossingPilot",
        CROSSING,
        49,
        8.0,
        0.25,
        &[1, 4, 8],
        SCALED
    ),
    run!(
        "four_switches",
        "PIDFourSwitchesPilot",
        FOUR_SWITCHES,
        97,
        0.0,
        0.5,
        &[1, 16, 96],
        CURVED
    ),
    zero_error!("zero_error.period-0.25", 0.25),
    zero_error!("zero_error.period-5", 5.0),
    zero_error!("zero_error.period-20", 20.0),
    zero_error!("zero_error.period-60", 60.0),
    zero_error!("zero_error.period-900", 900.0),
];
