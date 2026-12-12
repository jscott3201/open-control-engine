//! Validate names before they can reach a URL or filesystem.
use crate::{
    MAX_BUNDLE_BYTES, MAX_FILE_BYTES,
    Refusal::{self, *},
    index::Row,
};
use std::collections::{BTreeMap, BTreeSet};

const COMMON: &[&str] = &[
    "card.md",
    "diagram.svg",
    "graph.cxf.jsonld",
    "graph.oce",
    "vectors.json",
];
const ROUTINE: &[&str] = &[
    "class-manifest.json",
    "interface.json",
    "overview.svg",
    "source.md",
    "specialization.json",
    "specialization.schema.json",
];

pub(super) fn component(s: &str) -> bool {
    if s.is_empty()
        || s.ends_with('.')
        || !s
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
    {
        return false;
    }
    let stem = s.split('.').next().unwrap_or_default().to_ascii_uppercase();
    !matches!(stem.as_str(), "CON" | "AUX" | "NUL" | "PRN")
        && !matches!(
            stem.as_bytes(),
            [b'C', b'O', b'M', b'0'..=b'9'] | [b'L', b'P', b'T', b'0'..=b'9']
        )
}
fn safe(path: &str) -> Result<(), Refusal> {
    if path.len() > 256 || path.split('/').count() > 16 {
        return Err(LimitExceeded);
    }
    if !path.split('/').all(component) {
        return Err(UnsafePath);
    }
    Ok(())
}

// A directory is exclusive at the bundle root. Retain spelling even for shared
// ancestors so `Area/a` and `area/b` cannot silently merge on another host.
#[derive(Default)]
pub(super) struct Directories {
    leaves: BTreeSet<String>,
    prefixes: BTreeMap<String, String>,
}
impl Directories {
    fn insert(&mut self, path: &str) -> Result<(), Refusal> {
        safe(path)?;
        let folded = path.to_ascii_lowercase();
        // At most 15 prefixes per leaf, independent of the number of rows.
        for (i, _) in path.match_indices('/') {
            let prefix = &folded[..i];
            if self.leaves.contains(prefix)
                || self
                    .prefixes
                    .entry(prefix.into())
                    .or_insert_with(|| path[..i].into())
                    != &path[..i]
            {
                return Err(UnsafePath);
            }
        }
        if self.prefixes.contains_key(&folded) || !self.leaves.insert(folded) {
            return Err(UnsafePath);
        }
        Ok(())
    }
}

pub(super) fn check(row: &Row, dirs: &mut Directories) -> Result<(), Refusal> {
    dirs.insert(&row.path)?;
    let routine = row.kind == "routine";
    if !component(&row.equipment)
        || !component(&row.id)
        || if routine {
            !row.path.starts_with("routines/g36/")
        } else {
            row.path != format!("faults/{}/{}", row.equipment, row.id)
        }
    {
        return Err(UnsafePath);
    }
    let mut files = Directories::default();
    let mut total = 0_u64;
    for file in &row.files {
        files.insert(&file.path)?;
        if file.bytes > MAX_FILE_BYTES as u64 {
            return Err(LimitExceeded);
        }
        total += file.bytes;
        if total > MAX_BUNDLE_BYTES as u64 {
            return Err(LimitExceeded);
        }
    }
    if !row.files.windows(2).all(|p| p[0].path < p[1].path) {
        return Err(InvalidIndex);
    }
    let mut required: BTreeSet<_> = COMMON.iter().copied().collect();
    if routine {
        required.extend(ROUTINE)
    }
    if row.status != "draft" {
        required.insert("receipt.json");
    }
    let mut sources = BTreeSet::new();
    let mut graphs = BTreeSet::new();
    for file in &row.files {
        if required.remove(file.path.as_str()) {
            continue;
        }
        let name = file.path.strip_prefix("mutants/").ok_or(InvalidBundle)?;
        if let Some(stem) = name.strip_suffix(".oce").filter(|s| component(s)) {
            sources.insert(stem);
        } else if let Some(stem) = name.strip_suffix(".cxf.jsonld").filter(|s| component(s)) {
            graphs.insert(stem);
        } else {
            return Err(InvalidBundle);
        }
    }
    if !required.is_empty() || sources != graphs || (row.status != "draft" && sources.is_empty()) {
        return Err(InvalidBundle);
    }
    Ok(())
}
