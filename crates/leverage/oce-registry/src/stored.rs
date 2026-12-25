//! Strict decoding by reconstruction. For an exact pass the vector set, CXF
//! bytes and stamp determine the receipt except timings and the first catches.
//! Decode those degrees of freedom, then require the *entire* canonical record,
//! including its independently recomputed id. A receipt from an engine that ran
//! Reference execution alone has no record of a Checked run and is refused with
//! the rest: what it attests is less than what a pass means now. No ignored or duplicate key can
//! survive this comparison. Never hash re-formatted JSON floating-point values.
//! Same-version replay must match every byte. Across versions a catch must
//! identify a real scenario, expectation and in-window tick, with the declared
//! diagnostic or a correctly typed mismatch distinct from the expected value.
//! Replay confirms identical first catches. Differences are reported by path,
//! not refused: we cannot prove what value an older engine actually produced.
use crate::Refusal::{self, ReceiptMismatch};
use oce_api::DeclaredOutput;
use oce_verify::{
    Expectation, Failure, RECEIPT_SCHEMA, Receipt, ReceiptBody, ReceiptValue, Timings, VectorSet,
};
use serde::Deserialize;

#[derive(Deserialize)]
struct Stored {
    timings: Measurements,
    body: Body,
}
/// Enough of the header to know a receipt, and the one member that tells a receipt of both
/// execution modes from an older one, which says nothing of the mode its frames ran in.
#[derive(Deserialize)]
struct Header {
    schema: String,
    kind: String,
    #[serde(rename = "engine_version")]
    _engine_version: String,
    #[serde(rename = "receipt_id")]
    _receipt_id: String,
    #[serde(rename = "body")]
    _body: serde::de::IgnoredAny,
    execution_modes: Option<Vec<String>>,
}
#[derive(Deserialize)]
struct Measurements {
    load_ms: u64,
    run_ms: u64,
    compare_ms: u64,
}
#[derive(Deserialize)]
struct Body {
    mutants: Mutants,
}
#[derive(Deserialize)]
struct Mutants {
    entries: Vec<Catch>,
}
#[derive(Deserialize)]
struct Catch {
    scenario: String,
    failure: Reason,
}
#[derive(Deserialize)]
struct Reason {
    code: String,
    expectation: u64,
    t: f64,
    output: Option<String>,
    actual: Option<Scalar>,
}
#[derive(Deserialize)]
#[serde(untagged)]
enum Scalar {
    Boolean(bool),
    Number(serde_json::Number),
    Bits(String),
}
impl Scalar {
    fn value(self) -> Option<ReceiptValue> {
        Some(match self {
            Self::Boolean(b) => ReceiptValue::Boolean(b),
            Self::Number(n) if n.is_i64() => ReceiptValue::Integer(n.as_i64()?),
            Self::Number(n) => ReceiptValue::Real(n.as_f64()?),
            Self::Bits(s) => ReceiptValue::Real(f64::from_bits(
                u64::from_str_radix(s.strip_prefix("0x")?, 16).ok()?,
            )),
        })
    }
}

impl Reason {
    fn decode(self, set: &VectorSet, name: &str, outputs: &[DeclaredOutput]) -> Option<Failure> {
        let scenario = set.scenarios().iter().find(|s| s.name() == name)?;
        let expectation = self.expectation;
        let t = self.t;
        let tick = set.clock().tick_at(t)?;
        match (
            self.code.as_str(),
            scenario
                .expectations()
                .get(usize::try_from(expectation).ok()?)?,
        ) {
            ("diagnostic-missing", Expectation::Diagnostic(d)) if tick == d.tick() => {
                Some(Failure::DiagnosticMissing {
                    expectation,
                    t,
                    warning_code: d.code(),
                    block: d.block().into(),
                    message: d.message().map(str::to_owned),
                    instance_path: d.instance_path().map(str::to_owned),
                })
            }
            ("value-mismatch", Expectation::Window(w))
                if (w.first_tick()..=w.last_tick()).contains(&tick) =>
            {
                let output = self.output?;
                if output != w.output() && !output.strip_suffix(w.output())?.ends_with('.') {
                    return None;
                }
                let port = outputs.iter().find(|p| p.path.as_ref() == output)?;
                let expected = w.equals()?.receipt_value(port.value_type)?;
                let actual = self.actual?.value()?;
                if std::mem::discriminant(&actual) != std::mem::discriminant(&expected)
                    || expected.bit_eq(&actual)
                {
                    return None;
                }
                Some(Failure::ValueMismatch {
                    expectation,
                    t,
                    output,
                    expected,
                    actual,
                })
            }
            _ => None,
        }
    }
}

