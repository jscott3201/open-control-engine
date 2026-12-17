//! FIFO proofs. A predecessor tree, not all paths, per asserted start.
use super::*;
use std::collections::VecDeque;
#[derive(Default)]
struct Tree {
    via: Map<S, (S, S)>,
    edges: Set<S>,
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
            let tree = self.walk(t)?;
            let mut n = want;
            while let Some((parent, id)) = tree.via.get(n) {
                facts.insert(id.clone());
                hit = true;
                n = parent;
            }
        }
        if !hit {
            for (t, _) in types {
                facts.extend(self.cache[t].edges.iter().cloned())
            }
        }
        Ok((!types.is_empty()).then_some(hit))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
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
