//! Signal membership is independent of the direction of metadata flow.
use super::*;
use std::collections::BTreeMap;

struct Member {
    iri: Arc<str>,
    priority: u8,
    owner: &'static str,
    attrs: Attrs,
}

pub(super) fn gather(m: &mut ModelGraph, diags: &mut Findings) {
    let nc = m.connectors.len();
    let ni = nc + m.boundary_inputs.len();
    let no = ni + m.boundary_outputs.len();
    let mut rows: Vec<_> = m
        .connectors
        .iter()
        .map(|c| Member {
            iri: subject_of(c),
            owner: "connector",
            priority: if c.dir == Dir::Out { 1 } else { 2 },
            attrs: c.attrs.clone(),
        })
        .collect();
    let mut boundary = BTreeMap::new();
    for b in &m.boundary_inputs {
        boundary.insert(b.iri.as_ref(), rows.len());
        rows.push(Member {
            iri: b.iri.clone(),
            priority: 0,
            owner: "boundary input",
            attrs: b.attrs.clone(),
        });
    }
    for b in &m.boundary_outputs {
        boundary.insert(b.iri.as_ref(), rows.len());
        rows.push(Member {
            iri: b.iri.clone(),
            priority: 2,
            owner: "boundary output",
            attrs: b.attrs.clone(),
        });
    }
    let mut links = Vec::new();
    let deg = in_degrees(m);
    for edge in &m.connections {
        let a = edge.from.0 as usize;
        let b = edge.to.0 as usize;
        if a < nc && deg.get(b) == Some(&1) {
            links.push((a, b));
        }
    }
    for (j, b) in m.boundary_outputs.iter().enumerate() {
        let i = b.source.0 as usize;
        if m.connectors
            .get(i)
            .is_some_and(|c| c.dir == Dir::Out && b.attrs.matches(c.value_type))
        {
            links.push((i, ni + j));
        }
    }

    let mut shared = std::collections::HashMap::new();
    for id in &m.external_inputs {
        let i = id.0 as usize;
        if let Some(iri) = m.connectors.get(i).and_then(|c| c.iri.as_deref())
            && let Some(j) = *shared
                .entry((iri.as_ptr(), iri.len()))
                .or_insert_with(|| boundary.get(iri).copied().filter(|&j| j < ni))
        {
            links.push((i, j));
        }
    }
    let mut minted = BTreeMap::new();
    for b in &m.blocks {
        if matches!(
            b.class_iri.as_ref(),
            "urn:oce:lowering#PassThrough.Real"
                | "urn:oce:lowering#PassThrough.Integer"
                | "urn:oce:lowering#PassThrough.Boolean"
        ) && let ([x], [y]) = (b.inputs.as_slice(), b.outputs.as_slice())
        {
            let (i, j) = (x.0 as usize, y.0 as usize);
            if i < nc && j < nc {
                links.push((i, j));
                if let Some(iri) = m.connectors[j].iri.as_deref() {
                    minted.insert(iri, j);
                }
            }
        }
    }
    for signal in &m.signals {
        let mut group = Vec::new();
        for e in signal {
            if let Some(a) = &e.erased {
                group.push(rows.len());
                rows.push(Member {
                    iri: e.iri.clone(),
                    priority: if e.root == Some(Dir::In) { 0 } else { 2 },
                    owner: match e.root {
                        Some(Dir::In) => "boundary input",
                        Some(Dir::Out) => "boundary output",
                        None => "nested boundary",
                    },
                    attrs: a.clone(),
                });
            } else if let Some(i) = e.connector.map(|id| id.0 as usize).filter(|&i| i < nc) {
                rows[i].iri = e.iri.clone();
                group.push(i);
            } else if let Some(&i) = boundary.get(e.iri.as_ref()) {
                group.push(i);
            } else if let Some(&i) = minted.get(e.iri.as_ref()) {
                group.push(i);
            }
        }
        for pair in group.windows(2) {
            links.push((pair[0], pair[1]));
        }
    }
    let mut groups = Groups::of(rows.len());
    for (a, b) in links {
        groups.join(a, b);
    }
    let mut components = BTreeMap::<usize, Vec<usize>>::new();
    for i in 0..rows.len() {
        components
            .entry(groups.representative(i))
            .or_default()
            .push(i);
    }
    let mut ordered: Vec<_> = components.into_values().collect();
    for ids in &mut ordered {
        ids.sort_unstable_by(|&a, &b| {
            rows[a].priority.cmp(&rows[b].priority).then_with(|| {
                if Arc::ptr_eq(&rows[a].iri, &rows[b].iri) {
                    std::cmp::Ordering::Equal
                } else {
                    rows[a].iri.cmp(&rows[b].iri)
                }
            })
        });
    }
    ordered.sort_by(|a, b| rows[a[0]].iri.cmp(&rows[b[0]].iri));
    for ids in ordered {
        let subject = rows[ids[0]].iri.clone();
        let mut conflict = false;
        let mut declared_by = None;
        for &i in &ids {
            let complete = match &rows[i].attrs {
                Attrs::Real(a) => a.min.is_some() && a.max.is_some(),
                Attrs::Integer(a) => a.min.is_some() && a.max.is_some(),
                _ => false,
            };
            if complete || ids.len() == 1 {
                declared_by = Some(rows[i].owner);
                break;
            }
        }
        for field in [
            RealAttr::Unit,
            RealAttr::Quantity,
            RealAttr::Min,
            RealAttr::Max,
        ] {
            let values: Vec<_> = ids
                .iter()
                .filter_map(|&i| {
                    let a = &rows[i].attrs;
                    let v = if let Attrs::Integer(b) = a {
                        match field {
                            RealAttr::Min => b.min,
                            RealAttr::Max => b.max,
                            _ => None,
                        }
                        .map(AttrVal::Int)
                    } else {
                        read_real(a, field)
                    };
                    v.map(|v| (i, v))
                })
                .collect();
            let Some((src, first)) = values.first() else {
                continue;
            };
            if let Some((other, _)) = values.iter().find(|(_, v)| !v.same(first)) {
                conflict |= matches!(field, RealAttr::Min | RealAttr::Max);
                diags.raise(|| {
                    let distinct = displayed_values(
                        values.iter().map(|(_, v)| v.spelling()).collect(),
                        Listing::Conflict { nested: ids.iter().any(|&i| i >= no) },
                    );
                    Diagnostic::error(field.conflict_code(),format!(
                        "connected cluster members declare conflicting {} values {distinct}; §7.10 (R13.1) requires agreement ({} and {})",
                        field.label(),oce_diag::quoted_identifier(&rows[*src].iri),oce_diag::quoted_identifier(&rows[*other].iri)
                    )).with_subject(subject.clone())
                });
                continue;
            }
            for &i in &ids {
                let a = &mut rows[i].attrs;
                if let (Attrs::Integer(b), AttrVal::Int(v)) = (&mut *a, first) {
                    match field {
                        RealAttr::Min => b.min = Some(*v),
                        RealAttr::Max => b.max = Some(*v),
                        _ => (),
                    }
                } else {
                    write_real(a, field, first);
                }
            }
        }
        let display: Vec<_> = ids
            .iter()
            .filter_map(|&i| read_display_unit(&rows[i].attrs))
            .collect();
        if display.iter().any(|s| s != &display[0]) {
            diags.raise(|| Diagnostic::warning(DiagCode::DisplayUnitDivergence,format!("connected cluster members declare divergent displayUnit values {}; non-computational, advisory only (§7.17, R13.3)",displayed_values(display,Listing::Display))).with_subject(subject.clone()));
        }
        if !conflict {
            super::super::crossed_bounds::check_signal(
                &rows[ids[0]].attrs,
                &subject,
                declared_by,
                rows[ids[0]].priority == 0,
                ids.iter().filter(|&&i| i < nc).count(),
                ids.iter().filter(|&&i| (ni..no).contains(&i)).count(),
                diags,
            );
        }
    }
    if diags.has_ended() || diags.iter().any(Diagnostic::is_error) {
        return;
    }
    for (c, r) in m.connectors.iter_mut().zip(&rows[..nc]) {
        c.attrs = r.attrs.clone();
    }
    for (c, r) in m.boundary_inputs.iter_mut().zip(&rows[nc..ni]) {
        c.attrs = r.attrs.clone();
    }
    for (c, r) in m.boundary_outputs.iter_mut().zip(&rows[ni..no]) {
        c.attrs = r.attrs.clone();
    }
}
/// Disjoint groups of endpoint indices: a union-find with path halving and union by size.
struct Groups {
    /// Each index's parent; a representative is its own.
    parent: Vec<usize>,
    /// The size of the group each representative stands for.
    size: Vec<usize>,
}

impl Groups {
    /// `count` groups of one index each.
    fn of(count: usize) -> Self {
        Self {
            parent: (0..count).collect(),
            size: vec![1; count],
        }
    }

    /// The representative of `index`'s group.
    fn representative(&mut self, mut index: usize) -> usize {
        while self.parent[index] != index {
            self.parent[index] = self.parent[self.parent[index]];
            index = self.parent[index];
        }
        index
    }

    /// Make the groups of `a` and `b` one.
    fn join(&mut self, a: usize, b: usize) {
        let (a, b) = (self.representative(a), self.representative(b));
        if a == b {
            return;
        }
        let (small, large) = if self.size[a] < self.size[b] {
            (a, b)
        } else {
            (b, a)
        };
        self.parent[small] = large;
        self.size[large] += self.size[small];
    }
}
