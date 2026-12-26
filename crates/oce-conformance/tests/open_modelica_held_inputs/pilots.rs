//! The six pilots of issue #1215: the block each one runs, its committed files and its bound.

use super::readings::{self, Reading, Trace};
use crate::block_harness::{B, BlockCase, Param, ParamValue, Port, R, case};

/// The bound of a pilot's difference at its tightest tolerance, in the output's own unit.
pub(super) struct Bound {
    /// The solver's floor: what the table's late events move, at any tolerance.
    pub(super) delay: f64,
    /// What the solver's own error may add at the tightest tolerance.
    pub(super) solver: f64,
}

impl Bound {
    pub(super) fn total(&self) -> f64 {
        self.delay + self.solver
    }
}

/// The bound of the classes with an exponential response, at tolerance 1e-12.
///
/// The first sweep left at most 7.3e-11 (`Derivative`), all of it the solver's: cvode bounds
/// the error of one step, and the errors of its steps add up to between 5 and 73 times the
/// tolerance. The bound is 200 times the tolerance. The table's delay moves less than 1e-12.
pub(super) const CURVED: Bound = Bound {
    delay: 1e-12,
    solver: 2e-10,
};

/// The bound of the classes whose response is linear between two frames, at tolerance 1e-12.
///
/// The solver integrates a constant without an error of its own. The first sweep left at most
/// 9.1e-13 (`TimerAccumulating`), and a tighter tolerance leaves the same: it is the part of the
/// table's lateness that no tolerance lowers.
const LINEAR: Bound = Bound {
    delay: 2e-12,
    solver: 2e-12,
};

/// One instance of the class in the pilot.
pub(super) struct Instance {
    /// The one-block model the engine runs, with the instance's parameters.
    pub(super) case: BlockCase,
    /// Its declaration in the pilot, without spaces and line breaks.
    pub(super) declaration: &'static str,
    /// The canonical table's column of each output of `case`, in order.
    pub(super) columns: &'static [&'static str],
}

/// The committed files of one run.
pub(super) struct Run {
    pub(super) tolerance: &'static str,
    pub(super) canonical: &'static str,
    pub(super) log: &'static str,
}

