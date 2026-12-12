//! Bind each byte to its manifest before invoking any domain reader.
use crate::{
    MAX_FILE_BYTES,
    Refusal::{self, *},
    Resolved, stored,
};
use oce_api::{ENGINE_VERSION, Engine, ExecutionMode};
use oce_author::{EmitOptions, TRANSLATION_SOFTWARE_VERSION, emit, parse_text};
use oce_verify::{Failure, ReceiptBody, VectorInputs, VectorSet, VerifyOptions, run_vectors};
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

impl Resolved<'_> {
    /// Verify a complete map of relative file names to decompressed bytes.
    /// The caller must enforce the manifest lengths while acquiring those bytes.
    ///
    /// # Errors
    /// Returns a [`Refusal`] for missing, extra or damaged files, invalid authoring,
    /// provenance or vectors, stamp or receipt mismatches, or a failed engine run.
    pub fn verify<B: AsRef<[u8]>>(&self, files: &BTreeMap<String, B>) -> Result<Verified, Refusal> {
        if files.len() != self.files().len() {
            return Err(FileMismatch);
        }
        let mut bytes = BTreeMap::new();
        for file in self.files() {
            let data = files.get(&file.path).ok_or(FileMismatch)?.as_ref();
            if data.len() > MAX_FILE_BYTES {
                return Err(LimitExceeded);
            }
            if u64::try_from(data.len()).map_err(|_| LimitExceeded)? != file.bytes
                || format!("{:x}", Sha256::digest(data)) != file.sha256
            {
                return Err(FileMismatch);
            }
            bytes.insert(file.path.as_str(), data);
        }
        let opts = VerifyOptions::default();
        let get = |path: &str| bytes.get(path).copied().ok_or(InvalidBundle);
        let raw = get("vectors.json")?;
        let set = VectorSet::from_json_bytes(raw, &opts.limits).map_err(|_| InvalidBundle)?;
        if set.uses_tolerance()
            || set.params().is_some()
            || set.scenarios().iter().any(|s| s.params().is_some())
        {
            return Err(InvalidBundle);
        }
        let listed = set.mutants().ok_or(InvalidBundle)?;
        let paths: BTreeSet<_> = listed.iter().map(|m| m.path()).collect();
        let actual: BTreeSet<_> = bytes
            .keys()
            .copied()
            .filter(|p| p.starts_with("mutants/") && p.ends_with(".cxf.jsonld"))
            .collect();
        if paths != actual || paths.len() != listed.len() {
            return Err(InvalidBundle);
        }
        if set.spec_id() != self.stamp.spec_id {
            return Err(StampMismatch);
        }

        let stamped = &self.stamp.engine_version;
        let running = format!(
            "{}.{}.{}",
            ENGINE_VERSION.major, ENGINE_VERSION.minor, ENGINE_VERSION.patch
        );
        let mut mutants = Vec::new();
        let mut outputs = Vec::new();
        for path in paths.into_iter().chain(["graph.cxf.jsonld"]) {
            let stem = path.strip_suffix(".cxf.jsonld").ok_or(InvalidBundle)?;
            let text =
                std::str::from_utf8(get(&format!("{stem}.oce"))?).map_err(|_| EmitMismatch)?;
            let sequence = parse_text(text).map_err(|_| EmitMismatch)?;
            let subject = path == "graph.cxf.jsonld";
            if subject
                && sequence.derived_from.as_ref().map(|p| p.as_str())
                    != self.row.derived_from.as_deref()
            {
                return Err(InvalidBundle);
            }
            let emitted = emit(
                &sequence,
                &EmitOptions::new().with_namespace("urn:open-control-library:bundle:"),
            )
            .map_err(|_| EmitMismatch)?;
            let cxf = get(path)?;
            if !same_emission(&emitted, cxf, &running, stamped) {
                return Err(EmitMismatch);
            }
            let mut engine = Engine::with_execution_mode(ExecutionMode::Reference);
            let (report, _) = engine.load_cxf(cxf).map_err(|_| VerificationFailed)?;
            if !report.warnings.is_empty() {
                return Err(VerificationFailed);
            }
            if subject {
                outputs = engine.topology().boundary_outputs;
                if engine
                    .content_id()
                    .map_err(|_| VerificationFailed)?
                    .to_string()
                    != self.stamp.content_id
                {
                    return Err(GraphIdMismatch);
                }
            } else {
                mutants.push((path, cxf))
            }
        }
        let inputs = VectorInputs::new(get("graph.cxf.jsonld")?).with_mutants(&mutants);
        let receipt = run_vectors(&set, &inputs, &opts)
            .map_err(|_| VerificationFailed)?
            .receipt;
        check_run(&receipt, listed.len())?;
        let differing_catches =
            stored::check(get("receipt.json")?, receipt, stamped, &set, &outputs)?;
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
