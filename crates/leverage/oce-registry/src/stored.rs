//! Strict decoding by reconstruction. For an exact pass the vector set, CXF
//! bytes and stamp determine the receipt except timings and the first catches.
//! Decode those degrees of freedom, then require the *entire* canonical record,
//! including its independently recomputed id. No ignored or duplicate key can
//! survive this comparison. Never hash re-formatted JSON floating-point values.
use crate::Refusal::{self, ReceiptMismatch};
use oce_api::DeclaredOutput;
use oce_verify::{Expectation, Failure, Receipt, ReceiptBody, ReceiptValue, Timings, VectorSet};
use serde::Deserialize;

#[derive(Deserialize)]
struct Stored {
    timings: Measurements,
    body: Body,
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

pub(super) fn check(
    bytes: &[u8],
    mut receipt: Receipt,
    version: &str,
    set: &VectorSet,
    outputs: &[DeclaredOutput],
) -> Result<(), Refusal> {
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
            catch.failure = old
                .failure
                .decode(set, &old.scenario, outputs)
                .ok_or(ReceiptMismatch)?;
            catch.scenario = old.scenario;
        }
        receipt.header.receipt_id = receipt.computed_receipt_id();
    }
    if receipt.to_canonical_json().as_bytes() != bytes {
        return Err(ReceiptMismatch);
    }
    Ok(())
}
