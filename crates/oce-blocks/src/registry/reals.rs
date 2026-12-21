use alloc::{boxed::Box, vec::Vec};
use oce_model::ParamTable;

use super::reals_defaults::*;
use super::{
    bool_param, int_param, matrix_elements, real_or, real_param, vector_elements, zero_time_param,
};
use crate::reals_sources::{MIN_SOURCE_RAMP_DURATION, ZERO_TIME_MEMBERS};
use crate::source_timetable::{EXTRAPOLATION_MEMBERS, SMOOTHNESS_MEMBERS};
use crate::{
    Abs, Acos, Add, AddParameter, Asin, Atan, Atan2, Average, Block, CalendarTime, CivilTime,
    Constant, Cos, Divide, Exp, Greater, GreaterThreshold, Hysteresis, Less, LessThreshold,
    Limiter, Line, Log, Log10, MAX_RESOLVED_PORT_WIDTH, MatrixGain, MatrixMax, MatrixMin,
    MatrixReductionAxis, Max, Min, Modulo, MultiMax, MultiMin, MultiSum, Multiply,
    MultiplyByParameter, ParamRule, RealPulse, RealTimeTable, RegistryEntry, Round, Sin, Sort,
    SourceRamp, SourceSin, Sqrt, Subtract, Switch, Tan, TimeTableValues,
};

pub(super) const ENTRIES: &[RegistryEntry] = &[
    RegistryEntry {
        class_path: "CDL.Reals.Sources.Constant",
        make: make_constant,
    },
    RegistryEntry {
        class_path: "CDL.Reals.Sources.CivilTime",
        make: make_civil_time,
    },
    RegistryEntry {
        class_path: "CDL.Reals.Sources.Pulse",
        make: make_real_pulse,
    },
    RegistryEntry {
        class_path: "CDL.Reals.Sources.Ramp",
        make: make_source_ramp,
    },
    RegistryEntry {
        class_path: "CDL.Reals.Sources.Sin",
        make: make_source_sin,
    },
    RegistryEntry {
        class_path: "CDL.Reals.Sources.CalendarTime",
        make: make_calendar_time,
    },
    RegistryEntry {
        class_path: "CDL.Reals.Sources.TimeTable",
        make: make_real_time_table,
    },
    RegistryEntry {
        class_path: "CDL.Reals.Add",
        make: make_add,
    },
    RegistryEntry {
        class_path: "CDL.Reals.Subtract",
        make: make_subtract,
    },
    RegistryEntry {
        class_path: "CDL.Reals.Multiply",
        make: make_multiply,
    },
    RegistryEntry {
        class_path: "CDL.Reals.Divide",
        make: make_divide,
    },
    RegistryEntry {
        class_path: "CDL.Reals.Sqrt",
        make: make_sqrt,
    },
    RegistryEntry {
        class_path: "CDL.Reals.Sin",
        make: make_sin,
    },
    RegistryEntry {
        class_path: "CDL.Reals.Cos",
        make: make_cos,
    },
    RegistryEntry {
        class_path: "CDL.Reals.Tan",
        make: make_tan,
    },
    RegistryEntry {
        class_path: "CDL.Reals.Asin",
        make: make_asin,
    },
    RegistryEntry {
        class_path: "CDL.Reals.Acos",
        make: make_acos,
    },
    RegistryEntry {
        class_path: "CDL.Reals.Atan",
        make: make_atan,
    },
    RegistryEntry {
        class_path: "CDL.Reals.Atan2",
        make: make_atan2,
    },
    RegistryEntry {
        class_path: "CDL.Reals.Exp",
        make: make_exp,
    },
    RegistryEntry {
        class_path: "CDL.Reals.Log",
        make: make_log,
    },
    RegistryEntry {
        class_path: "CDL.Reals.Log10",
        make: make_log10,
    },
    RegistryEntry {
        class_path: "CDL.Reals.Average",
        make: make_average,
    },
    RegistryEntry {
        class_path: "CDL.Reals.Modulo",
        make: make_modulo,
    },
    RegistryEntry {
        class_path: "CDL.Reals.Round",
        make: make_round,
    },
    RegistryEntry {
        class_path: "CDL.Reals.AddParameter",
        make: make_add_parameter,
    },
    RegistryEntry {
        class_path: "CDL.Reals.MultiplyByParameter",
        make: make_multiply_by_parameter,
    },
    RegistryEntry {
        class_path: "CDL.Reals.Abs",
        make: make_abs,
    },
    RegistryEntry {
        class_path: "CDL.Reals.Min",
        make: make_min,
    },
    RegistryEntry {
        class_path: "CDL.Reals.Max",
        make: make_max,
    },
    RegistryEntry {
        class_path: "CDL.Reals.MultiMax",
        make: make_multi_max,
    },
    RegistryEntry {
        class_path: "CDL.Reals.MultiMin",
        make: make_multi_min,
    },
    RegistryEntry {
        class_path: "CDL.Reals.MultiSum",
        make: make_multi_sum,
    },
    RegistryEntry {
        class_path: "CDL.Reals.MatrixGain",
        make: make_matrix_gain,
    },
    RegistryEntry {
        class_path: "CDL.Reals.MatrixMax",
        make: make_matrix_max,
    },
    RegistryEntry {
        class_path: "CDL.Reals.MatrixMin",
        make: make_matrix_min,
    },
    RegistryEntry {
        class_path: "CDL.Reals.Sort",
        make: make_sort,
    },
    RegistryEntry {
        class_path: "CDL.Reals.Limiter",
        make: make_limiter,
    },
    RegistryEntry {
        class_path: "CDL.Reals.Line",
        make: make_line,
    },
    RegistryEntry {
        class_path: "CDL.Reals.Greater",
        make: make_greater,
    },
    RegistryEntry {
        class_path: "CDL.Reals.GreaterThreshold",
        make: make_greater_threshold,
    },
    RegistryEntry {
        class_path: "CDL.Reals.Hysteresis",
        make: make_hysteresis,
    },
    RegistryEntry {
        class_path: "CDL.Reals.Less",
        make: make_less,
    },
    RegistryEntry {
        class_path: "CDL.Reals.LessThreshold",
        make: make_less_threshold,
    },
    RegistryEntry {
        class_path: "CDL.Reals.Switch",
        make: make_switch,
    },
];

