//! Bind each byte to its manifest before invoking any domain reader.
use crate::{
    MAX_FILE_BYTES,
    Refusal::{self, *},
    Resolved, stored,
};
use oce_api::{ENGINE_VERSION, Engine, ExecutionMode};
use oce_author::{EmitOptions, emit, parse_text};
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
}

impl Resolved<'_> {
    /// Verify a complete map of relative file names to decompressed bytes.
    /// The caller must enforce the manifest lengths while acquiring those bytes.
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
            if data.len() != file.bytes || format!("{:x}", Sha256::digest(data)) != file.sha256 {
                return Err(FileMismatch);
            }
            bytes.insert(file.path.as_str(), data);
        }
        let opts = VerifyOptions::default();
        let raw = bytes["vectors.json"];
        let set = VectorSet::from_json_bytes(raw, &opts.limits).map_err(|_| InvalidBundle)?;
        if set.uses_tolerance() || has_params(raw)? {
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
            let source = format!("{}.oce", path.trim_end_matches(".cxf.jsonld"));
            let text = std::str::from_utf8(bytes[source.as_str()]).map_err(|_| EmitMismatch)?;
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
            let cxf = bytes[path];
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
        let inputs = VectorInputs::new(bytes["graph.cxf.jsonld"]).with_mutants(&mutants);
        let receipt = run_vectors(&set, &inputs, &opts)
            .map_err(|_| VerificationFailed)?
            .receipt;
        let ReceiptBody::Vectors(body) = &receipt.body else {
            return Err(VerificationFailed);
        };
        let score = body.mutants.as_ref().ok_or(VerificationFailed)?;
        if !receipt.header.passed
            || body.load_warnings_total != 0
            || score.caught != score.total
            || score.total != listed.len() as u64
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
        stored::check(bytes["receipt.json"], receipt, stamped, &set, &outputs)?;
        Ok(Verified {
            stamped_engine_version: stamped.clone(),
            running_engine_version: running,
        })
    }
}

fn same_emission(emitted: &[u8], file: &[u8], running: &str, stamped: &str) -> bool {
    if running == stamped {
        return emitted == file;
    }
    let field = |v: &str| format!("\"S231:translationSoftwareVersion\": \"{v}\"");
    let Ok(text) = std::str::from_utf8(emitted) else {
        return false;
    };
    let Some((before, after)) = text.split_once(&field(running)) else {
        return false;
    };
    file.strip_prefix(before.as_bytes())
        .and_then(|s| s.strip_suffix(after.as_bytes()))
        == Some(field(stamped).as_bytes())
}

// Walk only an already accepted, bounded vector document. Include input names
// and escaped object keys, not just edits visible on the typed scenarios.
fn has_params(bytes: &[u8]) -> Result<bool, Refusal> {
    fn contains(v: &serde_json::Value) -> bool {
        match v {
            serde_json::Value::Object(m) => m.contains_key("params") || m.values().any(contains),
            serde_json::Value::Array(a) => a.iter().any(contains),
            _ => false,
        }
    }
    Ok(contains(
        &serde_json::from_slice(bytes).map_err(|_| InvalidBundle)?,
    ))
}
