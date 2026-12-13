//! `oce replay`: one fresh engine, a bounded CSV source and one trace.

mod json;
mod mapping;

#[cfg(test)]
#[test]
fn a_csv_growing_after_the_size_check_is_refused() {
    use super::steps::with_adversary;
    use std::{cell::Cell, fs, rc::Rc};

    let path = std::env::temp_dir().join(format!("oce-replay-growth-{}.csv", std::process::id()));
    let csv = b"time,TZon,TSet\n0,293,295\n";
    fs::write(&path, csv).unwrap();
    let steps = Rc::new(Cell::new(0));
    let counter = steps.clone();
    with_adversary(Some(Box::new(move || counter.set(counter.get() + 1))));
    let read = || Root::read_document(&path, csv.len());
    assert_eq!(read().unwrap().bytes, csv);
    let mut remaining = steps.get();
    let grow = path.clone();
    with_adversary(Some(Box::new(move || {
        remaining -= 1;
        if remaining == 0 {
            fs::OpenOptions::new()
                .write(true)
                .open(&grow)
                .unwrap()
                .set_len(csv.len() as u64 + 1)
                .unwrap();
        }
    })));
    let result = read();
    with_adversary(None);
    fs::remove_file(path).unwrap();
    assert_eq!(result.err().unwrap().0, codes::INPUT_TOO_LARGE);
}

use std::ffi::OsString;
use std::path::Path;

use clap::ValueEnum;
use oce_api::{ExecutionMode, NonFiniteInputPolicy};
use oce_replay::{
    CsvFormat, CsvSource, CsvTime, DuplicateTime, FrameStatus, OnRefusal, Replay, ReplayError,
    ReplayLimits, ReplayOptions, TimeBase, TimeOrigin, Trace, TraceOptions,
};
use serde_json::Value;

use super::{Outcome, contained::Root, id, report_for};
use crate::report::{Facts, Report};
use crate::{Exit, IdForm, Streams, codes, input};

#[derive(Clone, Copy, Debug, ValueEnum)]
enum Mode {
    Checked,
    Reference,
}

#[derive(Clone, Copy, Debug, ValueEnum)]
enum Format {
    Json,
    Canonical,
}

#[derive(Clone, Copy, Debug, ValueEnum)]
enum NonFinite {
    Refuse,
    Admit,
}

#[derive(Clone, Copy, Debug, ValueEnum)]
enum Duplicate {
    Refuse,
    Allow,
}

#[derive(Clone, Copy, Debug, ValueEnum)]
enum Refusal {
    Stop,
    Continue,
}