/// Upstream `Limiter.mo` (pin `a131864`) declares `uMax`/`uMin` with NO default value and an
/// initial-equation `assert(uMin < uMax)`; the engine errors on inversion and softens equality
/// to a warning.
pub(super) const LIMITER_PARAM_RULES: &[ParamRule] = &[
    ParamRule::Required {
        name: "uMax",
        kind: oce_model::ValueType::Real,
    },
    ParamRule::Required {
        name: "uMin",
        kind: oce_model::ValueType::Real,
    },
    ParamRule::RealLessOrEqual {
        lower: "uMin",
        upper: "uMax",
    },
    ParamRule::RealEqualWarning {
        left: "uMin",
        right: "uMax",
    },
];

/// Upstream declares these parameters with NO default value (pin `a131864`): `Round.n`
/// ("Number of digits to be round to"), `AddParameter.p`, `MultiplyByParameter.k`, and
/// `Sources/Constant.k`. Omitting one in a model is an authoring error that previously fell
/// through to a silent engine default (n=0 / p=0 / k=1 / k=0.0), silently changing behavior.
pub(super) const ROUND_PARAM_RULES: &[ParamRule] = &[ParamRule::Required {
    name: "n",
    kind: oce_model::ValueType::Integer,
}];

pub(super) const ADD_PARAMETER_PARAM_RULES: &[ParamRule] = &[ParamRule::Required {
    name: "p",
    kind: oce_model::ValueType::Real,
}];

