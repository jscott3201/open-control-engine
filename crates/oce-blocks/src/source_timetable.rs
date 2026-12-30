//! Typed `CDL.*.Sources.TimeTable` blocks.
//!
//! These source roots read only scheduler-provided model time and resolved table parameters. Reals
//! delegate to the same table semantics as `Modelica.Blocks.Sources.CombiTimeTable`; Integer and
//! Logical variants follow the Buildings CDL periodic step-table sources.

use crate::numeric::Expression;
use alloc::borrow::Cow;
use alloc::{vec, vec::Vec};

use oce_model::{EnumClassId, ParamTable, Value};

use crate::constructed::buffer_words;
use crate::math;
use crate::numeric::Probe;
use crate::{
    Block, BlockKind, BlockSignature, Ctx, FeedthroughInputs, MAX_RESOLVED_PORT_WIDTH, PortKind,
    PortShape, ResolvedBlockSignature, SMALL, Time, emit_real,
};

/// The smallest `period` of `CDL.Integers.Sources.TimeTable` and `CDL.Logical.Sources.TimeTable`, in
/// seconds, from the pinned Buildings sources. The parameter check of `oce-validate` reads it too.
pub const MIN_TIMETABLE_PERIOD: f64 = 1.0e-6;

/// Source-verified `CDL.Types.Smoothness` members in ordinal order.
pub(crate) const SMOOTHNESS_MEMBERS: &[&str] = &["LinearSegments", "ConstantSegments"];

/// Source-verified `CDL.Types.Extrapolation` members in ordinal order.
pub(crate) const EXTRAPOLATION_MEMBERS: &[&str] = &["HoldLastPoint", "LastTwoPoints", "Periodic"];

/// Published catalog default for the `timeScale` parameter of every TimeTable class.
///
/// Also the coercion target for explicit non-finite or non-positive `timeScale` values:
/// the resolver-side filter keeps table construction total for hand-built parameter
/// tables that the published `RealFiniteGreaterThan` rule never validated.
pub(crate) const TIMETABLE_TIME_SCALE_DEFAULT: f64 = 1.0;
/// Published catalog default member for `CDL.Reals.Sources.TimeTable.smoothness`.
pub(crate) const TIMETABLE_SMOOTHNESS_DEFAULT_MEMBER: &str = SMOOTHNESS_MEMBERS[0]; // LinearSegments
/// Published catalog default member for `CDL.Reals.Sources.TimeTable.extrapolation`.
pub(crate) const TIMETABLE_EXTRAPOLATION_DEFAULT_MEMBER: &str = EXTRAPOLATION_MEMBERS[2]; // Periodic
/// Published catalog default for each `CDL.Reals.Sources.TimeTable.offset` element.
pub(crate) const TIMETABLE_OFFSET_DEFAULT: f64 = 0.0;
/// Defensive totality fallback for required `period`; deliberately unpublished.
const TIMETABLE_PERIOD_FALLBACK: f64 = 1.0;

/// Interpolation mode for `CDL.Reals.Sources.TimeTable`.
///
/// ```compile_fail,E0004
/// use oce_blocks::TimeTableSmoothness::{self, *};
/// fn inspect(value: TimeTableSmoothness) {
///     match value {
///         LinearSegments | ConstantSegments => (),
///     }
/// }
/// ```
///
/// ```
/// use oce_blocks::TimeTableSmoothness::{self, *};
/// fn inspect(value: TimeTableSmoothness) {
///     match value {
///         LinearSegments | ConstantSegments => (),
///         _ => (),
///     }
/// }
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum TimeTableSmoothness {
    // Adding a variant: add it to the `compile_fail` pin above and its compiling counterpart.
    /// Interpolate linearly between tabulated points.
    LinearSegments,
    /// Hold the previous tabulated point until the next time stamp.
    ConstantSegments,
}

impl TimeTableSmoothness {
    pub(crate) fn from_value(value: &Value) -> Option<Self> {
        match value {
            Value::Enum {
                class: EnumClassId::SMOOTHNESS,
                ordinal: 1,
            } => Some(Self::LinearSegments),
            Value::Enum {
                class: EnumClassId::SMOOTHNESS,
                ordinal: 2,
            } => Some(Self::ConstantSegments),
            // No ordinal or string stand-in: the load gate and the blob decoder refuse them
            // (the owner's ruling R2 on issue #734).
            _ => None,
        }
    }
}