/// Replay arguments. The two paths are supplied by the caller, never read from a document.
#[derive(Debug, clap::Args)]
pub(crate) struct Args {
    /// Subject (.jsonld or .cxf.json, .oce, .json); - for stdin with --from.
    file: OsString,
    /// CSV observations; - for stdin when the subject is a file.
    csv: OsString,
    /// Override the subject form.
    #[arg(long)]
    from: Option<IdForm>,
    /// JSON report or raw OCETRACE bytes.
    #[arg(long, default_value = "json")]
    format: Format,
    /// Numeric execution contract, recorded in the trace.
    #[arg(long, default_value = "checked")]
    mode: Mode,
    /// Admission of infinities. NaN is always missing.
    #[arg(long, default_value = "refuse")]
    non_finite: NonFinite,
    /// CSV header for model seconds, or RFC 3339 instants with --origin.
    #[arg(long, default_value = "time")]
    time_column: String,
    /// RFC 3339 instant corresponding to model second zero.
    #[arg(long)]
    origin: Option<String>,
    /// Sample on a regular grid in seconds instead of at recorded times.
    #[arg(long, allow_negative_numbers = true)]
    grid_step: Option<f64>,
    /// First grid tick in model seconds (default 0).
    #[arg(long, requires = "grid_step", allow_negative_numbers = true)]
    grid_start: Option<f64>,
    /// Treatment of equal source times.
    #[arg(long, default_value = "refuse")]
    duplicate_time: Duplicate,
    /// Stop after the refused row or record it and continue.
    #[arg(long, default_value = "stop")]
    on_refusal: Refusal,
    /// Override an input's short CSV name (repeatable; input is a path or unique suffix).
    #[arg(long, value_name = "INPUT=COLUMN")]
    map: Vec<String>,
    /// Default missing-sample policy: refuse, skip or hold:SECONDS.
    #[arg(long, default_value = "refuse")]
    missing: String,
    /// Per-input override; also accepts fallback:VALUE (repeatable).
    #[arg(long, value_name = "INPUT=POLICY")]
    missing_for: Vec<String>,
    /// Include the submitted input columns.
    #[arg(long)]
    retain_inputs: bool,
    /// Snapshot every Nth row.
    #[arg(long, value_name = "N")]
    snapshot_every: Option<u64>,
    /// Snapshot at this zero-based row (repeatable).
    #[arg(long, value_name = "ROW")]
    snapshot_at: Vec<u64>,
    /// Lower the source data-row cap.
    #[arg(long, default_value_t = ReplayLimits::MAX.max_rows)]
    max_rows: u64,
    /// Lower the column cap (includes time).
    #[arg(long, default_value_t = ReplayLimits::MAX.max_columns)]
    max_columns: u32,
    /// Lower the per-cell byte cap.
    #[arg(long, default_value_t = ReplayLimits::MAX.max_cell_bytes)]
    max_cell_bytes: u32,
    /// Lower the CSV byte cap.
    #[arg(long, default_value_t = ReplayLimits::MAX.max_source_bytes)]
    max_source_bytes: u64,
    /// Lower the attempted-frame cap.
    #[arg(long, default_value_t = ReplayLimits::MAX.max_frames)]
    max_frames: u64,
    /// Lower the trace byte cap.
    #[arg(long, default_value_t = ReplayLimits::MAX.max_trace_bytes)]
    max_trace_bytes: u64,
}

impl Args {
    /// Check the same run invariants as `Replay::new` before opening either input.
    fn validated_options(&self) -> Result<(ReplayOptions, CsvFormat), ReplayError> {
        let options = self.options();
        options.limits.validate()?;
        if let TimeBase::Grid { t0, step } = options.time
            && !(t0.is_finite() && step.is_finite() && step > 0.0)
        {
            return Err(ReplayError::InvalidTimeBase);
        }
        if options.trace.snapshot_every == Some(0) {
            return Err(ReplayError::InvalidTraceOptions);
        }
        let mut format = CsvFormat::seconds(&self.time_column);
        if let Some(origin) = &self.origin {
            format.time = CsvTime::Instant {
                origin: TimeOrigin::parse(origin)?,
            };
        }
        Ok((options, format))
    }

    fn options(&self) -> ReplayOptions {
        let time = self
            .grid_step
            .map_or(TimeBase::Recorded, |step| TimeBase::Grid {
                t0: self.grid_start.unwrap_or(0.0),
                step,
            });
        ReplayOptions {
            duplicate_time: match self.duplicate_time {
                Duplicate::Allow => DuplicateTime::Allow,
                Duplicate::Refuse => DuplicateTime::Refuse,
            },
            non_finite: match self.non_finite {
                NonFinite::Admit => NonFiniteInputPolicy::Admit,
                NonFinite::Refuse => NonFiniteInputPolicy::Refuse,
            },
            on_refusal: match self.on_refusal {
                Refusal::Stop => OnRefusal::Stop,
                Refusal::Continue => OnRefusal::RecordAndContinue,
            },
            trace: TraceOptions {
                inputs: self.retain_inputs,
                snapshot_every: self.snapshot_every,
                snapshot_at: self.snapshot_at.clone(),
            },
            limits: ReplayLimits {
                max_rows: self.max_rows,
                max_columns: self.max_columns,
                max_cell_bytes: self.max_cell_bytes,
                max_source_bytes: self.max_source_bytes,
                max_frames: self.max_frames,
                max_trace_bytes: self.max_trace_bytes,
                ..ReplayLimits::MAX
            },
            ..ReplayOptions::new(time)
        }
    }
}

