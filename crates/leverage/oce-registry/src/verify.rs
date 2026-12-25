//! Bind each byte to its manifest before invoking any domain reader.
use crate::{
    MAX_FILE_BYTES,
    Refusal::{self, *},
    Resolved, stored,
};
use oce_api::{ENGINE_VERSION, Engine, ExecutionMode};
use oce_author::{EmitOptions, TRANSLATION_SOFTWARE_VERSION, emit, parse_text};
use oce_verify::{
    Failure, ReceiptBody, ScenarioStatus, VectorInputs, VectorSet, VerifyOptions, run_vectors,
};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};

/// Evidence for the fetch report after successful verification.
#[derive(Debug)]
pub struct Verified {
    /// Version recorded by the library.
    pub stamped_engine_version: String,
    /// Version that actually replayed these bytes.
    pub running_engine_version: String,
    /// Mutant CXF paths in vector order whose stored first catch differs from
    /// replay. Informational across versions; always empty on a same-version pass.
    pub differing_catches: Vec<String>,
}

/// A registry refusal with the file and underlying codes available at verification.
///
/// [`std::error::Error::source`] exposes the stable [`Refusal`]. Use `cause`
/// and `diagnostic_codes` for machine-readable details from the failed check.
#[derive(Clone, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub struct VerificationError {
    /// Stable registry classification.
    pub refusal: Refusal,
    /// Bundle-relative file or manifest field.
    pub at: String,
    /// Underlying parser or verifier code, when available. `verification-failed` also has
    /// `checked-refused`: a scenario whose comparison did not fail holds a frame that Checked
    /// execution, the mode a host runs, refuses; and `execution-modes-differ`: the running engine
    /// contradicts itself, which says nothing about the bundle. `receipt-mismatch` has
    /// `no-checked-run`: the stored receipt does not say that every scenario ran in Checked
    /// execution; and `malformed-receipt`: the file is no receipt at all.
    /// [`Self::explanation`] says each of the four in a sentence.
    pub cause: Option<&'static str>,
    /// Engine diagnostics in load order.
    pub diagnostic_codes: Vec<&'static str>,
}

impl std::fmt::Display for VerificationError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {}", self.at, self.refusal)?;
        if let Some(cause) = self.cause {
            write!(f, " ({cause})")?;
        }
        if let Some(explanation) = self.explanation() {
            write!(f, " {explanation}")?;
        }
        Ok(())
    }
}

impl std::error::Error for VerificationError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        Some(&self.refusal)
    }
}

impl VerificationError {
    /// What the cause means for a person and what to do about it, for the causes that this crate
    /// defines or that blame something else than the bundle; `None` for every other cause.
    #[must_use]
    pub fn explanation(&self) -> Option<&'static str> {
        Some(match self.cause? {
            NO_CHECKED_RUN => {
                "The receipt records no run in Checked execution, as every receipt of engine 0.13.0 and earlier: the bundle has to be verified and stamped again with this engine. Until then, use the engine that stamped it."
            }
            MALFORMED_RECEIPT => {
                "The file is not an oce/receipt/v1 receipt of a vector set: the bundle has to be verified and stamped again."
            }
            CHECKED_REFUSED => {
                "No expectation failed, but Checked execution, the mode a host runs, refuses a frame: the rule has to guard the value before the block that refuses it."
            }
            EXECUTION_MODES_DIFFER => {
                "Reference and Checked execution disagree on this bundle: a fault of the engine, not of the bundle."
            }
            _ => return None,
        })
    }

    fn at(refusal: Refusal, at: &str) -> Self {
        Self {
            refusal,
            at: at.into(),
            cause: None,
            diagnostic_codes: vec![],
        }
    }
    fn caused(mut self, code: &'static str) -> Self {
        self.cause = Some(code);
        self
    }
}

const NO_CHECKED_RUN: &str = "no-checked-run";
const MALFORMED_RECEIPT: &str = "malformed-receipt";
const CHECKED_REFUSED: &str = "checked-refused";
/// `oce-verify`'s cause of a `replay-failed` that is the engine's own fault.
const EXECUTION_MODES_DIFFER: &str = "execution-modes-differ";

