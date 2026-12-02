//! The dotted parameter paths of [`ParamTable`](super::ParamTable), held in parts and found by
//! their hash (issue #807).
//!
//! A parameter's path is its block's instance IRI, `.` and its name, or `b<id>`, `.` and its name
//! for a hand-built block with no IRI. The table used to spell every path and keep it twice, as
//! the row's path and as the index's key: three times the IRI's length a parameter once the
//! string had grown, so a block under a long IRI held its IRI once per parameter in each copy.
//! Each row now holds its block's IRI shared (`Arc<str>`) and its name, and the index holds the
//! hash of each spelled path beside the row's position, sorted. A lookup hashes the path it is
//! given, takes the rows with that hash, and compares their parts with the path, so a path is
//! spelled only when [`ParamTable::iter`](super::ParamTable::iter) hands it out.
//!
//! The answers are the ones a map from the spelled path to the first row would give: the first
//! row whose parts spell the path is the one found, so two rows whose hashes collide are told
//! apart by their parts. The hash is the
//! crate's [`StableHash`] fed the path's bytes one at a time (FNV-1a over 128 bits, defined byte
//! by byte), so a row hashed as its base, `.` and name and a lookup hashed as one string are the
//! same fold over the same bytes whatever the toolchain, and the index is the same for one model
//! on every load and every build. It decides only which rows are compared, never which one is
//! found, and nothing iterates it or prints it: `iter` walks the rows in their order, and
//! `ParamTable`'s `Debug` shows the rows alone.
//!
//! The hash is unkeyed, so a document can craft paths that collide (issue #813). The rows of one
//! hash are therefore kept in the order of their paths' bytes, compared in parts and never
//! spelled, with the row as the final tie-break, and a lookup searches them by halving: a path
//! that collides with `k` rows costs `O(log k)` comparisons of at most its own length, never `k`.
//! The first of the rows spelling one path is still the one found, as the tie-break puts it first
//! among them. Nothing here is keyed per process: the order is a function of the rows' bytes, so
//! nothing observable could depend on a random key.

use std::cmp::Ordering;
use std::sync::Arc;

use oce_model::BlockId;

use crate::stable_hash::StableHash;

/// A hash of a path's bytes, fed in pieces whose concatenation is the path. Each implementation
/// is a fold over the bytes alone, so how the path is cut into pieces never changes the result.
pub(super) trait PathHash: Default {
    /// Fold `bytes` in, one byte at a time.
    fn write(&mut self, bytes: &[u8]);
    /// The hash of the bytes folded so far.
    fn finish(self) -> u128;
}

/// The index's hash: [`StableHash`], whose `write_bytes` folds one byte at a time.
pub(super) struct StablePathHash(StableHash);

impl Default for StablePathHash {
    fn default() -> Self {
        Self(StableHash::new())
    }
}

impl PathHash for StablePathHash {
    fn write(&mut self, bytes: &[u8]) {
        self.0.write_bytes(bytes);
    }

    fn finish(self) -> u128 {
        self.0.finish()
    }
}

/// What a parameter's path starts with: its block's instance IRI, shared with the model, or the
/// synthetic `b<id>` of a hand-built block that has none.
#[derive(Clone, Debug)]
pub(super) enum PathBase {
    /// The block's instance IRI.
    Iri(Arc<str>),
    /// No IRI: the path starts `b<id>`, the block's id in decimal.
    Unnamed(BlockId),
}

impl PathBase {
    /// The base of a parameter of a block whose instance IRI is `iri`.
    pub(super) fn of(iri: Option<&Arc<str>>, block: BlockId) -> Self {
        iri.map_or(Self::Unnamed(block), |iri| Self::Iri(Arc::clone(iri)))
    }

    /// Feed the path's bytes, base, `.` and `name`, to `hasher`, as one string would be fed.
    fn hash_path(&self, name: &str, hasher: &mut impl PathHash) {
        self.with_pieces(name, |pieces| {
            for piece in pieces {
                hasher.write(piece);
            }
        });
    }

    /// Call `f` with the path's bytes, base, `.` and `name`, as pieces whose concatenation is the
    /// path: nothing is spelled, and a block id is written in decimal into a buffer on the stack.
    fn with_pieces<R>(&self, name: &str, f: impl FnOnce(&[&[u8]]) -> R) -> R {
        match self {
            Self::Iri(iri) => f(&[iri.as_bytes(), b".", name.as_bytes()]),
            Self::Unnamed(block) => {
                let mut buffer = [0u8; 10];
                f(&[b"b", decimal(block.0, &mut buffer), b".", name.as_bytes()])
            }
        }
    }

    /// The path, base, `.` and `name`, spelled.
    pub(super) fn path(&self, name: &str) -> String {
        match self {
            Self::Iri(iri) => format!("{iri}.{name}"),
            Self::Unnamed(block) => format!("b{}.{name}", block.0),
        }
    }
}

/// `value` in decimal, written into the end of `buffer` (ten digits hold every `u32`).
fn decimal(mut value: u32, buffer: &mut [u8; 10]) -> &[u8] {
    let mut start = buffer.len();
    loop {
        start -= 1;
        // `value % 10` is a digit, so the cast cannot truncate.
        buffer[start] = b'0' + (value % 10) as u8;
        value /= 10;
        if value == 0 {
            return &buffer[start..];
        }
    }
}

