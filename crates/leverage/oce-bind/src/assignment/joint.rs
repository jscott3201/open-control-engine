//! Project the full DFS leaves, never a product of obligations and leaves.
//! Every locally surviving projection occurs, since no joint failure prunes.
//! Thus diagnostics and support can be computed directly from sparse tables.
use super::*;

// A pattern fixes a choice (ordinal among survivors) on each varying input
// of an ordered obligation. Fixed inputs have already been checked at lookup.
type Pattern = Vec<(usize, usize)>;
#[derive(Default)]
struct Factors {
    denied: Set<Pattern>,
    // Each ID must independently affirm the projection. Different scopes
    // cannot corroborate one another. Intersect only after resolving votes.
    required: Map<(bool, Vec<usize>), Set<Pattern>>,
}

fn reason(v: &mut Work, i: usize, code: &'static str) {
    v.row
        .reasons
        .insert((code, Some(v.choices[i].point.clone())));
}

fn find(v: &Work, axis: &[usize], point: &S) -> Option<usize> {
    axis.binary_search_by(|&i| v.choices[i].point.cmp(point))
        .ok()
}

pub(super) fn project(
    work: &mut [Work],
    axes: &[Vec<usize>],
    leaves: usize,
    rules: &[Test],
    site: &Site,
    witness: &mut Witness,
) {
    let mut factors = Factors::default();
    let mut distinct = Set::new();
    let mut obligations = vec![[0usize; 2]; work.len()];
    let mut covered: Vec<_> = axes.iter().map(|a| vec![[0usize; 2]; a.len()]).collect();
    for (q, inputs) in rules {
        if &*q.relation == "distinct" {
            let mut group = inputs.clone();
            group.sort_unstable();
            distinct.insert(group);
            continue;
        }
        let role = &*q.relation == "role";
        let kind = usize::from(role);
        let wrong = if role { "wrong-role" } else { "wrong-pair" };
        let mut size = 1;
        let mut varying = Vec::new();
        for &i in inputs {
            obligations[i][kind] += 1;
            size *= axes[i].len();
            if axes[i].len() > 1 {
                varying.push(i);
            }
        }
        let mut yes = Set::new();
        let mut counts = Map::new();
        for (points, votes) in site.pairings.get(&q.id).into_iter().flatten() {
            let Some(hits) = inputs
                .iter()
                .zip(points)
                .map(|(&i, p)| find(&work[i], &axes[i], p).map(|j| (i, j)))
                .collect::<Option<Vec<_>>>()
            else {
                continue;
            };
            witness.votes(votes);
            for &(i, j) in &hits {
                *counts.entry((i, j)).or_insert(0usize) += 1;
                if votes.no {
                    reason(
                        &mut work[i],
                        axes[i][j],
                        if votes.yes { "fact-conflict" } else { wrong },
                    );
                }
            }
            // Only now is each ordered point mapped to its input. Check
            // slower-changing DFS axes first for both positive and negative
            // masks, regardless of the declaration's tuple orientation.
            let mut pattern: Pattern = hits
                .into_iter()
                .filter(|&(i, _)| axes[i].len() > 1)
                .collect();
            pattern.sort_unstable();
            match (votes.yes, votes.no) {
                (true, false) => {
                    yes.insert(pattern);
                }
                (false, true) => {
                    factors.denied.insert(pattern);
                }
                _ => (), // Opposed votes leave this obligation unresolved.
            }
        }
        // A point avoids a missing reason only if every completion in
        // every applicable obligation had a vote, even a conflicting one.
        for ((i, j), n) in counts {
            if n == size / axes[i].len() {
                covered[i][j][kind] += 1;
            }
        }
        if yes.len() < size {
            // Intersect obligations on the same axes in pattern order.
            varying.sort_unstable();
            factors
                .required
                .entry((role, varying))
                .and_modify(|prior| prior.retain(|p| yes.contains(p)))
                .or_insert(yes);
        }
    }
    for (i, axis) in axes.iter().enumerate() {
        for (j, &a) in axis.iter().enumerate() {
            for (kind, code) in ["missing-pair", "missing-role"].into_iter().enumerate() {
                if covered[i][j][kind] < obligations[i][kind] {
                    reason(&mut work[i], a, code);
                }
            }
        }
    }
    collisions(work, axes, distinct, &mut factors);
    rank(work, axes, leaves, factors);
}