/// Maps a `CDL.Types.Smoothness` member token from [`SMOOTHNESS_MEMBERS`] to its variant.
///
/// Panics on any other token; callers pass only member consts defined in this module.
pub(crate) fn smoothness_from_member(member: &str) -> TimeTableSmoothness {
    match member {
        "LinearSegments" => TimeTableSmoothness::LinearSegments,
        "ConstantSegments" => TimeTableSmoothness::ConstantSegments,
        _ => unreachable!("smoothness member tokens come from SMOOTHNESS_MEMBERS in this module"),
    }
}

/// Extrapolation mode for `CDL.Reals.Sources.TimeTable`.
///
/// ```compile_fail,E0004
/// use oce_blocks::TimeTableExtrapolation::{self, *};
/// fn inspect(value: TimeTableExtrapolation) {
///     match value {
///         HoldLastPoint | LastTwoPoints | Periodic => (),
///     }
/// }
/// ```
///
/// ```
/// use oce_blocks::TimeTableExtrapolation::{self, *};
/// fn inspect(value: TimeTableExtrapolation) {
///     match value {
///         HoldLastPoint | LastTwoPoints | Periodic => (),
///         _ => (),
///     }
/// }
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum TimeTableExtrapolation {
    // Adding a variant: add it to the `compile_fail` pin above and its compiling counterpart.
    /// Hold the boundary value outside the table scope.
    HoldLastPoint,
    /// Extrapolate linearly through the first or last two distinct table points.
    LastTwoPoints,
    /// Repeat the table range periodically.
    Periodic,
}

impl TimeTableExtrapolation {
    pub(crate) fn from_value(value: &Value) -> Option<Self> {
        match value {
            Value::Enum {
                class: EnumClassId::EXTRAPOLATION,
                ordinal: 1,
            } => Some(Self::HoldLastPoint),
            Value::Enum {
                class: EnumClassId::EXTRAPOLATION,
                ordinal: 2,
            } => Some(Self::LastTwoPoints),
            Value::Enum {
                class: EnumClassId::EXTRAPOLATION,
                ordinal: 3,
            } => Some(Self::Periodic),
            // No ordinal or string stand-in: the load gate and the blob decoder refuse them
            // (the owner's ruling R2 on issue #734).
            _ => None,
        }
    }
}

/// Maps a `CDL.Types.Extrapolation` member token from [`EXTRAPOLATION_MEMBERS`] to its
/// variant.
///
/// Panics on any other token; callers pass only member consts defined in this module.
pub(crate) fn extrapolation_from_member(member: &str) -> TimeTableExtrapolation {
    match member {
        "HoldLastPoint" => TimeTableExtrapolation::HoldLastPoint,
        "LastTwoPoints" => TimeTableExtrapolation::LastTwoPoints,
        "Periodic" => TimeTableExtrapolation::Periodic,
        _ => unreachable!(
            "extrapolation member tokens come from EXTRAPOLATION_MEMBERS in this module"
        ),
    }
}

#[derive(Clone, Copy, Debug)]
enum Sample {
    Row(usize),
    Linear { lo: usize, hi: usize, alpha: f64 },
}

#[derive(Clone, Debug)]
struct TableData {
    times: Vec<f64>,
    values: Vec<f64>,
    nout: usize,
}

impl TableData {
    fn fallback() -> Self {
        Self {
            times: vec![0.0],
            values: vec![0.0],
            nout: 1,
        }
    }