pub(super) const MULTIPLY_BY_PARAMETER_PARAM_RULES: &[ParamRule] = &[ParamRule::Required {
    name: "k",
    kind: oce_model::ValueType::Real,
}];

pub(super) const REAL_CONSTANT_PARAM_RULES: &[ParamRule] = &[ParamRule::Required {
    name: "k",
    kind: oce_model::ValueType::Real,
}];

/// Upstream `Hysteresis.mo` (pin `a131864`) declares `uLow`/`uHigh` with NO default and an
/// initial-equation `assert(uHigh > uLow)`; mirrored like the Limiter pair (error on
/// inversion, warning on equality).
pub(super) const HYSTERESIS_PARAM_RULES: &[ParamRule] = &[
    ParamRule::Required {
        name: "uLow",
        kind: oce_model::ValueType::Real,
    },
    ParamRule::Required {
        name: "uHigh",
        kind: oce_model::ValueType::Real,
    },
    ParamRule::RealLessOrEqual {
        lower: "uLow",
        upper: "uHigh",
    },
    ParamRule::RealEqualWarning {
        left: "uLow",
        right: "uHigh",
    },
];

pub(super) const SOURCE_RAMP_PARAM_RULES: &[ParamRule] = &[
    ParamRule::Required {
        name: "duration",
        kind: oce_model::ValueType::Real,
    },
    ParamRule::RealGreaterOrEqual {
        name: "duration",
        min: MIN_SOURCE_RAMP_DURATION,
    },
];

pub(super) const SOURCE_SIN_PARAM_RULES: &[ParamRule] = &[
    ParamRule::Required {
        name: "freqHz",
        kind: oce_model::ValueType::Real,
    },
    ParamRule::Real { name: "amplitude" },
    ParamRule::Real { name: "freqHz" },
    ParamRule::Real { name: "phase" },
    ParamRule::Real { name: "offset" },
    ParamRule::Real { name: "startTime" },
];

pub(super) const CALENDAR_TIME_PARAM_RULES: &[ParamRule] = &[
    ParamRule::Required {
        name: "zerTim",
        kind: oce_model::ValueType::Enum(oce_model::EnumClassId::ZERO_TIME),
    },
    ParamRule::EnumMembers {
        name: "zerTim",
        members: ZERO_TIME_MEMBERS,
    },
    ParamRule::IntegerGreaterOrEqual {
        name: "yearRef",
        min: 2010,
    },
    ParamRule::IntegerLessOrEqualConstant {
        name: "yearRef",
        max: 2031,
    },
    ParamRule::RealFinite { name: "offset" },
];

pub(super) const REAL_TIMETABLE_PARAM_RULES: &[ParamRule] = &[
    ParamRule::TimeTableMatrix {
        base: "table",
        values: TimeTableValues::Real,
        time_scale: "timeScale",
        period: None,
        extrapolation: Some("extrapolation"),
    },
    ParamRule::TimeTableOffset {
        base: "offset",
        table: "table",
    },
    ParamRule::EnumMembers {
        name: "smoothness",
        members: SMOOTHNESS_MEMBERS,
    },
    ParamRule::EnumMembers {
        name: "extrapolation",
        members: EXTRAPOLATION_MEMBERS,
    },
    ParamRule::RealFiniteGreaterThan {
        name: "timeScale",
        min: 0.0,
    },
];

pub(super) const MULTI_REAL_PARAM_RULES: &[ParamRule] = &[
    ParamRule::Structural { name: "nin" },
    ParamRule::IntegerGreaterOrEqual {
        name: "nin",
        min: 0,
    },
    ParamRule::IntegerLessOrEqualConstant {
        name: "nin",
        max: MAX_RESOLVED_PORT_WIDTH as i64,
    },
];

pub(super) const MULTI_SUM_PARAM_RULES: &[ParamRule] = &[
    ParamRule::Structural { name: "nin" },
    ParamRule::IntegerGreaterOrEqual {
        name: "nin",
        min: 0,
    },
    ParamRule::IntegerLessOrEqualConstant {
        name: "nin",
        max: MAX_RESOLVED_PORT_WIDTH as i64,
    },
    ParamRule::RealArrayElements {
        base: "k",
        len: "nin",
    },
];