// A distinct failure is the union of pair collisions. A participant outside
// a colliding pair sees that failure at *every* surviving choice. Cache each
// varying pair once; there are at most 20 varying axes (2^20 extensions).
fn collisions(
    work: &mut [Work],
    axes: &[Vec<usize>],
    groups: Set<Vec<usize>>,
    factors: &mut Factors,
) {
    let mut pairs = Map::new();
    let mut all = Set::new();
    for group in groups {
        let mut fixed = Map::new();
        let mut varying = Vec::new();
        let mut always = false;
        for &i in &group {
            if axes[i].len() == 1 {
                let p = work[i].choices[axes[i][0]].point.clone();
                always |= fixed.insert(p, i).is_some();
            } else {
                varying.push(i);
            }
        }
        if always {
            factors.denied.insert(vec![]);
            all.extend(group);
            continue;
        }
        let mut incident = Map::new();
        let mut total = 0;
        let mut collision = |i, j| {
            total += 1;
            *incident.entry(i).or_insert(0usize) += 1;
            *incident.entry(j).or_insert(0usize) += 1;
        };
        for (k, &i) in varying.iter().enumerate() {
            for (p, &j) in &fixed {
                if let Some(a) = find(&work[i], &axes[i], p) {
                    collision(i, j);
                    reason(&mut work[i], axes[i][a], "wrong-distinct");
                    reason(&mut work[j], axes[j][0], "wrong-distinct");
                    factors.denied.insert(vec![(i, a)]);
                }
            }
            for &j in &varying[..k] {
                if *pairs.entry((i, j)).or_insert_with(|| {
                    let mut any = false;
                    for (a, &x) in axes[i].iter().enumerate() {
                        if let Some(b) = find(&work[j], &axes[j], &work[i].choices[x].point) {
                            any = true;
                            reason(&mut work[i], x, "wrong-distinct");
                            reason(&mut work[j], axes[j][b], "wrong-distinct");
                            factors.denied.insert(vec![(j, b), (i, a)]);
                        }
                    }
                    any
                }) {
                    collision(i, j);
                }
            }
        }
        for i in group {
            if incident.get(&i).copied().unwrap_or(0) < total {
                all.insert(i);
            }
        }
    }
    for i in all {
        for &x in &axes[i] {
            reason(&mut work[i], x, "wrong-distinct");
        }
    }
}

// Stream DFS leaf ordinals in fixed tiles. Scratch is linear in the sum
// of axis lengths, never their product. Per tile visit only sparse vote
// patterns, not every declaration for every leaf. No per-leaf allocations.
const WORDS: usize = 16;
const TILE: usize = WORDS * 64;
type Mask = [u64; WORDS];

fn union(out: &mut Mask, patterns: &[Pattern], masks: &[Vec<Mask>]) {
    'pattern: for pattern in patterns {
        let mut hit = [u64::MAX; WORDS];
        for &(i, j) in pattern {
            let mask = &masks[i][j];
            if *mask == [0; WORDS] {
                continue 'pattern;
            }
            for k in 0..WORDS {
                hit[k] &= mask[k];
            }
        }
        for k in 0..WORDS {
            out[k] |= hit[k];
        }
    }
}

fn rank(work: &mut [Work], axes: &[Vec<usize>], leaves: usize, factors: Factors) {
    let denied: Vec<_> = factors.denied.into_iter().collect();
    let required: Vec<Vec<_>> = factors
        .required
        .into_values()
        .map(|s| s.into_iter().collect())
        .collect();
    let mut fixed = Proven;
    let mut varying = vec![];
    let mut stride = 1;
    for (i, a) in axes.iter().enumerate().rev() {
        if a.len() == 1 {
            fixed = fixed.min(work[i].choices[a[0]].local);
        } else {
            varying.push((i, stride));
            stride *= a.len();
        }
    }
    if required.iter().any(Vec::is_empty) {
        fixed = Unknown;
    }
    let mut masks: Vec<_> = axes.iter().map(|a| vec![[0; WORDS]; a.len()]).collect();
    let mut best = Rejected;
    for start in (0..leaves).step_by(TILE) {
        let len = TILE.min(leaves - start);
        let mut proven = [if fixed == Proven { u64::MAX } else { 0 }; WORDS];
        for &(i, step) in &varying {
            for t in 0..len {
                let j = (start + t) / step % axes[i].len();
                let bit = 1 << (t % 64);
                masks[i][j][t / 64] |= bit;
                if work[i].choices[axes[i][j]].local == Unknown {
                    proven[t / 64] &= !bit;
                }
            }
        }
        let mut rejected = [0; WORDS];
        union(&mut rejected, &denied, &masks);
        for group in &required {
            if proven == [0; WORDS] {
                break;
            }
            let mut affirmed = [0; WORDS];
            union(&mut affirmed, group, &masks);
            for k in 0..WORDS {
                proven[k] &= affirmed[k];
            }
        }
        for t in 0..len {
            let bit = 1 << (t % 64);
            let score = if rejected[t / 64] & bit != 0 {
                Rejected
            } else if proven[t / 64] & bit != 0 {
                Proven
            } else {
                Unknown
            };
            best = best.max(score);
            for &(i, step) in &varying {
                let j = (start + t) / step % axes[i].len();
                masks[i][j][t / 64] &= !bit;
                let a = &mut work[i].choices[axes[i][j]];
                a.joint = a.joint.max(score);
            }
        }
    }
    for (i, a) in axes.iter().enumerate() {
        if a.len() == 1 {
            work[i].choices[a[0]].joint = best;
        }
    }
}