// For a fixed scenario and expectation, the set determines the diagnostic
// fields and expected value. Compare the remaining evidence bit for bit.
fn same_failure(a: &Failure, b: &Failure) -> bool {
    match (a, b) {
        (
            Failure::DiagnosticMissing {
                expectation: i,
                t: x,
                ..
            },
            Failure::DiagnosticMissing {
                expectation: j,
                t: y,
                ..
            },
        ) => i == j && x.to_bits() == y.to_bits(),
        (
            Failure::ValueMismatch {
                expectation: i,
                t: x,
                output: p,
                actual: v,
                expected: e,
            },
            Failure::ValueMismatch {
                expectation: j,
                t: y,
                output: q,
                actual: w,
                expected: f,
            },
        ) => i == j && x.to_bits() == y.to_bits() && p == q && v.bit_eq(w) && e.bit_eq(f),
        _ => false,
    }
}

/// What a refused receipt says of itself. It decides only what the refusal is attributed to:
/// [`check`] holds the whole record.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Record {
    /// Every scenario ran in Checked execution too.
    BothModes,
    /// A receipt that does not say so, as one from before receipts recorded it.
    NoCheckedRun,
    /// No receipt of a vector set: no JSON, cut off, another document or kind, or without the
    /// members that every `oce/receipt/v1` receipt has.
    Malformed,
}

pub(super) fn record(bytes: &[u8]) -> Record {
    let Ok(header) = serde_json::from_slice::<Header>(bytes) else {
        return Record::Malformed;
    };
    if header.schema != RECEIPT_SCHEMA || header.kind != "vectors" {
        return Record::Malformed;
    }
    let checked = |modes: &Vec<String>| modes.iter().any(|mode| mode == "checked");
    if header.execution_modes.as_ref().is_some_and(checked) {
        Record::BothModes
    } else {
        Record::NoCheckedRun
    }
}

pub(super) fn check(
    bytes: &[u8],
    mut receipt: Receipt,
    version: &str,
    set: &VectorSet,
    outputs: &[DeclaredOutput],
) -> Result<Vec<String>, Refusal> {
    let mut differences = Vec::new();
    if receipt.header.engine_version != version {
        let stored: Stored = serde_json::from_slice(bytes).map_err(|_| ReceiptMismatch)?;
        receipt.header.engine_version = version.to_owned();
        let Measurements {
            load_ms,
            run_ms,
            compare_ms,
        } = stored.timings;
        receipt.header.timings = Timings {
            load_ms,
            run_ms,
            compare_ms,
        };
        let ReceiptBody::Vectors(body) = &mut receipt.body else {
            return Err(ReceiptMismatch);
        };
        let entries = &mut body.mutants.as_mut().ok_or(ReceiptMismatch)?.entries;
        if entries.len() != stored.body.mutants.entries.len() {
            return Err(ReceiptMismatch);
        }
        for (entry, old) in entries.iter_mut().zip(stored.body.mutants.entries) {
            let catch = entry.caught_by.as_mut().ok_or(ReceiptMismatch)?;
            let failure = old
                .failure
                .decode(set, &old.scenario, outputs)
                .ok_or(ReceiptMismatch)?;
            if catch.scenario != old.scenario || !same_failure(&catch.failure, &failure) {
                differences.push(entry.path.clone());
            }
            catch.failure = failure;
            catch.scenario = old.scenario;
        }
        receipt.header.receipt_id = receipt.computed_receipt_id();
    }
    if receipt.to_canonical_json().as_bytes() != bytes {
        return Err(ReceiptMismatch);
    }
    Ok(differences)
}