/// `MatrixGain` declares `K` alone: upstream's `nout = size(K, 1)` and `nin = size(K, 2)` are
/// protected, so the counts come from `K`'s cells (issue #773).
pub(super) const MATRIX_GAIN_PARAM_RULES: &[ParamRule] = &[ParamRule::RealMatrixElements {
    base: "K",
    default_rows: MATRIX_GAIN_NOUT_DEFAULT,
    default_cols: MATRIX_GAIN_NIN_DEFAULT,
}];

pub(super) const MATRIX_MAX_PARAM_RULES: &[ParamRule] = &[
    ParamRule::Required {
        name: "nRow",
        kind: oce_model::ValueType::Integer,
    },
    ParamRule::Required {
        name: "nCol",
        kind: oce_model::ValueType::Integer,
    },
    ParamRule::Structural { name: "nRow" },
    ParamRule::Structural { name: "nCol" },
    ParamRule::Structural { name: "rowMax" },
    ParamRule::Boolean { name: "rowMax" },
    ParamRule::IntegerGreaterOrEqual {
        name: "nRow",
        min: 1,
    },
    ParamRule::IntegerLessOrEqualConstant {
        name: "nRow",
        max: MAX_RESOLVED_PORT_WIDTH as i64,
    },
    ParamRule::IntegerGreaterOrEqual {
        name: "nCol",
        min: 1,
    },
    ParamRule::IntegerLessOrEqualConstant {
        name: "nCol",
        max: MAX_RESOLVED_PORT_WIDTH as i64,
    },
    ParamRule::IntegerProductLessOrEqualConstant {
        left: "nRow",
        right: "nCol",
        max: MAX_RESOLVED_PORT_WIDTH as i64,
    },
];

pub(super) const MATRIX_MIN_PARAM_RULES: &[ParamRule] = &[
    ParamRule::Required {
        name: "nRow",
        kind: oce_model::ValueType::Integer,
    },
    ParamRule::Required {
        name: "nCol",
        kind: oce_model::ValueType::Integer,
    },
    ParamRule::Structural { name: "nRow" },
    ParamRule::Structural { name: "nCol" },
    ParamRule::Structural { name: "rowMin" },
    ParamRule::Boolean { name: "rowMin" },
    ParamRule::IntegerGreaterOrEqual {
        name: "nRow",
        min: 1,
    },
    ParamRule::IntegerLessOrEqualConstant {
        name: "nRow",
        max: MAX_RESOLVED_PORT_WIDTH as i64,
    },
    ParamRule::IntegerGreaterOrEqual {
        name: "nCol",
        min: 1,
    },
    ParamRule::IntegerLessOrEqualConstant {
        name: "nCol",
        max: MAX_RESOLVED_PORT_WIDTH as i64,
    },
    ParamRule::IntegerProductLessOrEqualConstant {
        left: "nRow",
        right: "nCol",
        max: MAX_RESOLVED_PORT_WIDTH as i64,
    },
];

pub(super) const SORT_PARAM_RULES: &[ParamRule] = &[
    ParamRule::Structural { name: "nin" },
    ParamRule::Boolean { name: "ascending" },
    ParamRule::IntegerGreaterOrEqual {
        name: "nin",
        min: 0,
    },
    ParamRule::IntegerLessOrEqualConstant {
        name: "nin",
        max: MAX_RESOLVED_PORT_WIDTH as i64,
    },
];

fn make_constant(p: &ParamTable) -> Box<dyn Block> {
    Box::new(Constant {
        k: real_param(p, "k", CONSTANT_K_FALLBACK),
    })
}

fn make_civil_time(_p: &ParamTable) -> Box<dyn Block> {
    Box::new(CivilTime)
}

