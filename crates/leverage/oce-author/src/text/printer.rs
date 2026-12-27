//! The canonical printer (authoring note, "Canonical printer"; decisions 6 and 12).
//!
//! Section order is the `file` production's: header comments, `sequence`, `derived_from`,
//! then parameters, inputs, outputs, blocks and connections, authored order kept inside each
//! section.
//! One space around `=`, `->` and `:`. Reals in Rust's shortest round-trip spelling (`{:?}`),
//! Integers bare, suffixes after one space, a number with a scaled suffix as written (`1 h`, not
//! its base value). A statement's blank line and comments are printed above it, the blank line
//! first. A block prints on one line when it has at most two assignments,
//! none annotated, and the line fits in [`MAX_ONE_LINE_COLUMNS`]; otherwise one assignment per line,
//! indented by two spaces. The trailing comments follow one blank line. The output ends with one
//! line feed.
//!
//! Arrays. The model holds an array as one assignment per element (decision 15), so the printer
//! regroups a run into `[..]` through the catalog, but only when the run is exactly what the block
//! assigns of that array: every element of the template in the block, consecutive, starting at
//! index 1, in row-major order, at least two elements, a matrix a whole rectangle, and no comment or
//! blank line before any element but the first. Anything else (a lone first element, a gap,
//! another order, an element elsewhere in the block, an annotated element, an unknown class)
//! prints one assignment per element under its flattened name. A regrouped array that does not fit
//! in [`MAX_ONE_LINE_COLUMNS`] at its indent prints one element or row per line, and a row that
//! does not fit one cell per line, so formatting never produces a line past the bound.
//!
//! Before printing, [`super::spell::check`] refuses a model the text cannot spell, so what this
//! module writes always parses back to the model it was given (up to the comment normalizations).

use crate::model::{
    Annotations, Assignment, Block, Bound, Boundary, Literal, ParamValue, Sequence,
};
use crate::validate::Anchor;
use crate::validate::catalog::{is_template, lookup_class, lookup_parameter, match_template};

use super::codes::{
    INPUT_TOO_LARGE, LINE_TOO_LONG, MAX_LINE_BYTES, MAX_TEXT_BYTES, MAX_TEXT_LINES, TOO_MANY_LINES,
};
use super::parser::{TAGS, template_base};
use super::spell::PrintError;

/// The widest one-line block, in columns (characters).
pub const MAX_ONE_LINE_COLUMNS: usize = 100;

/// Keep the source anchor until the caller chooses a model or text diagnostic.
pub(super) struct TargetLimit {
    pub(super) io: Option<Box<crate::IoFault>>,
    pub(super) code: &'static str,
    pub(super) anchor: Anchor,
    subject: String,
    pub(super) detail: String,
}

impl TargetLimit {
    fn engineering(anchor: Anchor, fault: crate::IoFault) -> Self {
        Self {
            anchor,
            code: crate::IO_SETTINGS,
            subject: fault.subject.clone(),
            detail: fault.to_string(),
            io: Some(Box::new(fault)),
        }
    }
}

impl From<TargetLimit> for PrintError {
    fn from(limit: TargetLimit) -> Self {
        if let Some(fault) = limit.io {
            return Self::Io { source: *fault };
        }
        Self::Unspellable {
            subject: limit.subject,
            detail: limit.detail,
        }
    }
}