/// The order of two byte strings each given as pieces whose concatenation is the string: the
/// order of the concatenations, `str`'s own order for UTF-8, found without spelling either. Each
/// step compares the longest run both current pieces hold, so the cost is the shorter string's
/// length plus the pieces.
fn compare_pieces(mut left: &[&[u8]], mut right: &[&[u8]]) -> Ordering {
    let (mut x, mut y): (&[u8], &[u8]) = (&[], &[]);
    loop {
        while x.is_empty() {
            let Some((first, rest)) = left.split_first() else {
                break;
            };
            (x, left) = (first, rest);
        }
        while y.is_empty() {
            let Some((first, rest)) = right.split_first() else {
                break;
            };
            (y, right) = (first, rest);
        }
        match (x.is_empty(), y.is_empty()) {
            (true, true) => return Ordering::Equal,
            (true, false) => return Ordering::Less,
            (false, true) => return Ordering::Greater,
            (false, false) => {}
        }
        let run = x.len().min(y.len());
        match x[..run].cmp(&y[..run]) {
            Ordering::Equal => (x, y) = (&x[run..], &y[run..]),
            unequal => return unequal,
        }
    }
}

/// The order of the path `base`, `.` and `name` against `path`.
fn compare_with(base: &PathBase, name: &str, path: &str) -> Ordering {
    base.with_pieces(name, |pieces| compare_pieces(pieces, &[path.as_bytes()]))
}

/// The order of two rows' paths, each `(base, name)`, compared in parts.
fn compare_rows(left: (&PathBase, &str), right: (&PathBase, &str)) -> Ordering {
    left.0.with_pieces(left.1, |l| {
        right.0.with_pieces(right.1, |r| compare_pieces(l, r))
    })
}

/// The rows' positions sorted by the hash of their spelled paths, then by the paths' bytes, then
/// by row: so within one hash the rows are in path order, and the rows spelling one path in row
/// order.
#[derive(Clone, Default)]
pub(super) struct PathIndex {
    by_hash: Vec<(u128, usize)>,
}

impl PathIndex {
    /// Index the rows `parts` yields, in row order, as `(base, name)`.
    pub(super) fn of<'a>(parts: impl Iterator<Item = (&'a PathBase, &'a str)>) -> Self {
        Self::hashed_by::<StablePathHash>(parts)
    }

    /// The first row whose path is `path`, `part(row)` giving each row's `(base, name)`.
    pub(super) fn find<'a>(
        &self,
        path: &str,
        part: impl Fn(usize) -> (&'a PathBase, &'a str),
    ) -> Option<usize> {
        self.find_hashed_by::<StablePathHash>(path, part)
    }

    /// [`Self::of`] with the hasher `H`, which tests replace with one whose hashes collide.
    ///
    /// Sorting compares two rows' paths only when their hashes are equal, so `O(n log n)` hash
    /// comparisons, plus, for `k` rows sharing one hash, `O(k log k)` path comparisons of at most
    /// the shorter path's length each.
    fn hashed_by<'a, H: PathHash>(parts: impl Iterator<Item = (&'a PathBase, &'a str)>) -> Self {
        let mut keyed: Vec<(u128, usize, &'a PathBase, &'a str)> = parts
            .enumerate()
            .map(|(row, (base, name))| {
                let mut hasher = H::default();
                base.hash_path(name, &mut hasher);
                (hasher.finish(), row, base, name)
            })
            .collect();
        keyed.sort_unstable_by(|left, right| {
            left.0
                .cmp(&right.0)
                .then_with(|| compare_rows((left.2, left.3), (right.2, right.3)))
                .then(left.1.cmp(&right.1))
        });
        Self {
            by_hash: keyed
                .into_iter()
                .map(|(hash, row, _, _)| (hash, row))
                .collect(),
        }
    }

    /// [`Self::find`] with the hasher `H` the index was built with.
    ///
    /// The rows with the path's hash are found by halving the hashes, and among them the first
    /// whose path is not before `path` by halving the paths: `part` is called once for each path
    /// compared, at most `ceil(log2(k)) + 2` times for `k` rows sharing the hash.
    fn find_hashed_by<'a, H: PathHash>(
        &self,
        path: &str,
        part: impl Fn(usize) -> (&'a PathBase, &'a str),
    ) -> Option<usize> {
        let mut hasher = H::default();
        hasher.write(path.as_bytes());
        let hash = hasher.finish();
        let start = self.by_hash.partition_point(|&(h, _)| h < hash);
        let len = self.by_hash[start..].partition_point(|&(h, _)| h == hash);
        let bucket = &self.by_hash[start..start + len];
        let first = bucket.partition_point(|&(_, row)| {
            let (base, name) = part(row);
            compare_with(base, name, path) == Ordering::Less
        });
        let &(_, row) = bucket.get(first)?;
        let (base, name) = part(row);
        (compare_with(base, name, path) == Ordering::Equal).then_some(row)
    }
}

#[cfg(test)]
#[path = "path_index_tests.rs"]
mod tests;