fn make_real_pulse(p: &ParamTable) -> Box<dyn Block> {
    Box::new(RealPulse {
        amplitude: real_param(p, "amplitude", PULSE_AMPLITUDE_DEFAULT),
        width: real_param(p, "width", PULSE_WIDTH_DEFAULT),
        period: real_param(p, "period", PULSE_PERIOD_FALLBACK),
        shift: real_param(p, "shift", PULSE_SHIFT_DEFAULT),
        offset: real_param(p, "offset", PULSE_OFFSET_DEFAULT),
    })
}

fn make_source_ramp(p: &ParamTable) -> Box<dyn Block> {
    Box::new(SourceRamp {
        height: real_param(p, "height", SOURCE_RAMP_HEIGHT_DEFAULT),
        duration: real_param(p, "duration", SOURCE_RAMP_DURATION_FALLBACK),
        offset: real_param(p, "offset", SOURCE_RAMP_OFFSET_DEFAULT),
        start_time: real_param(p, "startTime", SOURCE_RAMP_START_TIME_DEFAULT),
    })
}

fn make_source_sin(p: &ParamTable) -> Box<dyn Block> {
    Box::new(SourceSin {
        amplitude: real_param(p, "amplitude", SOURCE_SIN_AMPLITUDE_DEFAULT),
        freq_hz: real_param(p, "freqHz", SOURCE_SIN_FREQ_HZ_FALLBACK),
        phase: real_param(p, "phase", SOURCE_SIN_PHASE_DEFAULT),
        offset: real_param(p, "offset", SOURCE_SIN_OFFSET_DEFAULT),
        start_time: real_param(p, "startTime", SOURCE_SIN_START_TIME_DEFAULT),
    })
}

fn make_calendar_time(p: &ParamTable) -> Box<dyn Block> {
    Box::new(CalendarTime {
        zer_tim: zero_time_param(p, "zerTim", CALENDAR_ZERO_TIME_FALLBACK),
        year_ref: int_param(p, "yearRef", CALENDAR_YEAR_REF_DEFAULT),
        offset: real_param(p, "offset", CALENDAR_OFFSET_DEFAULT),
    })
}

fn make_real_time_table(p: &ParamTable) -> Box<dyn Block> {
    Box::new(RealTimeTable::from_params(p))
}

fn make_add(_p: &ParamTable) -> Box<dyn Block> {
    Box::new(Add)
}

fn make_subtract(_p: &ParamTable) -> Box<dyn Block> {
    Box::new(Subtract)
}

fn make_multiply(_p: &ParamTable) -> Box<dyn Block> {
    Box::new(Multiply)
}

fn make_divide(_p: &ParamTable) -> Box<dyn Block> {
    Box::new(Divide)
}

fn make_sqrt(_p: &ParamTable) -> Box<dyn Block> {
    Box::new(Sqrt)
}

fn make_sin(_p: &ParamTable) -> Box<dyn Block> {
    Box::new(Sin)
}

fn make_cos(_p: &ParamTable) -> Box<dyn Block> {
    Box::new(Cos)
}

fn make_tan(_p: &ParamTable) -> Box<dyn Block> {
    Box::new(Tan)
}

fn make_asin(_p: &ParamTable) -> Box<dyn Block> {
    Box::new(Asin)
}

fn make_acos(_p: &ParamTable) -> Box<dyn Block> {
    Box::new(Acos)
}

fn make_atan(_p: &ParamTable) -> Box<dyn Block> {
    Box::new(Atan)
}

fn make_atan2(_p: &ParamTable) -> Box<dyn Block> {
    Box::new(Atan2)
}

fn make_exp(_p: &ParamTable) -> Box<dyn Block> {
    Box::new(Exp)
}

fn make_log(_p: &ParamTable) -> Box<dyn Block> {
    Box::new(Log)
}

fn make_log10(_p: &ParamTable) -> Box<dyn Block> {
    Box::new(Log10)
}

fn make_average(_p: &ParamTable) -> Box<dyn Block> {
    Box::new(Average)
}

