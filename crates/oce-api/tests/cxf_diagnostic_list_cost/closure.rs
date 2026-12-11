//! Real document prefixes for the independent diagnostic lists built by parsing,
//! property normalization, slot expansion, reference checks and resolution.

use super::{BUDGET, DiagCode, MODEL, Route, bytes, closing, fan_in, list, refused, text};

const OWNER: &str = "urn:sample:owner";
const FILLER: &str = "urn:filler:";

#[derive(Clone, Copy)]
pub(crate) enum Prefix {
    Repeated,
    Property,
    Slot,
    Reference,
    Guard,
}

impl Prefix {
    /// The long owner is written once per node. Its DELs display as `\u{007F}`,
    /// so relatively few entries put real listed text close to 8 MiB.
    fn nodes(self, count: usize) -> String {
        let owner = format!("{FILLER}{}", "\x7f".repeat(490));
        let members = match self {
            Self::Repeated => list(count, |i| format!(r#""k{i:05}":0,"k{i:05}":1"#)),
            Self::Property => list(count, |i| format!(r#""k\u200b{i:05}":0"#)),
            Self::Slot | Self::Reference => {
                let reference = match self {
                    Self::Slot => r#"{"@id":"r"}"#,
                    _ => r#"{"@id":"urn:r","x":0}"#,
                };
                format!(r#""S231:hasInput":[{}]"#, list(count, |_| reference.into()))
            }
            Self::Guard => {
                // Several guards keep each expression inside its independent parser limit.
                let mut nodes = Vec::new();
                for start in (0..count).step_by(1024) {
                    let id = format!("{owner}{start:05}");
                    let guard = vec!["g"; (count - start).min(1024)].join(" and ");
                    nodes.push(format!(
                        r#"{{"@id":"urn:parent:{start}","S231:hasInput":{{"@id":"{id}"}}}},{{"@id":"{id}","S231:isConditionalComponent":true,"S231:conditionalExpression":"{guard}"}}"#
                    ));
                }
                return nodes.join(",");
            }
        };
        format!(r#"{{"@id":"{owner}",{members}}}"#)
    }

    /// Calibrate one fixed-width prefix finding independently of the route being
    /// tested. Leave room for at least 2 KiB of the route itself, but less than
    /// 2 KiB plus another prefix finding. Both measured documents use this prefix.
    fn almost_full(self) -> (String, usize) {
        let (_, sample) = refused(&prepend(MODEL.as_bytes(), &self.nodes(1)));
        let filler: Vec<_> = sample.into_iter().filter(is_filler).collect();
        assert_eq!(filler.len(), 1);
        let count = (BUDGET - 2_048) / text(&filler);
        (self.nodes(count), count)
    }
}

fn is_filler(d: &oce_diag::Diagnostic) -> bool {
    d.subject.as_deref().is_some_and(|s| s.starts_with(FILLER))
}

fn prepend(document: &[u8], nodes: &str) -> Vec<u8> {
    let document = std::str::from_utf8(document).expect("fixture is UTF-8");
    const GRAPH: &str = "\"@graph\": [";
    let (before, after) = document.split_once(GRAPH).expect("graph array");
    format!("{before}{GRAPH}{nodes},{after}").into_bytes()
}

pub(super) fn assert_closed_route(route: &Route, further_bytes: u64, further_allocations: u64) {
    let (prefix, prefix_count) = route.prefix.almost_full();
    let load = |items| {
        let document = prepend(&(route.document)(OWNER, items), &prefix);
        let (cost, diagnostics) = refused(&document);
        let (last, listed) = diagnostics.split_last().expect("the route refused");
        let own = listed
            .iter()
            .filter(|d| {
                d.code == route.code
                    && (d.message.contains(OWNER)
                        || d.subject.as_deref().is_some_and(|s| s.contains(OWNER)))
            })
            .count();
        let name = route.name;
        assert_eq!(
            listed.iter().filter(|d| is_filler(d)).count(),
            prefix_count,
            "{name}"
        );
        // A short owner admits all non-finite parameter listings under the instance-path budget.
        let unlisted = items.checked_sub(own).expect("no more findings than items");
        assert!(own > 0 && unlisted > 0, "{name}: listed {own} of {items}");
        assert_eq!(
            last.code,
            DiagCode::ResourceLimitExceeded,
            "{name}: {last:?}"
        );
        let count: usize = last
            .message
            .split_whitespace()
            .next()
            .and_then(|n| n.parse().ok())
            .expect("closing count");
        assert!(
            (unlisted..=unlisted + 8).contains(&count),
            "{name}: {unlisted} unlisted; {last:?}"
        );
        assert!(
            last.message.starts_with(&format!(
                "{count} more diagnostic(s) are not listed, the first of them `{}` on `",
                route.code
            )),
            "{name}: {last:?}"
        );
        assert!(last.message.len() <= 256, "{name}: {last:?}");
        assert_eq!(last.subject, None, "{name}");
        assert!(text(listed) <= BUDGET, "{name}");
        assert!(
            cost.bytes_max <= bytes(BUDGET) + 48 * bytes(document.len()),
            "{name}"
        );
        cost
    };
    let (small, large) = (load(200), load(500));
    let added_bytes = large.bytes_total - small.bytes_total;
    let added_allocations = large.count_total - small.count_total;
    // Parsing the additional guard operands takes just over six allocations per
    // operand. Constructing a diagnostic after closure would add at least two.
    let further_allocations = if route.code == DiagCode::ConditionalGuardUnknownParameter {
        7
    } else {
        further_allocations
    };
    assert!(
        added_bytes <= 300 * further_bytes,
        "{}: {added_bytes} more bytes",
        route.name
    );
    assert!(
        added_allocations <= 300 * further_allocations,
        "{}: {added_allocations} more allocations",
        route.name
    );
}

pub(super) fn assert_closed_pass_through() {
    let (prefix, prefix_count) = Prefix::Guard.almost_full();
    let pairs = 512;
    let (cost, findings) = refused(&prepend(&fan_in(OWNER, pairs, true), &prefix));
    let (last, listed) = findings.split_last().expect("pass-through findings");
    assert_eq!(listed.iter().filter(|d| is_filler(d)).count(), prefix_count);
    let own = listed
        .iter()
        .filter(|d| d.subject.as_deref() == Some(OWNER))
        .count();
    assert!(own > 0);
    let unlisted = 6 * pairs + 1 - own;
    assert!(unlisted > 0 && text(listed) <= BUDGET);
    assert_eq!(
        last,
        &closing(unlisted, &format!("`malformed-document` on `{OWNER}`"))
    );
    assert!(last.message.len() <= 256);
    let (baseline, _) = refused(&prepend(&fan_in(OWNER, pairs, false), &prefix));
    assert!(cost.bytes_total.saturating_sub(baseline.bytes_total) <= 3 * bytes(BUDGET));
}
