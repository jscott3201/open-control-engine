//! Canonical closed records and iterative, selector-local resolution.
use crate::{
    MAX_INDEX_BYTES,
    Refusal::{self, *},
    paths,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

const MAX_ROWS: usize = 4096;
const MAX_FILES: usize = 64;
const MAX_EDGES: usize = 32;

/// A validated, immutable `oce/registry/v1` document.
#[derive(Debug)]
pub struct Index(Document);

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Document {
    bundles: Vec<Row>,
    engine_version: String,
    schema: String,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Row {
    content_id: Option<String>,
    pub derived_from: Option<String>,
    pub equipment: String,
    pub files: Vec<File>,
    g36: Option<String>,
    pub id: String,
    pub kind: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    method: Option<String>,
    name: String,
    pub path: String,
    pub status: String,
    pub verified: Option<Stamp>,
}

/// One manifest entry, relative to the bundle directory.
#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct File {
    /// Decompressed length in bytes.
    pub bytes: u64,
    /// Safe ASCII relative path.
    pub path: String,
    /// Lowercase hex SHA-256 of the decompressed file.
    pub sha256: String,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Stamp {
    pub content_id: String,
    pub engine_version: String,
    pub mutants: Score,
    pub spec_id: String,
}
#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Score {
    pub caught: usize,
    pub total: usize,
}

/// An exact stamped identity for reporting.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Pair<'a> {
    /// Library bundle identifier.
    pub id: &'a str,
    /// Canonical graph identity.
    pub content_id: &'a str,
}
/// A checked selector, suitable for validation before any download.
#[derive(Debug)]
pub struct Selector<'a>(Pair<'a>);
impl<'a> Selector<'a> {
    /// Parse `ID@oce:canon1:<64 lowercase hex digits>`.
    ///
    /// # Errors
    /// Returns [`Refusal::InvalidSelector`] for an invalid id or digest.
    pub fn parse(text: &'a str) -> Result<Self, Refusal> {
        if text.len() > 252 + 1 + 75 {
            return Err(InvalidSelector);
        }
        let (id, content_id) = text.split_once('@').ok_or(InvalidSelector)?;
        if !valid_id(id) || !content(content_id) {
            return Err(InvalidSelector);
        }
        Ok(Self(Pair { id, content_id }))
    }
    /// The requested pair, even when absent from an index.
    pub fn pair(&self) -> Pair<'a> {
        self.0
    }
}

/// A target proved present and stamped, with all bases resolved.
#[derive(Debug)]
pub struct Resolved<'a> {
    pub(crate) row: &'a Row,
    pub(crate) stamp: &'a Stamp,
    bases: Vec<Pair<'a>>,
}
impl<'a> Resolved<'a> {
    /// Exact identity selected.
    pub fn pair(&self) -> Pair<'a> {
        Pair {
            id: &self.row.id,
            content_id: &self.stamp.content_id,
        }
    }
    /// Provenance only, nearest first.
    pub fn bases(&self) -> &[Pair<'a>] {
        &self.bases
    }
    /// Directory relative to the library root.
    pub fn path(&self) -> &'a str {
        &self.row.path
    }
    /// Exact download plan in ASCII order.
    pub fn files(&self) -> &'a [File] {
        &self.row.files
    }
}

fn hex(s: &str, n: usize) -> bool {
    s.len() == n
        && s.bytes()
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
}
fn content(s: &str) -> bool {
    s.strip_prefix("oce:canon1:").is_some_and(|s| hex(s, 64))
}
fn valid_id(s: &str) -> bool {
    s.len() <= 252
        && s.as_bytes().first().is_some_and(u8::is_ascii_alphanumeric)
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
        && paths::component(s)
}
fn version(s: &str) -> bool {
    s.split('.').count() == 3
        && s.split('.')
            .all(|p| p.parse::<u16>().is_ok_and(|v| v.to_string() == p))
}