/// Print a sequence canonically, refusing a statement whose
/// printed line would exceed [`MAX_LINE_BYTES`] and a document that would exceed
/// [`MAX_TEXT_BYTES`] or [`MAX_TEXT_LINES`]: what this returns, `parse_text` always reads.
pub(super) fn print(sequence: &Sequence) -> Result<String, TargetLimit> {
    let mut out = String::new();
    let mut start = 0;
    comments(&mut out, &sequence.annotations.comments, "");
    out.push_str(&format!("sequence {}", sequence.name));
    if !sequence.root_prefix.is_empty() {
        out.push_str(" @rootPrefix ");
        out.push_str(&sequence.root_prefix);
    }
    let mut budget = oce_api::engineering::IoBudget::default();
    // Text also escapes directional controls in the device label. Charge that exact
    // spelling, which can be longer than the codec's normal outer JSON spelling.
    let mut written = 0;
    if let Some(json) = sequence
        .root_json(&mut budget)
        .map_err(|e| TargetLimit::engineering(Anchor::Sequence, e))?
    {
        let argument = quoted(&json);
        written = argument.len() - 2;
        out.push_str(&format!(" @io({argument})"));
    }
    out.push('\n');
    match &sequence.derived_from {
        Some(id) => out.push_str(&format!("derived_from {id}\n")),
        None => out.push_str("derived_from none\n"),
    }
    if let Some(root) = &sequence.origin_root {
        out.push_str(&format!("origin_root {}\n", quoted(root)));
    }
    fits(&out, &mut start, "sequence", Anchor::Sequence)?;
    for (i, param) in sequence.params.iter().enumerate() {
        annotations(&mut out, &param.annotations, "");
        out.push_str(&format!(
            "param {} : {} = {}\n",
            param.name,
            param.value_type.as_str(),
            with_suffix(
                &literal(param.scaled_from.as_ref().unwrap_or(&param.value)),
                param.suffix.as_deref()
            )
        ));
        fits(&out, &mut start, param.name.as_str(), Anchor::Param(i))?;
    }
    for (keyword, list) in [("in", &sequence.inputs), ("out", &sequence.outputs)] {
        for (i, b) in list.iter().enumerate() {
            let anchor = if keyword == "in" {
                Anchor::Input(i)
            } else {
                Anchor::Output(i)
            };
            let dir = if keyword == "in" {
                crate::Dir::In
            } else {
                crate::Dir::Out
            };
            let io = b.io_json(dir, &mut budget).map_err(|e| {
                TargetLimit::engineering(
                    anchor,
                    crate::IoFault::new(&sequence.io_subject(Some(b.name.as_str())), e),
                )
            })?;
            let argument = io.as_deref().map(quoted);
            if let Some(text) = &argument {
                written += text.len() - 2;
                if written > oce_api::engineering::MAX_TOTAL {
                    return Err(TargetLimit::engineering(
                        anchor,
                        crate::IoFault::at(
                            &sequence.io_subject(Some(b.name.as_str())),
                            crate::IoFaultKind::Limit,
                            "bytes",
                        ),
                    ));
                }
            }
            boundary(&mut out, keyword, b, argument.as_deref());
            fits(&out, &mut start, b.name.as_str(), anchor)?;
        }
    }
    for (i, block) in sequence.blocks.iter().enumerate() {
        print_block(&mut out, block);
        fits(
            &out,
            &mut start,
            block.name.as_str(),
            Anchor::Block(i, None),
        )?;
        for (j, port) in block.ports.iter().enumerate() {
            annotations(&mut out, &port.annotations, "");
            let subject = format!("{}.{}", block.name, port.name);
            out.push_str(&format!("port {subject}"));
            for (tag, value) in [("min", port.min), ("max", port.max)] {
                if let Some(value) = value {
                    out.push_str(&format!(" @{tag} {}", bound(value)));
                }
            }
            out.push('\n');
            fits(&out, &mut start, &subject, Anchor::Port(i, j))?;
        }
    }
    for (i, connection) in sequence.connections.iter().enumerate() {
        annotations(&mut out, &connection.annotations, "");
        out.push_str(&connection.spelling());
        out.push('\n');
        fits(
            &out,
            &mut start,
            &format!("connection[{i}]"),
            Anchor::Connection(i),
        )?;
    }
    if !sequence.trailing_comments.is_empty() {
        out.push('\n');
        comments(&mut out, &sequence.trailing_comments, "");
        fits(&out, &mut start, "sequence", Anchor::Sequence)?;
    }
    let lines = out.bytes().filter(|&b| b == b'\n').count();
    if out.len() > MAX_TEXT_BYTES || lines > MAX_TEXT_LINES {
        return Err(TargetLimit {
            io: None,
            code: if out.len() > MAX_TEXT_BYTES {
                INPUT_TOO_LARGE
            } else {
                TOO_MANY_LINES
            },
            anchor: Anchor::Sequence,
            subject: "sequence".to_owned(),
            detail: format!(
                "the printed document is {} bytes and {lines} lines; the text form reads at most {MAX_TEXT_BYTES} bytes and {MAX_TEXT_LINES} lines",
                out.len()
            ),
        });
    }
    Ok(out)
}

/// Refuse the statement printed since `start` (its comments included) if any of its lines exceeds
/// [`MAX_LINE_BYTES`]; then move `start` past it.
fn fits(out: &str, start: &mut usize, subject: &str, anchor: Anchor) -> Result<(), TargetLimit> {
    let chunk = out.get(*start..).unwrap_or("");
    *start = out.len();
    match chunk.split('\n').map(str::len).max() {
        Some(longest) if longest > MAX_LINE_BYTES => Err(TargetLimit {
            io: None,
            code: LINE_TOO_LONG,
            anchor,
            subject: subject.to_owned(),
            detail: format!(
                "printed statement exceeds {MAX_LINE_BYTES} bytes (a {longest}-byte line)"
            ),
        }),
        _ => Ok(()),
    }
}

/// Comment lines, each split at its line feeds and without trailing spaces (the two comment
/// normalizations; the parser stores comments the same way).
fn comments(out: &mut String, lines: &[String], indent: &str) {
    for line in lines.iter().flat_map(|line| line.split('\n')) {
        out.push_str(indent);
        out.push('#');
        out.push_str(line.trim_end_matches(' '));
        out.push('\n');
    }
}