    fn from_params(params: &ParamTable) -> Self {
        let Some((rows, cols)) = inferred_matrix_shape(params, "table") else {
            return Self::fallback();
        };
        if rows == 0
            || cols < 2
            || rows
                .checked_mul(cols)
                .is_none_or(|n| n > MAX_RESOLVED_PORT_WIDTH)
        {
            return Self::fallback();
        }
        let nout = cols - 1;
        let mut times = vec![0.0; rows];
        let mut values = vec![0.0; rows * nout];
        for (name, value) in &params.values {
            let Some((row, col)) = parse_matrix_param_name(name.as_ref(), "table") else {
                continue;
            };
            if row == 0 || col == 0 || row > rows || col > cols {
                continue;
            }
            let Some(v) = numeric_value(value) else {
                continue;
            };
            if col == 1 {
                times[row - 1] = v;
            } else {
                values[(row - 1) * nout + (col - 2)] = v;
            }
        }
        let time_scale = find_param(params, "timeScale")
            .and_then(numeric_value)
            .filter(|value| value.is_finite() && *value > 0.0)
            .unwrap_or(TIMETABLE_TIME_SCALE_DEFAULT);
        for time in &mut times {
            *time *= time_scale;
        }
        Self {
            times,
            values,
            nout,
        }
    }

    /// The words the two buffers hold, for [`Block::constructed_words`].
    fn words(&self) -> usize {
        buffer_words(&self.times) + buffer_words(&self.values)
    }

    fn rows(&self) -> usize {
        self.times.len()
    }

    fn value(&self, row: usize, out: usize) -> f64 {
        self.values[row * self.nout + out]
    }

    fn time(&self, row: usize, probe: Probe<'_>) -> Time {
        // timeScale is applied at construction. A scaled time is live when consulted.
        probe.real(Expression::ScaledTableTime, self.times[row])
    }

    fn sample(
        &self,
        ctx: &Ctx<'_>,
        smoothness: TimeTableSmoothness,
        extrapolation: TimeTableExtrapolation,
    ) -> Sample {
        let t = ctx.t();
        let probe = ctx.numeric;
        if self.rows() == 1 || !t.is_finite() {
            return Sample::Row(0);
        }
        let t = match extrapolation {
            TimeTableExtrapolation::Periodic => self.periodic_time(t, probe),
            TimeTableExtrapolation::HoldLastPoint | TimeTableExtrapolation::LastTwoPoints => t,
        };
        if t < self.time(0, probe) {
            return match extrapolation {
                TimeTableExtrapolation::LastTwoPoints => self.boundary_linear(true, t, probe),
                _ => Sample::Row(0),
            };
        }
        if t > self.time(self.rows() - 1, probe) {
            return match extrapolation {
                TimeTableExtrapolation::LastTwoPoints => self.boundary_linear(false, t, probe),
                _ => Sample::Row(self.rows() - 1),
            };
        }
        if let Some(row) = self
            .times
            .iter()
            .rposition(|&time| probe.real(Expression::ScaledTableTime, time) == t)
        {
            return Sample::Row(row);
        }
        let hi = self
            .times
            .partition_point(|&time| probe.real(Expression::ScaledTableTime, time) <= t);
        let lo = hi.saturating_sub(1);
        if smoothness == TimeTableSmoothness::ConstantSegments {
            return Sample::Row(lo);
        }
        self.linear_between(lo, hi, t, probe)
    }

    fn periodic_time(&self, t: Time, probe: Probe<'_>) -> Time {
        let range = probe.real(
            Expression::PeriodicRange,
            self.time(self.rows() - 1, probe) - self.time(0, probe),
        );
        if !range.is_finite() || range <= 0.0 {
            return self.times[0];
        }
        let elapsed = probe.real(Expression::TableElapsedTime, t - self.times[0]);
        probe.real(
            Expression::PeriodicTableTime,
            self.times[0] + math::rem_euclid(elapsed, range),
        )
    }

    fn boundary_linear(&self, before: bool, t: Time, probe: Probe<'_>) -> Sample {
        let Some((lo, hi)) = self.boundary_rows(before, probe) else {
            return Sample::Row(if before { 0 } else { self.rows() - 1 });
        };
        self.linear_between(lo, hi, t, probe)
    }

    fn boundary_rows(&self, before: bool, probe: Probe<'_>) -> Option<(usize, usize)> {
        if before {
            let first = self.time(0, probe);
            let hi = self
                .times
                .iter()
                .position(|&time| probe.real(Expression::ScaledTableTime, time) > first)?;
            Some((0, hi))
        } else {
            let last = self.time(self.rows() - 1, probe);
            let lo = self
                .times
                .iter()
                .rposition(|&time| probe.real(Expression::ScaledTableTime, time) < last)?;
            Some((lo, self.rows() - 1))
        }
    }