fn make_modulo(_p: &ParamTable) -> Box<dyn Block> {
    Box::new(Modulo)
}

fn make_round(p: &ParamTable) -> Box<dyn Block> {
    Box::new(Round {
        n: int_param(p, "n", ROUND_N_FALLBACK),
    })
}

fn make_add_parameter(p: &ParamTable) -> Box<dyn Block> {
    Box::new(AddParameter {
        p: real_param(p, "p", ADD_PARAMETER_P_FALLBACK),
    })
}

fn make_multiply_by_parameter(p: &ParamTable) -> Box<dyn Block> {
    Box::new(MultiplyByParameter {
        k: real_param(p, "k", MULTIPLY_BY_PARAMETER_K_FALLBACK),
    })
}

fn make_abs(_p: &ParamTable) -> Box<dyn Block> {
    Box::new(Abs)
}

fn make_min(_p: &ParamTable) -> Box<dyn Block> {
    Box::new(Min)
}

fn make_max(_p: &ParamTable) -> Box<dyn Block> {
    Box::new(Max)
}

fn make_multi_max(p: &ParamTable) -> Box<dyn Block> {
    Box::new(MultiMax::new(bounded_nin(p)))
}

fn make_multi_min(p: &ParamTable) -> Box<dyn Block> {
    Box::new(MultiMin::new(bounded_nin(p)))
}

fn make_multi_sum(p: &ParamTable) -> Box<dyn Block> {
    let nin = bounded_nin(p);
    let gains = vector_elements(p, "k", nin)
        .into_iter()
        .map(|value| real_or(value, MULTI_SUM_K_DEFAULT))
        .collect();
    Box::new(MultiSum::new(gains))
}

fn make_matrix_gain(p: &ParamTable) -> Box<dyn Block> {
    // The counts come from `K` (issue #773): its bound cells' largest row and column, or the
    // default 2×2 identity when no cell is bound. `nin`/`nout` are not parameters of the class.
    let cells = crate::bound_cells(p, "K");
    let (nout, nin) = if cells.count == 0 {
        (
            usize::try_from(MATRIX_GAIN_NOUT_DEFAULT).unwrap_or(0),
            usize::try_from(MATRIX_GAIN_NIN_DEFAULT).unwrap_or(0),
        )
    } else {
        (cells.rows, cells.cols)
    };
    let Some(product) = nout.checked_mul(nin) else {
        return Box::new(MatrixGain::new(0, 0, Vec::new()));
    };
    if product > MAX_RESOLVED_PORT_WIDTH {
        return Box::new(MatrixGain::new(0, 0, Vec::new()));
    }
    // Row-major, each cell read once (GitHub #643); a cell the load gate refuses to leave out
    // (the matrix must be complete) is the identity's only in a model built without it.
    let diagonal = (1..=nout).flat_map(|row| (1..=nin).map(move |col| row == col));
    let gains = matrix_elements(p, "K", nout, nin)
        .into_iter()
        .zip(diagonal)
        .map(|(value, diagonal)| real_or(value, if diagonal { 1.0 } else { 0.0 }))
        .collect();
    Box::new(MatrixGain::new(nin, nout, gains))
}

fn make_matrix_max(p: &ParamTable) -> Box<dyn Block> {
    Box::new(MatrixMax::new(
        bounded_usize_param(p, "nRow", MATRIX_EXTREME_NROW_FALLBACK),
        bounded_usize_param(p, "nCol", MATRIX_EXTREME_NCOL_FALLBACK),
        if bool_param(p, "rowMax", MATRIX_MAX_ROW_DEFAULT) {
            MatrixReductionAxis::Rows
        } else {
            MatrixReductionAxis::Columns
        },
    ))
}