fn annotations(out: &mut String, annotations: &Annotations, indent: &str) {
    if annotations.blank_line_before {
        out.push('\n');
    }
    comments(out, &annotations.comments, indent);
}

fn is_plain(annotations: &Annotations) -> bool {
    annotations.comments.is_empty() && !annotations.blank_line_before
}

/// A string literal: quoted, with `"`, `\` and line feed escaped.
pub(super) fn quoted(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    out.push('"');
    for ch in text.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            c if c.is_control() || super::is_bidi_control(c) => {
                out.push_str(&format!("\\u{:04x}", c as u32))
            }
            _ => out.push(ch),
        }
    }
    out.push('"');
    out
}

fn literal(value: &Literal) -> String {
    match value {
        Literal::Integer(v) => v.to_string(),
        Literal::Real(v) => format!("{v:?}"),
        Literal::Boolean(v) => v.to_string(),
        Literal::Text(text) => quoted(text),
        Literal::Member(member) => member.spelling(),
    }
}

fn bound(value: Bound) -> String {
    match value {
        Bound::Integer(v) => v.to_string(),
        Bound::Real(v) => format!("{v:?}"),
    }
}

fn with_suffix(value: &str, suffix: Option<&str>) -> String {
    match suffix {
        Some(suffix) => format!("{value} {suffix}"),
        None => value.to_owned(),
    }
}

/// One assignment's value as written: the number before a scaled suffix (`1 h`), not the
/// base-unit value the model carries for it.
fn element(assignment: &Assignment) -> String {
    let value = match (&assignment.scaled_from, &assignment.value) {
        (Some(written), _) => literal(written),
        (None, ParamValue::Literal(lit)) => literal(lit),
        (None, ParamValue::Ref(name)) => name.as_str().to_owned(),
    };
    with_suffix(&value, assignment.suffix.as_deref())
}

fn boundary(out: &mut String, keyword: &str, b: &Boundary, io: Option<&str>) {
    annotations(out, &b.annotations, "");

    let mut line = format!("{keyword} {} : {}", b.name, b.value_type.as_str());
    for tag in TAGS {
        let atoms: Vec<String> = match *tag {
            "unit" => b.unit.iter().cloned().collect(),
            "quantity" => b.quantity.iter().cloned().collect(),
            "displayUnit" => b.display_unit.iter().cloned().collect(),
            "min" => b.min.iter().map(|v| bound(*v)).collect(),
            "max" => b.max.iter().map(|v| bound(*v)).collect(),
            "if" => b.guard.iter().map(|t| quoted(t)).collect(),
            "io" => {
                if let Some(argument) = io {
                    line.push_str(&format!(" @io({argument})"));
                }
                Vec::new()
            }
            "origin" => {
                if let Some(o) = &b.origin_subject {
                    line.push_str(&format!(
                        " @origin({},{})",
                        quoted(o.side()),
                        quoted(&o.iri)
                    ));
                }
                Vec::new()
            }
            "record" => {
                for r in &b.records {
                    line.push_str(&format!(
                        " @record({},{},{},{})",
                        quoted(&r.language),
                        quoted(&r.version),
                        quoted(&r.format),
                        quoted(&r.payload)
                    ));
                }
                Vec::new()
            }
            _ => Vec::new(),
        };
        for atom in atoms {
            line.push_str(&format!(" @{tag} {atom}"));
        }
    }
    out.push_str(&line);
    out.push('\n');
}

/// One printed item of a block's list: the annotations above it and `name = value`.
struct Item<'a> {
    annotations: &'a Annotations,
    text: String,
}

fn print_block(out: &mut String, block: &Block) {
    annotations(out, &block.annotations, "");
    let head = format!("block {} = {}", block.name, block.class_path);
    let guard = block
        .guard
        .as_ref()
        .map(|g| format!(" @if {}", quoted(g)))
        .unwrap_or_default();
    let items = items(block);
    if items.is_empty() {
        out.push_str(&head);
        out.push_str(&guard);
        out.push('\n');
        return;
    }
    if items.len() <= 2
        && items
            .iter()
            .all(|item| is_plain(item.annotations) && !item.text.contains('\n'))
    {
        let texts: Vec<&str> = items.iter().map(|item| item.text.as_str()).collect();
        let line = format!("{head}({}){guard}", texts.join(", "));
        if line.chars().count() <= MAX_ONE_LINE_COLUMNS {
            out.push_str(&line);
            out.push('\n');
            return;
        }
    }
    out.push_str(&head);
    out.push_str("(\n");
    let last = items.len() - 1;
    for (i, item) in items.iter().enumerate() {
        annotations(out, item.annotations, "  ");
        out.push_str("  ");
        out.push_str(&item.text);
        if i != last {
            out.push(',');
        }
        out.push('\n');
    }
    out.push(')');
    out.push_str(&guard);
    out.push('\n');
}