    fn linear_between(&self, lo: usize, hi: usize, t: Time, probe: Probe<'_>) -> Sample {
        let t_lo = self.time(lo, probe);
        let t_hi = self.time(hi, probe);
        let span = probe.real(Expression::SegmentDuration, t_hi - t_lo);
        if span == 0.0 || !span.is_finite() {
            return Sample::Row(lo);
        }
        Sample::Linear {
            lo,
            hi,
            alpha: probe.real(
                Expression::InterpolationFraction,
                probe.real(Expression::SegmentElapsedTime, t - t_lo) / span,
            ),
        }
    }
}

/// `CDL.Reals.Sources.TimeTable` - Real table lookup with interpolation and extrapolation.
#[derive(Clone, Debug)]
pub struct RealTimeTable {
    table: TableData,
    smoothness: TimeTableSmoothness,
    extrapolation: TimeTableExtrapolation,
    offsets: Vec<f64>,
    outputs: Vec<PortKind>,
}

impl RealTimeTable {
    pub(crate) fn from_params(params: &ParamTable) -> Self {
        let table = TableData::from_params(params);
        let smoothness = find_param(params, "smoothness")
            .and_then(TimeTableSmoothness::from_value)
            .unwrap_or_else(|| smoothness_from_member(TIMETABLE_SMOOTHNESS_DEFAULT_MEMBER));
        let extrapolation = find_param(params, "extrapolation")
            .and_then(TimeTableExtrapolation::from_value)
            .unwrap_or_else(|| extrapolation_from_member(TIMETABLE_EXTRAPOLATION_DEFAULT_MEMBER));
        let offsets = read_offsets(params, table.nout);
        Self::new(table, smoothness, extrapolation, offsets)
    }

    fn new(
        table: TableData,
        smoothness: TimeTableSmoothness,
        extrapolation: TimeTableExtrapolation,
        offsets: Vec<f64>,
    ) -> Self {
        let outputs = PortShape::new(PortKind::Real, table.nout).to_kinds();
        Self {
            table,
            smoothness,
            extrapolation,
            offsets,
            outputs,
        }
    }
}

impl Default for RealTimeTable {
    fn default() -> Self {
        Self::new(
            TableData::fallback(),
            smoothness_from_member(TIMETABLE_SMOOTHNESS_DEFAULT_MEMBER),
            extrapolation_from_member(TIMETABLE_EXTRAPOLATION_DEFAULT_MEMBER),
            vec![TIMETABLE_OFFSET_DEFAULT],
        )
    }
}

impl Block for RealTimeTable {
    fn signature(&self) -> &'static BlockSignature {
        static SIG: BlockSignature = BlockSignature {
            class_path: "CDL.Reals.Sources.TimeTable",
            inputs: &[],
            outputs: &[PortKind::Real],
            stateful: false,
        };
        &SIG
    }

    fn resolved_signature(&self) -> ResolvedBlockSignature<'_> {
        ResolvedBlockSignature {
            class_path: self.signature().class_path,
            inputs: Cow::Borrowed(&[]),
            outputs: Cow::Borrowed(self.outputs.as_slice()),
        }
    }

    fn constructed_words(&self) -> usize {
        self.table.words() + buffer_words(&self.offsets) + buffer_words(&self.outputs)
    }

    fn kind(&self) -> BlockKind {
        BlockKind::Algebraic
    }

    fn feeds_through(&self, _in_idx: usize, _out_idx: usize) -> bool {
        false
    }

    fn feedthrough_inputs(&self, _out_idx: usize) -> FeedthroughInputs {
        FeedthroughInputs::NONE
    }

    fn step_algebraic(&self, ctx: &Ctx<'_>, _inputs: &[Value], emit: &mut dyn FnMut(usize, Value)) {
        let sample = self.table.sample(ctx, self.smoothness, self.extrapolation);
        for out in 0..self.table.nout {
            if ctx.numeric.is_faulted() {
                return;
            }
            let value = match sample {
                Sample::Row(row) => self.table.value(row, out),
                Sample::Linear { lo, hi, alpha } => {
                    let y0 = self.table.value(lo, out);
                    let delta = ctx
                        .numeric
                        .real(Expression::TableDifference, self.table.value(hi, out) - y0);
                    let increment = ctx.numeric.real(Expression::TableIncrement, alpha * delta);
                    ctx.numeric
                        .real(Expression::InterpolatedValue, y0 + increment)
                }
            };
            emit_real(out, value + self.offsets[out], emit);
        }
    }
}