/// The cause reported for a run that gave no receipt: the verifier's code, except where that code
/// covers a fault of the engine beside faults of the bundle.
fn run_cause(code: &'static str, cause: Option<&'static str>) -> &'static str {
    match cause {
        Some(EXECUTION_MODES_DIFFER) => EXECUTION_MODES_DIFFER,
        _ => code,
    }
}

impl Resolved<'_> {
    /// Verify a complete map of relative file names to decompressed bytes.
    /// The caller must enforce the manifest lengths while acquiring those bytes.
    ///
    /// # Errors
    /// Returns a [`Refusal`] for missing, extra or damaged files, invalid authoring,
    /// provenance or vectors, stamp or receipt mismatches, or a failed engine run.
    pub fn verify<B: AsRef<[u8]>>(&self, files: &BTreeMap<String, B>) -> Result<Verified, Refusal> {
        self.verify_detailed(files).map_err(|error| error.refusal)
    }

    /// Verify the same complete, bounded file map as [`Self::verify`], retaining context.
    ///
    /// # Errors
    /// Returns the failed check, file and available diagnostic codes on refusal.
    pub fn verify_detailed<B: AsRef<[u8]>>(
        &self,
        files: &BTreeMap<String, B>,
    ) -> Result<Verified, VerificationError> {
        use VerificationError as Error;
        let mut bytes = BTreeMap::new();
        for file in self.files() {
            let data = files
                .get(&file.path)
                .ok_or_else(|| Error::at(FileMismatch, &file.path))?
                .as_ref();
            if data.len() > MAX_FILE_BYTES {
                return Err(Error::at(LimitExceeded, &file.path));
            }
            if u64::try_from(data.len()).map_err(|_| Error::at(LimitExceeded, &file.path))?
                != file.bytes
                || format!("{:x}", Sha256::digest(data)) != file.sha256
            {
                return Err(Error::at(FileMismatch, &file.path));
            }
            bytes.insert(file.path.as_str(), data);
        }
        if files.len() != bytes.len() {
            return Err(Error::at(FileMismatch, "files"));
        }
        let opts = VerifyOptions::default();
        let get = |path: &str| {
            bytes
                .get(path)
                .copied()
                .ok_or_else(|| Error::at(InvalidBundle, path))
        };
        let vectors = |code| Error::at(code, "vectors.json");
        let raw = get("vectors.json")?;
        let set = VectorSet::from_json_bytes(raw, &opts.limits)
            .map_err(|e| vectors(InvalidBundle).caused(e.code()))?;
        if set.uses_tolerance()
            || set.params().is_some()
            || set.scenarios().iter().any(|s| s.params().is_some())
        {
            return Err(vectors(InvalidBundle));
        }
        let listed = set.mutants().ok_or_else(|| vectors(InvalidBundle))?;
        let paths: BTreeSet<_> = listed.iter().map(|m| m.path()).collect();
        let actual: BTreeSet<_> = bytes
            .keys()
            .copied()
            .filter(|p| p.starts_with("mutants/") && p.ends_with(".cxf.jsonld"))
            .collect();
        if paths != actual || paths.len() != listed.len() {
            return Err(vectors(InvalidBundle));
        }
        if set.spec_id() != self.stamp.spec_id {
            return Err(vectors(StampMismatch));
        }

        let stamped = &self.stamp.engine_version;
        let running = format!(
            "{}.{}.{}",
            ENGINE_VERSION.major, ENGINE_VERSION.minor, ENGINE_VERSION.patch
        );
        let mut mutants = Vec::new();
        let mut outputs = Vec::new();
        for path in paths.into_iter().chain(["graph.cxf.jsonld"]) {
            let stem = path
                .strip_suffix(".cxf.jsonld")
                .ok_or_else(|| vectors(InvalidBundle))?;
            let source = format!("{stem}.oce");
            let text =
                std::str::from_utf8(get(&source)?).map_err(|_| Error::at(EmitMismatch, &source))?;
            let sequence =
                parse_text(text).map_err(|e| Error::at(EmitMismatch, &source).caused(e.code))?;
            let subject = path == "graph.cxf.jsonld";
            if subject
                && sequence.derived_from.as_ref().map(|p| p.as_str())
                    != self.row.derived_from.as_deref()
            {
                return Err(Error::at(InvalidBundle, &source));
            }
            let emitted = emit(
                &sequence,
                &EmitOptions::new().with_namespace("urn:open-control-library:bundle:"),
            )
            .map_err(|_| Error::at(EmitMismatch, &source))?;
            let cxf = get(path)?;
            if !same_emission(&emitted, cxf, &running, stamped) {
                return Err(Error::at(EmitMismatch, path));
            }
            let mut engine = Engine::with_execution_mode(ExecutionMode::Reference);
            let (report, _) = engine.load_cxf(cxf).map_err(|e| Error {
                diagnostic_codes: e.all_diagnostics().map(|d| d.code.as_str()).collect(),
                ..Error::at(VerificationFailed, path).caused("not-loadable")
            })?;
            if !report.warnings.is_empty() {
                return Err(Error {
                    diagnostic_codes: report.warnings.iter().map(|d| d.code.as_str()).collect(),
                    ..Error::at(VerificationFailed, path).caused("load-warning")
                });
            }
            if subject {
                outputs = engine.topology().boundary_outputs;
                if engine
                    .content_id()
                    .map_err(|_| Error::at(VerificationFailed, path))?
                    .to_string()
                    != self.stamp.content_id
                {
                    return Err(Error::at(GraphIdMismatch, path));
                }
            } else {
                mutants.push((path, cxf))
            }
        }
        let inputs = VectorInputs::new(get("graph.cxf.jsonld")?).with_mutants(&mutants);
        let receipt = run_vectors(&set, &inputs, &opts)
            .map_err(|e| Error {
                diagnostic_codes: e.diagnostic_codes().to_vec(),
                ..Error::at(VerificationFailed, e.path().unwrap_or("vectors.json"))
                    .caused(run_cause(e.code(), e.cause()))
            })?
            .receipt;
        check_run(&receipt, listed.len()).map_err(|e| {
            let error = vectors(e);
            if only_checked_refused(&receipt) {
                error.caused(CHECKED_REFUSED)
            } else {
                error
            }
        })?;
        let recorded = get("receipt.json")?;
        let differing_catches =
            stored::check(recorded, receipt, stamped, &set, &outputs).map_err(|e| {
                let error = Error::at(e, "receipt.json");
                match stored::record(recorded) {
                    stored::Record::BothModes => error,
                    stored::Record::NoCheckedRun => error.caused(NO_CHECKED_RUN),
                    stored::Record::Malformed => error.caused(MALFORMED_RECEIPT),
                }
            })?;
        Ok(Verified {
            differing_catches,
            stamped_engine_version: stamped.clone(),
            running_engine_version: running,
        })
    }
}

