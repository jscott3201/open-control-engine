//! FIFO proofs. A predecessor tree, not all paths, per asserted start.
use super::*;
use std::collections::VecDeque;
const SOFTWARE: &str = "https://w3id.org/open-control/brick#SoftwareSignal";
const DERIVED: &str = "https://w3id.org/open-control/brick#DerivedSignal";
#[derive(Default)]
struct Tree {
    via: Map<S, (S, S)>,
    edges: Set<S>,
}
impl Tree {
    /// Cite the shortest chain from the start to `top`, if there is one.
    fn cite(&self, top: &str, facts: &mut Set<S>) -> bool {
        let mut n = top;
        while let Some((child, id)) = self.via.get(n) {
            facts.insert(id.clone());
            n = child;
        }
        self.via.contains_key(top)
    }
}
#[derive(Default)]
pub struct Equipment {
    parents: Map<S, Vec<(S, S)>>,
    cache: Map<S, Tree>,
    charged: usize,
}
impl Equipment {
    pub fn new(edges: &[(S, S)]) -> Self {
        let mut e = Self::default();
        for (i, (a, b)) in edges.iter().enumerate() {
            e.parents
                .entry(a.clone())
                .or_default()
                .push((b.clone(), format!("index:{i}").into()));
        }
        for v in e.parents.values_mut() {
            v.sort()
        }
        e
    }
    /// Leave this much less of the budget, to reach its end in a test.
    #[cfg(test)]
    pub fn spend(&mut self, edges: usize) {
        self.charged += edges;
    }
    fn walk(&mut self, start: &S) -> Result<&Tree> {
        if !self.cache.contains_key(start) {
            let mut t = Tree::default();
            let mut q = VecDeque::from([start.clone()]);
            while let Some(n) = q.pop_front() {
                for (parent, id) in self.parents.get(&n).into_iter().flatten() {
                    if self.charged == 262144 {
                        return Err(limit("traversal"));
                    }
                    self.charged += 1;
                    t.edges.insert(id.clone());
                    if parent != start && !t.via.contains_key(parent) {
                        t.via.insert(parent.clone(), (n.clone(), id.clone()));
                        q.push_back(parent.clone());
                    }
                }
            }
            self.cache.insert(start.clone(), t);
        }
        Ok(&self.cache[start])
    }
    pub fn check(
        &mut self,
        types: &[(S, S)],
        want: &str,
        facts: &mut Set<S>,
    ) -> Result<Option<bool>> {
        let mut hit = false;
        for (t, _) in types {
            if &**t == want {
                hit = true;
                continue;
            }
            hit |= self.walk(t)?.cite(want, facts);
        }
        if !hit {
            for (t, _) in types {
                facts.extend(self.cache[t].edges.iter().cloned())
            }
        }
        Ok((!types.is_empty()).then_some(hit))
    }
    /// Whether a host may declare an input of this class as its own: a software signal, or a
    /// class below it, and no derived signal. A chain through `DERIVED` bars the class even
    /// where another chain leads around it, as the reviewed index bars it by holding no pair
    /// for such a class. Walks share the budget and the cache of the equipment tests.
    pub fn declarable(&mut self, class: &S, facts: &mut Set<S>) -> Result<bool> {
        if &**class == SOFTWARE {
            return Ok(true);
        }
        let tree = self.walk(class)?;
        let derived = &**class == DERIVED || tree.via.contains_key(DERIVED);
        if !derived && tree.cite(SOFTWARE, facts) {
            return Ok(true);
        }
        facts.extend(tree.edges.iter().cloned());
        Ok(false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn shared_paths_and_cycles_charge_per_start_independent_of_site_order() {
        use crate::wire::{Index, Request, TYPE};
        let mut r: Request =
            serde_json::from_slice(include_bytes!("../tests/request.json")).unwrap();
        let mut index: Index =
            serde_json::from_slice(include_bytes!("../tests/equipment.json")).unwrap();
        // Deliberately list the lexically later parent first. Starts a
        // and e share a cyclic suffix; d is also an asserted exact match.
        index.edges = [
            ("a", "c"),
            ("a", "b"),
            ("b", "d"),
            ("c", "d"),
            ("d", "b"),
            ("e", "c"),
        ]
        .map(|(a, b)| (a.into(), b.into()))
        .to_vec();
        r.triples = [
            ("first", "unit", "e"),
            ("second", "unit", "a"),
            ("exact", "unit", "d"),
            ("shared", "other", "e"),
        ]
        .map(|(id, n, t)| (id.into(), n.into(), TYPE.into(), t.into()))
        .to_vec();
        for _ in 0..2 {
            let mut site = site::Site::new(&r, &index);
            let mut facts = Set::new();
            assert_eq!(
                site.equipment.check(&site.types["unit"], "d", &mut facts),
                Ok(Some(true))
            );
            assert_eq!(
                json!(facts),
                json!(["index:1", "index:2", "index:3", "index:5"])
            );
            // a walks five edges, e four. Equality does not walk d.
            assert_eq!(site.equipment.charged, 9);
            assert_eq!(site.equipment.cache.len(), 2);
            facts.clear();
            assert_eq!(
                site.equipment.check(&site.types["other"], "b", &mut facts),
                Ok(Some(true))
            );
            assert_eq!(json!(facts), json!(["index:3", "index:4", "index:5"]));
            assert_eq!(site.equipment.charged, 9);
            facts.clear();
            assert_eq!(
                site.equipment
                    .check(&site.types["unit"], "missing", &mut facts),
                Ok(Some(false))
            );
            assert_eq!(
                json!(facts),
                json!([
                    "index:0", "index:1", "index:2", "index:3", "index:4", "index:5"
                ])
            );
            assert_eq!(site.equipment.charged, 11);
            r.triples.reverse();
        }
    }
    #[test]
    fn shortest_lexical_path_and_all_failed_edges_survive_cycles() {
        let edges = vec![
            ("a".into(), "b".into()),
            ("a".into(), "c".into()),
            ("b".into(), "d".into()),
            ("c".into(), "d".into()),
            ("d".into(), "a".into()),
        ];
        let mut e = Equipment::new(&edges);
        let mut f = Set::new();
        let types = [("a".into(), "type".into())];
        assert_eq!(e.check(&types, "a", &mut f), Ok(Some(true)));
        assert_eq!(e.charged, 0);
        assert_eq!(e.check(&types, "d", &mut f), Ok(Some(true)));
        assert_eq!(json!(f), json!(["index:0", "index:2"]));
        assert_eq!(e.charged, 5);
        f.clear();
        assert_eq!(e.check(&types, "missing", &mut f), Ok(Some(false)));
        assert_eq!(f.len(), 5);
        assert_eq!(e.charged, 5);
    }
    #[test]
    fn traversal_counts_visited_edges_before_cache_hits() {
        let mut e = Equipment::new(&[
            ("a".into(), "b".into()),
            ("b".into(), "a".into()),
            ("c".into(), "b".into()),
        ]);
        e.charged = 262142;
        e.walk(&"a".into()).unwrap();
        e.walk(&"a".into()).unwrap();
        assert_eq!(e.charged, 262144);
        assert_eq!(e.walk(&"c".into()).err(), Some(limit("traversal")));
    }
}