/// `CDL.Integers.Sources.TimeTable` - periodic Integer step table.
#[derive(Clone, Debug)]
pub struct IntegerTimeTable {
    table: TableData,
    period: f64,
    outputs: Vec<PortKind>,
}

impl IntegerTimeTable {
    pub(crate) fn from_params(params: &ParamTable) -> Self {
        Self::new(
            TableData::from_params(params),
            find_param(params, "period")
                .and_then(numeric_value)
                .unwrap_or(TIMETABLE_PERIOD_FALLBACK),
        )
    }

    fn new(table: TableData, period: f64) -> Self {
        Self {
            outputs: PortShape::new(PortKind::Integer, table.nout).to_kinds(),
            table,
            period,
        }
    }

    fn period_eff(&self) -> f64 {
        if self.period.is_finite() && self.period >= MIN_TIMETABLE_PERIOD {
            self.period
        } else {
            TIMETABLE_PERIOD_FALLBACK
        }
    }

    fn row_at(&self, ctx: &Ctx<'_>) -> usize {
        let t = ctx.t();
        if self.table.rows() == 1 || !t.is_finite() {
            return 0;
        }
        let t_shifted = math::rem_euclid(t, self.period_eff());
        self.table
            .times
            .iter()
            .rposition(|time| {
                t_shifted
                    >= ctx.numeric.real(Expression::ScaledTableTime, *time) - MIN_TIMETABLE_PERIOD
            })
            .unwrap_or(0)
    }

    fn value(&self, ctx: &Ctx<'_>, row: usize, out: usize) -> i64 {
        integer_table_value(
            ctx.numeric
                .real(Expression::IntegerTableEntry, self.table.value(row, out)),
        )
    }
}

impl Default for IntegerTimeTable {
    fn default() -> Self {
        Self::new(TableData::fallback(), TIMETABLE_PERIOD_FALLBACK)
    }
}

impl Block for IntegerTimeTable {
    fn signature(&self) -> &'static BlockSignature {
        static SIG: BlockSignature = BlockSignature {
            class_path: "CDL.Integers.Sources.TimeTable",
            inputs: &[],
            outputs: &[PortKind::Integer],
            stateful: false,
        };
        &SIG
    }

    fn resolved_signature(&self) -> ResolvedBlockSignature<'_> {
        ResolvedBlockSignature {
            class_path: self.signature().class_path,
            inputs: Cow::Borrowed(&[]),
            outputs: Cow::Borrowed(self.outputs.as_slice()),
        }
    }

    fn constructed_words(&self) -> usize {
        self.table.words() + buffer_words(&self.outputs)
    }

    fn kind(&self) -> BlockKind {
        BlockKind::Algebraic
    }

    fn feeds_through(&self, _in_idx: usize, _out_idx: usize) -> bool {
        false
    }

    fn feedthrough_inputs(&self, _out_idx: usize) -> FeedthroughInputs {
        FeedthroughInputs::NONE
    }

    fn step_algebraic(&self, ctx: &Ctx<'_>, _inputs: &[Value], emit: &mut dyn FnMut(usize, Value)) {
        let row = self.row_at(ctx);
        for out in 0..self.table.nout {
            emit(out, Value::Integer(self.value(ctx, row, out)));
        }
    }
}

/// `CDL.Logical.Sources.TimeTable` - periodic Boolean step table.
#[derive(Clone, Debug)]
pub struct LogicalTimeTable {
    inner: IntegerTimeTable,
    outputs: Vec<PortKind>,
}