fn check_run(receipt: &oce_verify::Receipt, listed: usize) -> Result<(), Refusal> {
    let ReceiptBody::Vectors(body) = &receipt.body else {
        return Err(VerificationFailed);
    };
    let score = body.mutants.as_ref().ok_or(VerificationFailed)?;
    if !receipt.header.passed
        || body.load_warnings_total != 0
        || score.caught != score.total
        || score.total != listed as u64
        || !score.entries.iter().all(|entry| {
            entry.caught_by.as_ref().is_some_and(|c| {
                matches!(
                    c.failure,
                    Failure::ValueMismatch { .. } | Failure::DiagnosticMissing { .. }
                )
            })
        })
    {
        return Err(VerificationFailed);
    }
    Ok(())
}

/// Whether a scenario failed for its Checked run alone. One whose comparison failed too is a wrong
/// rule, and stays without a cause.
fn only_checked_refused(receipt: &oce_verify::Receipt) -> bool {
    let ReceiptBody::Vectors(body) = &receipt.body else {
        return false;
    };
    body.scenarios.iter().any(|scenario| {
        scenario.checked.refusal.is_some() && scenario.reference_status != ScenarioStatus::Fail
    })
}

fn same_emission(emitted: &[u8], file: &[u8], running: &str, stamped: &str) -> bool {
    if running == stamped {
        return emitted == file;
    }
    let field = |v: &str| format!("\"S231:translationSoftwareVersion\": \"{v}\"");
    let Ok(text) = std::str::from_utf8(emitted) else {
        return false;
    };
    let Some((before, after)) = text.split_once(&field(TRANSLATION_SOFTWARE_VERSION)) else {
        return false;
    };
    file.strip_prefix(before.as_bytes())
        .and_then(|s| s.strip_suffix(after.as_bytes()))
        == Some(field(stamped).as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_engine_that_contradicts_itself_is_not_blamed_on_the_bundle() {
        // No bundle can make an engine do this, so the mapping is held on its own, to the cause
        // that `oce-verify` publishes.
        assert!(oce_verify::REPLAY_FAILURE_CAUSES.contains(&EXECUTION_MODES_DIFFER));
        for cause in oce_verify::REPLAY_FAILURE_CAUSES {
            let error = VerificationError::at(VerificationFailed, "vectors.json")
                .caused(run_cause("replay-failed", Some(cause)));
            if *cause == EXECUTION_MODES_DIFFER {
                assert_eq!(error.cause, Some(EXECUTION_MODES_DIFFER));
                assert!(
                    error
                        .to_string()
                        .ends_with("a fault of the engine, not of the bundle."),
                    "{error}"
                );
            } else {
                assert_eq!(error.cause, Some("replay-failed"), "{cause}");
                assert_eq!(error.explanation(), None, "{cause}");
            }
        }
        assert_eq!(
            run_cause("subject-load-failed", None),
            "subject-load-failed"
        );
    }

    #[test]
    fn fresh_receipt_must_independently_attest_clean_load_and_full_score() {
        // The outer load rejects warnings before replay. Exercise the receipt
        // boundary separately with a real passing run that carries a warning.
        let text = "sequence sample\nderived_from none\nin x : Real\nin spare : Real\nout y : Real\nblock gain = CDL.Reals.MultiplyByParameter(k = 2.0)\nx -> gain.u\ngain.y -> y\n";
        let graph = |s: &str| emit(&parse_text(s).unwrap(), &EmitOptions::new()).unwrap();
        let subject = graph(text);
        let mutant = graph(&text.replace("2.0", "3.0").replace("in spare : Real\n", ""));
        let raw=br#"{"schema":"oce/vectors/v1","clock":{"step_s":1,"horizon_s":1},
            "scenarios":[{"name":"s","inputs":{"x":1},"expect":[{"output":"y","from_s":0,"to_s":1,"equals":2}]}],
            "mutants":[{"path":"m.cxf.jsonld"}]}"#;
        let opts = VerifyOptions::default();
        let set = VectorSet::from_json_bytes(raw, &opts.limits).unwrap();
        let mut r = run_vectors(
            &set,
            &VectorInputs::new(&subject).with_mutants(&[("m.cxf.jsonld", &mutant)]),
            &opts,
        )
        .unwrap()
        .receipt;
        assert!(r.header.passed);
        assert_eq!(check_run(&r, 1), Err(VerificationFailed));
        let ReceiptBody::Vectors(b) = &mut r.body else {
            unreachable!()
        };
        assert_eq!(b.load_warnings_total, 1);
        b.load_warnings_total = 0;
        b.load_warnings.clear();
        check_run(&r, 1).unwrap();
        let ReceiptBody::Vectors(b) = &mut r.body else {
            unreachable!()
        };
        b.mutants.as_mut().unwrap().caught = 0;
        assert_eq!(check_run(&r, 1), Err(VerificationFailed));
    }
}