fn make_matrix_min(p: &ParamTable) -> Box<dyn Block> {
    Box::new(MatrixMin::new(
        bounded_usize_param(p, "nRow", MATRIX_EXTREME_NROW_FALLBACK),
        bounded_usize_param(p, "nCol", MATRIX_EXTREME_NCOL_FALLBACK),
        if bool_param(p, "rowMin", MATRIX_MIN_ROW_DEFAULT) {
            MatrixReductionAxis::Rows
        } else {
            MatrixReductionAxis::Columns
        },
    ))
}

fn make_sort(p: &ParamTable) -> Box<dyn Block> {
    Box::new(Sort::new(
        bounded_usize_param(p, "nin", SORT_NIN_DEFAULT),
        bool_param(p, "ascending", SORT_ASCENDING_DEFAULT),
    ))
}

fn make_limiter(p: &ParamTable) -> Box<dyn Block> {
    Box::new(Limiter {
        u_min: real_param(p, "uMin", LIMITER_U_MIN_FALLBACK),
        u_max: real_param(p, "uMax", LIMITER_U_MAX_FALLBACK),
    })
}

fn make_line(p: &ParamTable) -> Box<dyn Block> {
    Box::new(line_from_params(p))
}

/// The `Line` its constructor builds from `p`, without boxing it: the checked-frame warning
/// reservation reads the same two limits the block runs with, and allocates nothing.
pub(crate) fn line_from_params(p: &ParamTable) -> Line {
    Line {
        limit_below: bool_param(p, "limitBelow", LINE_LIMIT_BELOW_DEFAULT),
        limit_above: bool_param(p, "limitAbove", LINE_LIMIT_ABOVE_DEFAULT),
    }
}

fn make_greater(p: &ParamTable) -> Box<dyn Block> {
    Box::new(Greater {
        h: real_param(p, "h", COMPARATOR_H_DEFAULT),
        pre_y_start: bool_param(p, "pre_y_start", COMPARATOR_PRE_Y_START_DEFAULT),
    })
}

fn make_greater_threshold(p: &ParamTable) -> Box<dyn Block> {
    Box::new(GreaterThreshold {
        t: real_param(p, "t", COMPARATOR_T_DEFAULT),
        h: real_param(p, "h", COMPARATOR_H_DEFAULT),
        pre_y_start: bool_param(p, "pre_y_start", COMPARATOR_PRE_Y_START_DEFAULT),
    })
}

fn make_hysteresis(p: &ParamTable) -> Box<dyn Block> {
    Box::new(Hysteresis {
        u_low: real_param(p, "uLow", HYSTERESIS_U_LOW_FALLBACK),
        u_high: real_param(p, "uHigh", HYSTERESIS_U_HIGH_FALLBACK),
        pre_y_start: bool_param(p, "pre_y_start", HYSTERESIS_PRE_Y_START_DEFAULT),
    })
}

fn make_less(p: &ParamTable) -> Box<dyn Block> {
    Box::new(Less {
        h: real_param(p, "h", COMPARATOR_H_DEFAULT),
        pre_y_start: bool_param(p, "pre_y_start", COMPARATOR_PRE_Y_START_DEFAULT),
    })
}

fn make_less_threshold(p: &ParamTable) -> Box<dyn Block> {
    Box::new(LessThreshold {
        t: real_param(p, "t", COMPARATOR_T_DEFAULT),
        h: real_param(p, "h", COMPARATOR_H_DEFAULT),
        pre_y_start: bool_param(p, "pre_y_start", COMPARATOR_PRE_Y_START_DEFAULT),
    })
}

fn make_switch(_p: &ParamTable) -> Box<dyn Block> {
    Box::new(Switch)
}

fn bounded_nin(p: &ParamTable) -> usize {
    let raw = int_param(p, "nin", MULTI_NIN_DEFAULT);
    usize::try_from(raw)
        .unwrap_or(0)
        .min(MAX_RESOLVED_PORT_WIDTH)
}

fn bounded_usize_param(p: &ParamTable, name: &str, default: i64) -> usize {
    usize::try_from(int_param(p, name, default))
        .unwrap_or(0)
        .min(MAX_RESOLVED_PORT_WIDTH)
}
