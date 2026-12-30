//! A key of a map or a set whose reads can be counted.
//!
//! What a lookup costs is not how often it is made but how many keys it reads: a hashed set reads
//! about one, an ordered map a few for each doubling of its size, and a list all of them. [`Key`]
//! tells them apart. It hides its value, so whatever holds one, a set, a map or a list, compares
//! and hashes it here, where the cost tests of this crate count it ([`crate::work::read_key`];
//! issue #1469). Outside test builds a key is its value and nothing else.

use std::cmp::Ordering;
use std::collections::HashSet;
use std::hash::{Hash, Hasher};

use crate::work;

/// A key, equal, ordered and hashed as the value it holds.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Key<T>(T);

/// A set of keys: the standard one, its hasher seeded at random.
#[cfg(not(test))]
pub(crate) type KeySet<T> = HashSet<Key<T>>;

/// A set of keys, its hasher seeded alike in every process, so that a test counts the same reads
/// on every run. A set also compares a key with each other key near its place whose hash agrees in
/// seven bits. Which keys do depends on the seed, and one that many walks look up, such as the
/// root, adds a read to every walk where it is one of them.
#[cfg(test)]
pub(crate) type KeySet<T> =
    HashSet<Key<T>, std::hash::BuildHasherDefault<std::hash::DefaultHasher>>;

impl<T> Key<T> {
    /// The key that holds `value`.
    #[inline]
    pub(crate) fn new(value: T) -> Self {
        Self(value)
    }

    /// The value held, at the cost of one read: comparing it is a read of the key too.
    #[inline]
    pub(crate) fn value(&self) -> &T {
        work::read_key();
        &self.0
    }
}

impl<T: PartialEq> PartialEq for Key<T> {
    #[inline]
    fn eq(&self, other: &Self) -> bool {
        work::read_key();
        self.0 == other.0
    }
}

impl<T: Eq> Eq for Key<T> {}

impl<T: Ord> PartialOrd for Key<T> {
    #[inline]
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl<T: Ord> Ord for Key<T> {
    #[inline]
    fn cmp(&self, other: &Self) -> Ordering {
        work::read_key();
        self.0.cmp(&other.0)
    }
}

impl<T: Hash> Hash for Key<T> {
    #[inline]
    fn hash<H: Hasher>(&self, state: &mut H) {
        work::read_key();
        self.0.hash(state);
    }
}

#[cfg(test)]
mod tests {
    use std::hash::{BuildHasher, RandomState};

    use super::*;
    use crate::work::{Counts, counted_within};

    /// Assert that `run` reads keys `reads` times, and does no other counted work.
    fn assert_reads<R>(reads: usize, run: impl FnOnce() -> R) {
        let (_, counts) = counted_within(Counts::UNLIMITED, run);
        assert_eq!(
            counts,
            Counts {
                keys: reads,
                ..Counts::default()
            }
        );
    }

    #[test]
    fn a_key_is_read_once_by_each_comparison_hash_and_look_at_its_value() {
        let (low, high) = (Key::new(1), Key::new(2));
        assert_reads(1, || low == high);
        assert_reads(1, || low.cmp(&high));
        assert_reads(1, || low < high);
        assert_reads(1, || RandomState::new().hash_one(low));
        assert_reads(1, || *low.value());
    }

    #[test]
    fn two_sets_of_the_same_keys_read_as_many_to_find_any_key() {
        let [first, second] = [(); 2].map(|()| (0..1_000).map(Key::new).collect::<KeySet<usize>>());
        for sought in (0..2_000).map(Key::new) {
            let [once, again] = [&first, &second]
                .map(|set| counted_within(Counts::UNLIMITED, || set.contains(&sought)));
            assert_eq!(once, again, "{sought:?}");
        }
    }

    #[test]
    fn a_list_reads_every_key_it_holds_to_find_none() {
        let list: Vec<Key<usize>> = (0..100).map(Key::new).collect();
        assert_reads(100, || list.contains(&Key::new(100)));
    }

    #[test]
    fn a_key_compares_and_hashes_as_the_value_it_holds() {
        let hasher = RandomState::new();
        for (left, right) in [("a", "b"), ("b", "a"), ("a", "a")] {
            let keys = (Key::new(left), Key::new(right));
            assert_eq!(keys.0 == keys.1, left == right);
            assert_eq!(keys.0.cmp(&keys.1), left.cmp(right));
            assert_eq!(keys.0.partial_cmp(&keys.1), left.partial_cmp(right));
            assert_eq!(hasher.hash_one(keys.0), hasher.hash_one(left));
        }
    }
}