impl Index {
    /// Check decompressed size, syntax, canonical bytes and every row before lookup.
    ///
    /// # Errors
    /// Returns a [`Refusal`] for malformed or noncanonical input, exceeded limits,
    /// conflicting paths or ids, or an inconsistent manifest or stamp.
    pub fn read(bytes: &[u8]) -> Result<Self, Refusal> {
        preflight(bytes)?;
        let doc: Document = serde_json::from_slice(bytes).map_err(|_| InvalidIndex)?;
        if doc.schema != "oce/registry/v1"
            || !version(&doc.engine_version)
            || !doc.bundles.windows(2).all(|p| p[0].id < p[1].id)
        {
            return Err(InvalidIndex);
        }
        let index = Self(doc);
        // Also enforces presence of nullable keys, absence of routine.method,
        // object (not positional struct) spelling and unique canonical escapes.
        if index.canonical_bytes() != bytes {
            return Err(InvalidIndex);
        }
        let mut dirs = paths::Directories::default();
        let mut ids = BTreeSet::new();
        for row in &index.0.bundles {
            if !ids.insert(row.id.to_ascii_lowercase()) {
                return Err(InvalidIndex);
            }
            row.check(&index.0.engine_version, &mut dirs)?;
        }
        Ok(index)
    }
    /// Sorted keys, two spaces, LF and one final newline.
    pub fn canonical_bytes(&self) -> Vec<u8> {
        // Struct fields are declared in ASCII order; all values are JSON primitives.
        let mut bytes = serde_json::to_vec_pretty(&self.0).expect("infallible registry records");
        bytes.push(b'\n');
        bytes
    }
    /// Engine version shared by all stamps.
    pub fn engine_version(&self) -> &str {
        &self.0.engine_version
    }
    fn lookup(&self, id: &str) -> Option<&Row> {
        let rows = &self.0.bundles;
        rows.binary_search_by(|r| r.id.as_str().cmp(id))
            .ok()
            .map(|i| &rows[i])
    }
    /// Resolve this pair and at most 32 base edges; unrelated chains are not traversed.
    ///
    /// # Errors
    /// Returns a finding for a missing, draft or mismatched target, or an error
    /// for a missing or draft base, cycle or chain exceeding the edge limit.
    pub fn resolve(&self, selector: &Selector<'_>) -> Result<Resolved<'_>, Refusal> {
        let row = self.lookup(selector.0.id).ok_or(IdNotFound)?;
        let stamp = row.verified.as_ref().ok_or(Unstamped)?;
        if stamp.content_id != selector.0.content_id {
            return Err(ContentIdMismatch);
        }
        let mut bases = Vec::new();
        let mut seen = BTreeSet::from([row.id.as_str()]);
        let mut current = row;
        while let Some(base) = &current.derived_from {
            if bases.len() == MAX_EDGES {
                return Err(LimitExceeded);
            }
            let id = base.strip_prefix("ocl:").ok_or(InvalidIndex)?;
            if !seen.insert(id) {
                return Err(BaseCycle);
            }
            current = self.lookup(id).ok_or(MissingBase)?;
            let base_stamp = current.verified.as_ref().ok_or(UnstampedBase)?;
            bases.push(Pair {
                id,
                content_id: &base_stamp.content_id,
            });
        }
        Ok(Resolved { row, stamp, bases })
    }
}
fn forbidden_display(c: char) -> bool {
    c.is_control()
        || matches!(c, '\u{ad}' | '\u{61c}' | '\u{180e}' | '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{2064}' | '\u{2066}'..='\u{206f}' | '\u{feff}')
}

impl Row {
    fn check(&self, version: &str, dirs: &mut paths::Directories) -> Result<(), Refusal> {
        let fault = self.kind == "fault"
            && matches!(self.status.as_str(), "draft" | "verified")
            && matches!(
                self.method.as_deref(),
                Some("rule" | "statistical" | "ml" | "meta")
            );
        let routine = self.kind == "routine"
            && self.status == "reference"
            && self.method.is_none()
            && self.g36.is_some();
        if !(fault || routine)
            || self.name.is_empty()
            || self.name.chars().any(forbidden_display)
            || self
                .g36
                .as_ref()
                .is_some_and(|s| s.chars().any(forbidden_display))
            || self
                .derived_from
                .as_ref()
                .is_some_and(|p| !p.strip_prefix("ocl:").is_some_and(valid_id))
            || self.files.iter().any(|f| !hex(&f.sha256, 64))
        {
            return Err(InvalidIndex);
        }
        paths::check(self, dirs)?;
        if !valid_id(&self.id) {
            return Err(InvalidIndex);
        }
        match (&self.verified, &self.content_id, self.status.as_str()) {
            (None, None, "draft") => Ok(()),
            (Some(s), Some(id), "verified" | "reference")
                if content(id)
                    && s.content_id == *id
                    && s.engine_version == version
                    && s.spec_id
                        .strip_prefix("spec:fnv1a128:")
                        .is_some_and(|p| hex(p, 32))
                    && s.mutants.caught == s.mutants.total
                    && s.mutants.total > 0
                    && s.mutants.total
                        == self
                            .files
                            .iter()
                            .filter(|f| f.path.starts_with("mutants/") && f.path.ends_with(".oce"))
                            .count() =>
            {
                Ok(())
            }
            _ => Err(StampMismatch),
        }
    }
}

// Lexical budget pass only. Count elements at their own nesting level before
// serde allocates either list. The typed decoder owns all syntax decisions.
fn preflight(bytes: &[u8]) -> Result<(), Refusal> {
    if bytes.len() > MAX_INDEX_BYTES {
        return Err(LimitExceeded);
    }
    let mut stack = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'"' => {
                let start = i;
                i += 1;
                while i < bytes.len() && bytes[i] != b'"' {
                    if bytes[i] == b'\\' {
                        i += 1
                    }
                    i += 1;
                    if i - start > 1 + 6 * 1024 {
                        return Err(LimitExceeded);
                    }
                }
                if i >= bytes.len() {
                    return Err(InvalidIndex);
                }
                if i - start > 1025
                    && serde_json::from_slice::<String>(&bytes[start..=i])
                        .map_err(|_| InvalidIndex)?
                        .len()
                        > 1024
                {
                    return Err(LimitExceeded);
                }
            }
            b'[' | b'{' => {
                if stack.len() == 12 {
                    return Err(LimitExceeded);
                }
                stack.push((bytes[i], 1usize));
            }
            b']' | b'}' => {
                stack.pop().ok_or(InvalidIndex)?;
            }
            b',' => {
                let limit = if stack.len() == 2 {
                    MAX_ROWS
                } else {
                    MAX_FILES
                };
                if let Some((b'[', n)) = stack.last_mut() {
                    *n += 1;
                    if *n > limit {
                        return Err(LimitExceeded);
                    }
                }
            }
            _ => {}
        }
        i += 1;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn depth_counts_containers_not_quoted_brackets() {
        for (depth, expected) in [(12, Ok(())), (13, Err(LimitExceeded))] {
            let json = format!("{}\"[\\\"[\"{}", "[".repeat(depth), "]".repeat(depth));
            assert_eq!(preflight(json.as_bytes()), expected);
        }
    }
}