impl LogicalTimeTable {
    pub(crate) fn from_params(params: &ParamTable) -> Self {
        Self::new(IntegerTimeTable::from_params(params))
    }

    fn new(inner: IntegerTimeTable) -> Self {
        Self {
            outputs: PortShape::new(PortKind::Boolean, inner.table.nout).to_kinds(),
            inner,
        }
    }
}

impl Default for LogicalTimeTable {
    fn default() -> Self {
        Self::new(IntegerTimeTable::default())
    }
}

impl Block for LogicalTimeTable {
    fn signature(&self) -> &'static BlockSignature {
        static SIG: BlockSignature = BlockSignature {
            class_path: "CDL.Logical.Sources.TimeTable",
            inputs: &[],
            outputs: &[PortKind::Boolean],
            stateful: false,
        };
        &SIG
    }

    fn resolved_signature(&self) -> ResolvedBlockSignature<'_> {
        ResolvedBlockSignature {
            class_path: self.signature().class_path,
            inputs: Cow::Borrowed(&[]),
            outputs: Cow::Borrowed(self.outputs.as_slice()),
        }
    }

    fn constructed_words(&self) -> usize {
        self.inner.constructed_words() + buffer_words(&self.outputs)
    }

    fn kind(&self) -> BlockKind {
        BlockKind::Algebraic
    }

    fn feeds_through(&self, _in_idx: usize, _out_idx: usize) -> bool {
        false
    }

    fn feedthrough_inputs(&self, _out_idx: usize) -> FeedthroughInputs {
        FeedthroughInputs::NONE
    }

    fn step_algebraic(&self, ctx: &Ctx<'_>, _inputs: &[Value], emit: &mut dyn FnMut(usize, Value)) {
        let row = self.inner.row_at(ctx);
        for out in 0..self.inner.table.nout {
            emit(out, Value::Boolean(self.inner.value(ctx, row, out) > 0));
        }
    }
}

fn read_offsets(params: &ParamTable, nout: usize) -> Vec<f64> {
    let mut offsets = vec![TIMETABLE_OFFSET_DEFAULT; nout];
    for (name, value) in &params.values {
        let Some(idx) = parse_array_param_name(name.as_ref(), "offset") else {
            continue;
        };
        if (1..=nout).contains(&idx)
            && let Some(value) = numeric_value(value)
        {
            offsets[idx - 1] = value;
        }
    }
    offsets
}

fn inferred_matrix_shape(params: &ParamTable, base: &str) -> Option<(usize, usize)> {
    let mut rows = 0_usize;
    let mut cols = 0_usize;
    for (name, _) in &params.values {
        let Some((row, col)) = parse_matrix_param_name(name.as_ref(), base) else {
            continue;
        };
        rows = rows.max(row);
        cols = cols.max(col);
    }
    Some((rows, cols)).filter(|(rows, cols)| *rows > 0 && *cols > 0)
}

pub(crate) fn parse_matrix_param_name(name: &str, base: &str) -> Option<(usize, usize)> {
    let suffix = name.strip_prefix(base)?.strip_prefix('_')?;
    let (row, col) = suffix.split_once('_')?;
    if col.contains('_') {
        return None;
    }
    Some((row.parse().ok()?, col.parse().ok()?))
}

pub(crate) fn parse_array_param_name(name: &str, base: &str) -> Option<usize> {
    let suffix = name.strip_prefix(base)?.strip_prefix('_')?;
    if suffix.contains('_') {
        return None;
    }
    suffix.parse().ok()
}

pub(crate) fn numeric_value(value: &Value) -> Option<f64> {
    match value {
        Value::Real(v) => Some(*v),
        Value::Integer(v) => Some(*v as f64),
        _ => None,
    }
}

fn find_param<'a>(params: &'a ParamTable, name: &str) -> Option<&'a Value> {
    params
        .values
        .iter()
        .find(|(n, _)| n.as_ref() == name)
        .map(|(_, v)| v)
}

fn integer_table_value(value: f64) -> i64 {
    let shifted = value + SMALL;
    if shifted.is_finite() && shifted >= i64::MIN as f64 && shifted <= i64::MAX as f64 {
        math::floor(shifted) as i64
    } else {
        0
    }
}