/// A mistake in the hold, and the frames where the pilot shows it.
pub(super) type Mistake = (Reading, &'static [usize]);

pub(super) struct Pilot {
    pub(super) class: &'static str,
    /// Its folder under `fixtures/open_modelica/`.
    pub(super) directory: &'static str,
    pub(super) model: &'static str,
    pub(super) source: &'static str,
    pub(super) instances: &'static [Instance],
    /// One run per solver tolerance, loosest first.
    pub(super) runs: &'static [Run],
    /// The raw result of the last of `runs`.
    pub(super) raw: &'static str,
    pub(super) sweep: &'static str,
    pub(super) provenance: &'static str,
    pub(super) bound: Bound,
    /// The class written in textbook form: a column per output, under one reading of the hold.
    pub(super) reading: fn(&Trace<'_>, Reading) -> Vec<Vec<f64>>,
    pub(super) mistakes: &'static [Mistake],
}

const fn real(name: &'static str, value: &'static str) -> Param {
    Param {
        name,
        value: ParamValue::Real(value),
    }
}

const U: Port = Port { name: "u", kind: R };
const Y: Port = Port { name: "y", kind: R };

macro_rules! port {
    ($name:literal, $kind:expr) => {
        Port {
            name: $name,
            kind: $kind,
        }
    };
}

macro_rules! runs {
    ($dir:literal, $($tolerance:literal),+) => {
        &[$(Run {
            tolerance: $tolerance,
            canonical: include_str!(concat!("../fixtures/open_modelica/", $dir,
                "/held_input.tol-", $tolerance, ".canonical.csv")),
            log: include_str!(concat!("../fixtures/open_modelica/", $dir,
                "/held_input.tol-", $tolerance, ".run.log")),
        }),+]
    };
}

macro_rules! fixture {
    ($dir:literal, $file:literal) => {
        include_str!(concat!("../fixtures/open_modelica/", $dir, "/", $file))
    };
}

macro_rules! model {
    ($file:literal) => {
        include_str!(concat!(
            "../../../../tools/openmodelica-event-reference/events/",
            $file
        ))
    };
}

const DERIVATIVE: Pilot = Pilot {
    class: "CDL.Reals.Derivative",
    directory: "reals_derivative",
    model: "DerivativePilot",
    source: model!("DerivativePilot.mo"),
    instances: &[Instance {
        case: case(
            "openmodelica_reals_derivative_held_input",
            "CDL.Reals.Derivative",
            "external",
            &[port!("k", R), port!("T", R), U],
            &[real("y_start", "0.25")],
            &[Y],
        ),
        declaration: "Reals.Derivativefilter(y_start=0.25)",
        columns: &["y"],
    }],
    runs: runs!("reals_derivative", "1e-6", "1e-8", "1e-10", "1e-12"),
    raw: fixture!("reals_derivative", "held_input.tol-1e-12.raw.csv"),
    sweep: fixture!("reals_derivative", "held_input.sweep.csv"),
    provenance: fixture!("reals_derivative", "held_input.provenance.json"),
    bound: CURVED,
    reading: readings::derivative,
    mistakes: &[
        (Reading::Replaced, &[1, 2, 3, 4, 5, 6, 7, 8, 9]),
        (Reading::OneFrameLate, &[2, 3, 4, 5, 6, 7, 8, 9]),
        (Reading::FrameInput, &[1, 2, 3, 4, 5, 6, 7, 8, 9]),
    ],
};

const LIMIT_SLEW_RATE: Pilot = Pilot {
    class: "CDL.Reals.LimitSlewRate",
    directory: "reals_limit_slew_rate",
    model: "LimitSlewRatePilot",
    source: model!("LimitSlewRatePilot.mo"),
    instances: &[Instance {
        case: case(
            "openmodelica_reals_limit_slew_rate_held_input",
            "CDL.Reals.LimitSlewRate",
            "external",
            &[U],
            &[
                real("raisingSlewRate", "0.5"),
                real("fallingSlewRate", "-0.75"),
                real("Td", "0.8"),
            ],
            &[Y],
        ),
        declaration: "Reals.LimitSlewRatelimiter(raisingSlewRate=0.5,fallingSlewRate=-0.75,Td=0.8)",
        columns: &["y"],
    }],
    runs: runs!("reals_limit_slew_rate", "1e-6", "1e-8", "1e-10", "1e-12"),
    raw: fixture!("reals_limit_slew_rate", "held_input.tol-1e-12.raw.csv"),
    sweep: fixture!("reals_limit_slew_rate", "held_input.sweep.csv"),
    provenance: fixture!("reals_limit_slew_rate", "held_input.provenance.json"),
    bound: CURVED,
    reading: readings::limit_slew_rate,
    mistakes: &[
        (Reading::Replaced, &[1, 2, 3, 4, 5, 6, 7, 8, 9]),
        (Reading::OneFrameLate, &[2, 3, 4, 5, 6, 7, 8, 9]),
        (Reading::FrameInput, &[1, 2, 3, 4, 5, 6, 7, 8, 9]),
        (Reading::NoSwitch, &[5, 6, 7, 8, 9]),
    ],
};

const RAMP: Pilot = Pilot {
    class: "CDL.Reals.Ramp",
    directory: "reals_ramp",
    model: "RampPilot",
    source: model!("RampPilot.mo"),
    instances: &[Instance {
        case: case(
            "openmodelica_reals_ramp_held_input",
            "CDL.Reals.Ramp",
            "external",
            &[U, port!("active", B)],
            &[
                real("raisingSlewRate", "0.6"),
                real("fallingSlewRate", "-0.8"),
                real("Td", "0.5"),
            ],
            &[Y],
        ),
        declaration: "Reals.Ramplimiter(raisingSlewRate=0.6,fallingSlewRate=-0.8,Td=0.5)",
        columns: &["y"],
    }],
    runs: runs!("reals_ramp", "1e-6", "1e-8", "1e-10", "1e-12"),
    raw: fixture!("reals_ramp", "held_input.tol-1e-12.raw.csv"),
    sweep: fixture!("reals_ramp", "held_input.sweep.csv"),
    provenance: fixture!("reals_ramp", "held_input.provenance.json"),
    bound: CURVED,
    reading: readings::ramp,
    mistakes: &[
        (Reading::Replaced, &[2, 3, 6, 7, 8, 9]),
        (Reading::OneFrameLate, &[3, 7, 8, 9]),
        (Reading::FrameInput, &[2, 3, 6, 7, 8, 9]),
        (Reading::NoSwitch, &[8, 9]),
    ],
};

const MOVING_AVERAGE: Pilot = Pilot {
    class: "CDL.Reals.MovingAverage",
    directory: "reals_moving_average",
    model: "MovingAveragePilot",
    source: model!("MovingAveragePilot.mo"),
    instances: &[
        Instance {
            case: case(
                "openmodelica_reals_moving_average_whole_frames",
                "CDL.Reals.MovingAverage",
                "external",
                &[U],
                &[real("delta", "3.0")],
                &[Y],
            ),
            declaration: "Reals.MovingAveragemeanWhole(delta=3)",
            columns: &["y_whole"],
        },
        Instance {
            case: case(
                "openmodelica_reals_moving_average_split_frame",
                "CDL.Reals.MovingAverage",
                "external",
                &[U],
                &[real("delta", "2.5")],
                &[Y],
            ),
            declaration: "Reals.MovingAveragemeanSplit(delta=2.5)",
            columns: &["y_split"],
        },
    ],
    runs: runs!("reals_moving_average", "1e-6", "1e-12"),
    raw: fixture!("reals_moving_average", "held_input.tol-1e-12.raw.csv"),
    sweep: fixture!("reals_moving_average", "held_input.sweep.csv"),
    provenance: fixture!("reals_moving_average", "held_input.provenance.json"),
    bound: LINEAR,
    reading: readings::moving_average,
    mistakes: &[
        (Reading::Replaced, &[2, 3, 4, 6, 7, 8, 9]),
        (Reading::OneFrameLate, &[3, 4, 5, 7, 8, 9]),
        (Reading::FrameInput, &[2, 3, 4, 6, 7, 8, 9]),
    ],
};

const TIMER_ACCUMULATING: Pilot = Pilot {
    class: "CDL.Logical.TimerAccumulating",
    directory: "logical_timer_accumulating",
    model: "TimerAccumulatingPilot",
    source: model!("TimerAccumulatingPilot.mo"),
    instances: &[
        Instance {
            case: case(
                "openmodelica_logical_timer_accumulating_long",
                "CDL.Logical.TimerAccumulating",
                "external",
                &[port!("u", B), port!("reset", B)],
                &[real("t", "2.5")],
                &[Y, port!("passed", B)],
            ),
            declaration: "Logical.TimerAccumulatingtimerLong(t=2.5)",
            columns: &["y_long", "passed_long"],
        },
        Instance {
            case: case(
                "openmodelica_logical_timer_accumulating_short",
                "CDL.Logical.TimerAccumulating",
                "external",
                &[port!("u", B), port!("reset", B)],
                &[real("t", "1.5")],
                &[Y, port!("passed", B)],
            ),
            declaration: "Logical.TimerAccumulatingtimerShort(t=1.5)",
            columns: &["y_short", "passed_short"],
        },
    ],
    runs: runs!("logical_timer_accumulating", "1e-6", "1e-12"),
    raw: fixture!("logical_timer_accumulating", "held_input.tol-1e-12.raw.csv"),
    sweep: fixture!("logical_timer_accumulating", "held_input.sweep.csv"),
    provenance: fixture!("logical_timer_accumulating", "held_input.provenance.json"),
    bound: LINEAR,
    reading: readings::timer_accumulating,
    mistakes: &[
        (Reading::Replaced, &[4, 5, 8, 9]),
        (Reading::OneFrameLate, &[2, 3, 4, 9]),
        (Reading::FrameInput, &[1, 2, 3, 5, 8]),
    ],
};

/// `IntegratorWithResetRampPilot`, the ramp pilot of issue #670, at both ends of the sweep.
const INTEGRATOR_WITH_RESET: Pilot = Pilot {
    class: "CDL.Reals.IntegratorWithReset",
    directory: "reals_integrator_with_reset",
    model: "IntegratorWithResetRampPilot",
    source: model!("IntegratorWithResetRampPilot.mo"),
    instances: &[Instance {
        case: case(
            "openmodelica_reals_integrator_with_reset_held_input",
            "CDL.Reals.IntegratorWithReset",
            "external",
            &[U, port!("y_reset_in", R), port!("trigger", B)],
            &[real("k", "1.0"), real("y_start", "0.0")],
            &[Y],
        ),
        declaration: "Reals.IntegratorWithResetramp(k=1,y_start=0)",
        columns: &["y"],
    }],
    runs: runs!("reals_integrator_with_reset", "1e-6", "1e-12"),
    raw: fixture!(
        "reals_integrator_with_reset",
        "held_input.tol-1e-12.raw.csv"
    ),
    sweep: fixture!("reals_integrator_with_reset", "held_input.sweep.csv"),
    provenance: fixture!("reals_integrator_with_reset", "held_input.provenance.json"),
    bound: LINEAR,
    reading: readings::integrator_with_reset,
    mistakes: &[
        (Reading::Replaced, &[1, 2, 4, 5, 6, 8, 9]),
        (Reading::OneFrameLate, &[6]),
        (Reading::FrameInput, &[5, 6]),
    ],
};

pub(super) const PILOTS: [Pilot; 6] = [
    DERIVATIVE,
    LIMIT_SLEW_RATE,
    RAMP,
    MOVING_AVERAGE,
    TIMER_ACCUMULATING,
    INTEGRATOR_WITH_RESET,
];