pub(crate) fn run(args: &Args, streams: &mut Streams<'_>) -> Outcome {
    let mut report = report_for("replay", &args.file);
    report.set("form", Value::Null);
    report.place("csv", input::display_name(&args.csv));
    report.set("csv", Value::from(input::display_name(&args.csv)));
    let trace = match execute(args, streams, &mut report) {
        Ok(trace) => trace,
        Err(()) => {
            report.verdict("refused: no trace");
            return Outcome::with_exit(Exit::Error, report);
        }
    };
    let executed = trace
        .status()
        .iter()
        .filter(|&&s| FrameStatus::from_byte(s).is_some_and(FrameStatus::executed))
        .count();
    let ok = executed > 0 && executed == trace.rows();
    let exit = if ok { Exit::Yes } else { Exit::No };
    report.verdict(format!("{executed} of {} frames executed", trace.rows()));
    let bytes = match args.format {
        Format::Canonical => trace.canonical_bytes(),
        Format::Json => match json::encode(&report, ok, &trace) {
            Some(bytes) => bytes,
            None => {
                report.error(
                    codes::REPORT_TOO_LARGE,
                    "the replay report exceeds 32 MiB; use --format canonical",
                    None,
                );
                report.verdict("refused: report too large");
                return Outcome::with_exit(Exit::Error, report);
            }
        },
    };
    Outcome::verdict(exit, report, bytes)
}

fn execute(args: &Args, streams: &mut Streams<'_>, report: &mut Report) -> Result<Trace, ()> {
    if input::is_stdin(&args.file) && input::is_stdin(&args.csv) {
        report.error(
            codes::STDIN_TWICE,
            "only one of the subject and CSV may be stdin",
            None,
        );
        return Err(());
    }
    let (options, format) = args
        .validated_options()
        .map_err(|e| report.error(codes::REPLAY_REFUSED, e.to_string(), None))?;
    let form =
        id::form_of(&args.file, args.from).map_err(|(code, why)| report.error(code, why, None))?;
    report.set("form", Value::from(id::form_name(form)));
    let cxf = id::document(&args.file, None, form, streams, report).map_err(|stop| {
        if matches!(stop, id::Stop::Findings { .. }) {
            report.error(codes::NOT_LOADABLE, "the sequence has error findings", None);
        }
    })?;
    let mode = match args.mode {
        Mode::Checked => ExecutionMode::Checked,
        Mode::Reference => ExecutionMode::Reference,
    };
    let (engine, _, id) =
        id::load_in_mode(&cxf, "subject", mode).map_err(|e| e.record(report, "input"))?;
    report.set("content_id", Value::from(id.to_string()));
    let map = mapping::resolve(&engine, args)
        .map_err(|why| report.error(codes::REPLAY_REFUSED, why, None))?;
    // Bound the entire source even if Stop ends the run before the last row.
    let bound = usize::try_from(options.limits.max_source_bytes).unwrap_or(usize::MAX);
    let bytes = if input::is_stdin(&args.csv) {
        input::read_bounded(&mut *streams.stdin, bound)
    } else {
        Root::read_document(Path::new(&args.csv), bound).map(|d| d.bytes)
    }
    .map_err(|(code, why)| report.error_at(code, why, None, &Facts::about("csv")))?;
    let source = CsvSource::new(&map, bytes.as_slice(), format, &options.limits).map_err(|e| {
        report.error_at(
            codes::REPLAY_REFUSED,
            e.to_string(),
            None,
            &Facts::about("csv"),
        )
    })?;
    Replay::new(engine, map, source, options)
        .and_then(Replay::run)
        .map(|(_, trace)| trace)
        .map_err(|e| {
            report.error_at(
                codes::REPLAY_REFUSED,
                e.to_string(),
                None,
                &Facts::about("csv"),
            )
        })
}