fn items(block: &Block) -> Vec<Item<'_>> {
    let list = &block.assignments;
    let mut items = Vec::with_capacity(list.len());
    let mut j = 0;
    while j < list.len() {
        if let Some((len, base, parts)) = array_run(block, j) {
            items.push(Item {
                annotations: &list[j].annotations,
                text: list_text(base, &parts),
            });
            j += len;
        } else {
            items.push(Item {
                annotations: &list[j].annotations,
                text: format!("{} = {}", list[j].name, element(&list[j])),
            });
            j += 1;
        }
    }
    items
}

/// The rendering of one regrouped array: the element texts of a vector, or the rows of cells of
/// a matrix.
enum Parts {
    Vector(Vec<String>),
    Matrix(Vec<Vec<String>>),
}

/// Whether `text` fits on a line of [`MAX_ONE_LINE_COLUMNS`] at `indent` spaces.
fn fits_line(text: &str, indent: usize) -> bool {
    text.chars().count() + indent <= MAX_ONE_LINE_COLUMNS
}

/// `base = [..]` on one line when it fits at its two-space indent; otherwise one vector element,
/// or one matrix row, per line at four spaces, a row that does not fit at four spaces itself
/// breaking into one cell per line at six. No line of a regrouped array is longer than its widest
/// cell plus that indent, so formatting never pushes an array past the line bound.
fn list_text(base: &str, parts: &Parts) -> String {
    let row = |cells: &[String]| format!("[{}]", cells.join(", "));
    let flat: Vec<String> = match parts {
        Parts::Vector(cells) => cells.clone(),
        Parts::Matrix(rows) => rows.iter().map(|cells| row(cells)).collect(),
    };
    let one = format!("{base} = [{}]", flat.join(", "));
    if fits_line(&one, 3) {
        return one;
    }
    let lines: Vec<String> = match parts {
        Parts::Vector(cells) => cells.clone(),
        Parts::Matrix(rows) => rows
            .iter()
            .map(|cells| {
                let one = row(cells);
                if fits_line(&one, 5) {
                    one
                } else {
                    format!("[\n      {}\n    ]", cells.join(",\n      "))
                }
            })
            .collect(),
    };
    format!("{base} = [\n    {}\n  ]", lines.join(",\n    "))
}

/// The array run starting at assignment `j` of `block`, if any: how many assignments it covers,
/// the array's base name and its parts. A run regroups only when it is every element of its
/// template the block assigns, starting at index 1, consecutive, in row-major order, at least two
/// elements, a matrix a whole rectangle, and no element after the first annotated (see the module
/// documentation).
fn array_run(block: &Block, j: usize) -> Option<(usize, &'static str, Parts)> {
    let list = &block.assignments;
    let class = lookup_class(&block.class_path)?;
    let parameter = lookup_parameter(class.metadata, list[j].name.as_str())?;
    if !is_template(parameter.name) {
        return None;
    }
    let template = parameter.name;
    let start = match_template(template, list[j].name.as_str())?;
    if start.iter().any(|&i| i != 1) {
        return None;
    }
    // Every element of this template the block assigns, wherever it stands.
    let total = list
        .iter()
        .filter(|a| {
            lookup_parameter(class.metadata, a.name.as_str()).is_some_and(|p| p.name == template)
        })
        .count();
    // Whether assignment `at` is element `indices` and carries no annotations (the first may).
    let fits = |at: usize, indices: &[usize]| -> bool {
        list.get(at).is_some_and(|a| {
            (at == j || is_plain(&a.annotations))
                && oce_api::param_element_name(template, indices).as_deref()
                    == Some(a.name.as_str())
        })
    };
    let base = template_base(template);
    match start.len() {
        1 => {
            let len = (0..).take_while(|&k| fits(j + k, &[k + 1])).count();
            if len < 2 || len != total {
                return None;
            }
            let cells = list[j..j + len].iter().map(element).collect();
            Some((len, base, Parts::Vector(cells)))
        }
        2 => {
            let cols = (0..).take_while(|&c| fits(j + c, &[1, c + 1])).count();
            if cols == 0 {
                return None;
            }
            let mut rows = 1;
            while (0..cols).all(|c| fits(j + rows * cols + c, &[rows + 1, c + 1])) {
                rows += 1;
            }
            let len = rows * cols;
            if len < 2 || len != total {
                return None;
            }
            let cells = (0..rows)
                .map(|r| {
                    list[j + r * cols..j + (r + 1) * cols]
                        .iter()
                        .map(element)
                        .collect()
                })
                .collect();
            Some((len, base, Parts::Matrix(cells)))
        }
        _ => None,
    }
}
