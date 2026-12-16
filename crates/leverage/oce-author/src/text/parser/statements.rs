//! The declaration statements: `param`, `in` / `out` with their tags, and `block` with its
//! parameter list.
//!
//! A sequence parameter's type is `Real`, `Integer`, `Boolean` or any other word, read as an
//! enumeration type name the validator resolves (the parser stays catalog-free; issue #492). A
//! boundary's type is one of the three scalars. `@min` and `@max` take one number token, with no
//! unit suffix.

use crate::location::Location;
use crate::model::{
    Annotations, Block, Bound, Boundary, Literal, ParameterType, PortBounds, SequenceParameter,
    SignalType,
};

use super::super::ParseError;
use super::super::codes::{
    COMMENT_BEFORE_CLOSE, DUPLICATE_TAG, MALFORMED_ATOM, MALFORMED_NUMBER, MISPLACED_VALUE,
    NON_FINITE_NUMBER, STRAY_TOKEN, UNCLOSED_BRACKET, UNKNOWN_TAG, UNKNOWN_TYPE,
};
use super::super::lexer::Tok;
use super::values::{Value, non_finite_word, number};
use super::{Parser, room};

/// The boundary tags, in canonical order.
pub(in crate::text) const TAGS: &[&str] = &[
    "unit",
    "quantity",
    "displayUnit",
    "min",
    "max",
    "io",
    "origin",
    "record",
    "if",
];

impl<'a> Parser<'a> {
    /// `":" type`.
    fn signal_type(&mut self) -> Result<SignalType, ParseError> {
        self.punct(b':', "before the type")?;
        let token = self.lx.peek()?;
        let found = token.text(self.lx.src());
        let value_type = match (&token.tok, found) {
            (Tok::Word, "Real") => SignalType::Real,
            (Tok::Word, "Integer") => SignalType::Integer,
            (Tok::Word, "Boolean") => SignalType::Boolean,
            (Tok::Word, _) => {
                return Err(ParseError::new(
                    UNKNOWN_TYPE,
                    token.at,
                    format!("`{found}` is not a type; write `Real`, `Integer` or `Boolean`"),
                ));
            }
            _ => {
                return Err(ParseError::new(
                    STRAY_TOKEN,
                    token.at,
                    format!("expected a type, found {}", token.describe(self.lx.src())),
                ));
            }
        };
        self.lx.bump(&token);
        Ok(value_type)
    }

    /// `":" type` of a sequence parameter: a scalar type or an enumeration type name.
    fn parameter_type(&mut self) -> Result<ParameterType, ParseError> {
        self.punct(b':', "before the type")?;
        let token = self.lx.peek()?;
        if token.tok != Tok::Word {
            return Err(ParseError::new(
                STRAY_TOKEN,
                token.at,
                format!("expected a type, found {}", token.describe(self.lx.src())),
            ));
        }
        let value_type = ParameterType::parse(token.text(self.lx.src()));
        self.lx.bump(&token);
        Ok(value_type)
    }

    /// `param name ":" type "=" value`.
    pub(super) fn param(&mut self, keyword: Location) -> Result<(), ParseError> {
        room(self.sequence.params.len(), keyword, "sequence parameters")?;
        let annotations = self.take_pending();
        let (name, at) = self.name("a parameter name")?;
        let value_type = self.parameter_type()?;
        self.punct(b'=', "before the value")?;
        let next = self.lx.peek()?;
        if next.tok == Tok::Punct(b'[') {
            return Err(ParseError::new(
                MISPLACED_VALUE,
                next.at,
                "a sequence parameter takes one literal, not a list",
            ));
        }
        let Value::Scalar(value) = self.value(0, &mut Annotations::default())? else {
            return Err(ParseError::new(
                MISPLACED_VALUE,
                next.at,
                "a sequence parameter takes one literal, not a list",
            ));
        };
        let crate::model::ParamValue::Literal(literal) = value.value else {
            return Err(ParseError::new(
                MISPLACED_VALUE,
                value.at,
                "a sequence parameter takes a literal, not a reference to another parameter",
            ));
        };
        let mut param = SequenceParameter::new(name, value_type, literal);
        param.suffix = value.suffix;
        param.scaled_from = value.scaled_from;
        param.annotations = annotations;
        if let Some(comment) = self.end_statement()? {
            param.annotations.comments.push(comment);
        }
        self.sequence.params.push(param);
        self.spans.params.push(at);
        Ok(())
    }

    /// `("in" | "out") name ":" type { tag }`.
    pub(super) fn boundary(&mut self, keyword: Location, input: bool) -> Result<(), ParseError> {
        let len = if input {
            self.sequence.inputs.len()
        } else {
            self.sequence.outputs.len()
        };
        room(len, keyword, if input { "inputs" } else { "outputs" })?;
        let annotations = self.take_pending();
        let (name, at) = self.name("a connector name")?;
        let mut boundary = Boundary::new(name, self.signal_type()?);
        boundary.annotations = annotations;
        let mut seen: Vec<&str> = Vec::new();
        while self.lx.peek()?.tok == Tok::Punct(b'@') {
            let sigil = self.lx.next()?;
            let token = self.lx.peek()?;
            let word = token.text(self.lx.src());
            let Some(tag) = TAGS
                .iter()
                .copied()
                .find(|t| token.tok == Tok::Word && *t == word)
            else {
                return Err(ParseError::new(
                    UNKNOWN_TAG,
                    sigil.at,
                    format!("`@{word}` is not a tag; the tags are @{}", TAGS.join(", @")),
                ));
            };
            self.lx.bump(&token);
            if tag == "io" {
                let dir = if input {
                    crate::Dir::In
                } else {
                    crate::Dir::Out
                };
                let subject = self.sequence.io_subject(Some(boundary.name.as_str()));
                let argument = self.io_argument()?;
                let text =
                    argument.decode(&subject, boundary.io.is_some(), &mut self.written_io)?;
                boundary.io = Some(self.io.decode_port(&text, dir).map_err(|e| {
                    ParseError::from_io(argument.at, crate::IoFault::new(&subject, e))
                })?);
                continue;
            }
            if tag != "record" && seen.contains(&tag) {
                return Err(ParseError::new(
                    DUPLICATE_TAG,
                    sigil.at,
                    format!("`@{tag}` is written twice; only `@record` repeats"),
                ));
            }
            seen.push(tag);
            self.tag(tag, &mut boundary)?;
        }
        if let Some(comment) = self.end_statement()? {
            boundary.annotations.comments.push(comment);
        }
        if input {
            self.sequence.inputs.push(boundary);
            self.spans.inputs.push(at);
        } else {
            self.sequence.outputs.push(boundary);
            self.spans.outputs.push(at);
        }
        Ok(())
    }

    /// The number operand of `@min` / `@max`: one number token, with no unit suffix.
    fn bound(&mut self, tag: &str) -> Result<Bound, ParseError> {
        let token = self.lx.peek()?;
        let word = token.text(self.lx.src());
        if token.tok == Tok::Word && non_finite_word(word) || token.tok == Tok::Punct(b'-') {
            return Err(ParseError::new(
                if token.tok == Tok::Word {
                    NON_FINITE_NUMBER
                } else {
                    STRAY_TOKEN
                },
                token.at,
                format!("`@{tag}` takes a finite number with no space after its sign"),
            ));
        }
        if token.tok != Tok::Number {
            return Err(ParseError::new(
                STRAY_TOKEN,
                token.at,
                format!(
                    "expected a number after `@{tag}`, found {}",
                    token.describe(self.lx.src())
                ),
            ));
        }
        let bound = match number(token.text(self.lx.src()), token.at)? {
            Literal::Integer(v) => Bound::Integer(v),
            Literal::Real(v) => Bound::Real(v),
            other => {
                return Err(ParseError::new(
                    MALFORMED_NUMBER,
                    token.at,
                    format!("`@{tag}` takes a number, not {}", other.kind_name()),
                ));
            }
        };
        self.lx.bump(&token);
        let next = self.lx.peek()?;
        if !matches!(
            next.tok,
            Tok::Punct(b'@') | Tok::Newline | Tok::Comment { .. } | Tok::Eof
        ) {
            return Err(ParseError::new(
                STRAY_TOKEN,
                next.at,
                format!(
                    "a bound takes no unit suffix; expected a tag or the end of the line after `@{tag}`, found {}",
                    next.describe(self.lx.src())
                ),
            ));
        }
        Ok(bound)
    }

    pub(super) fn io_argument(&mut self) -> Result<super::IoArgument<'a>, ParseError> {
        self.punct(b'(', "after @io")?;
        let argument = self.lx.io()?;
        self.punct(b')', "after engineering settings")?;
        Ok(argument)
    }

    pub(super) fn quoted_argument(&mut self) -> Result<String, ParseError> {
        let token = self.lx.next()?;
        match token.tok {
            Tok::Str(s) => Ok(s),
            _ => Err(ParseError::new(
                STRAY_TOKEN,
                token.at,
                "expected a quoted string",
            )),
        }
    }

    fn tag(&mut self, tag: &str, boundary: &mut Boundary) -> Result<(), ParseError> {
        match tag {
            "if" => {
                boundary.guard = Some(self.guard_string()?);
                return Ok(());
            }
            "min" => {
                boundary.min = Some(self.bound(tag)?);
                return Ok(());
            }
            "max" => {
                boundary.max = Some(self.bound(tag)?);
                return Ok(());
            }
            _ => {}
        }
        match tag {
            "origin" => {
                self.punct(b'(', "after @origin")?;
                let at = self.lx.peek()?.at;
                let direction = match self.quoted_argument()?.as_str() {
                    "in" => crate::Dir::In,
                    "out" => crate::Dir::Out,
                    _ => return Err(ParseError::new(STRAY_TOKEN, at, "expected in or out")),
                };
                self.punct(b',', "before origin IRI")?;
                boundary.origin_subject = Some(crate::OriginSubject {
                    direction,
                    iri: self.quoted_argument()?,
                });
                self.punct(b')', "after origin IRI")?;
            }
            "record" => {
                if boundary.records.len() >= oce_api::semantic::MAX_SUBJECT
                    || self.records >= oce_api::semantic::MAX_RECORDS
                {
                    return Err(ParseError::from_record(
                        self.lx.peek()?.at,
                        crate::RecordFault {
                            subject: format!(
                                "{}{}.{}",
                                self.sequence.namespace(),
                                self.sequence.qualified_name(),
                                boundary.name
                            ),
                            kind: oce_api::semantic::Fault::Limit,
                            ordinal: boundary.records.len(),
                            field: "records",
                        },
                    ));
                }
                self.records += 1;
                self.punct(b'(', "after @record")?;
                let language = self.quoted_argument()?;
                self.punct(b',', "before version")?;
                let version = self.quoted_argument()?;
                self.punct(b',', "before format")?;
                let format = self.quoted_argument()?;
                self.punct(b',', "before payload")?;
                let (payload, at) = self.lx.payload()?;
                self.punct(b')', "after payload")?;
                super::super::spell::payload_limit(
                    &self.sequence,
                    boundary,
                    boundary.records.len(),
                    &payload,
                )
                .map_err(|fault| {
                    let mut error = ParseError::from_record(at, fault);
                    error.code = crate::STRING_TOO_LONG;
                    error
                })?;
                boundary.records.push(crate::SemanticRecord {
                    language,
                    version,
                    format,
                    payload,
                });
            }
            _ => {
                let Some((atom, at)) = self.lx.raw_run(b"#")? else {
                    let token = self.lx.peek()?;
                    return Err(ParseError::new(
                        STRAY_TOKEN,
                        token.at,
                        format!(
                            "expected an atom after `@{tag}`, found {}",
                            token.describe(self.lx.src())
                        ),
                    ));
                };
                if let Some(bad) = atom.bytes().position(|b| !(b'!'..=b'~').contains(&b)) {
                    return Err(ParseError::new(
                        MALFORMED_ATOM,
                        at,
                        format!(
                            "the `@{tag}` atom `{atom}` has a byte other than printable ASCII at byte {bad}"
                        ),
                    ));
                }
                match tag {
                    "unit" => boundary.unit = Some(atom),
                    "quantity" => boundary.quantity = Some(atom),
                    "displayUnit" => boundary.display_unit = Some(atom),
                    _ => return Err(ParseError::new(UNKNOWN_TAG, at, "unknown tag")),
                }
            }
        }
        Ok(())
    }

    /// `block name "=" class-path [ "(" [ assign { "," assign } ] ")" ]`.
    pub(super) fn block(&mut self, keyword: Location) -> Result<(), ParseError> {
        room(self.sequence.blocks.len(), keyword, "blocks")?;
        let annotations = self.take_pending();
        let (name, at) = self.name("a block name")?;
        self.punct(b'=', "before the class path")?;
        let (class_path, _) = self.dotted("a class path")?;
        let mut block = Block::new(name, class_path);
        block.annotations = annotations;
        self.sequence.blocks.push(block);
        self.spans.blocks.push(at);
        self.spans.assignments.push(Vec::new());
        self.spans.ports.push(Vec::new());
        let index = self.sequence.blocks.len() - 1;
        if self.lx.peek()?.tok == Tok::Punct(b'(') {
            self.assignments(index)?;
        }
        if self.lx.peek()?.tok == Tok::Punct(b'@') {
            self.lx.next()?;
            let token = self.lx.next()?;
            if self.is_word(&token, "io") {
                let subject = self
                    .sequence
                    .io_subject(Some(self.sequence.blocks[index].name.as_str()));
                return Err(ParseError::from_io(
                    token.at,
                    crate::IoFault::at(&subject, crate::IoFaultKind::Placement, "io"),
                ));
            }
            if !self.is_word(&token, "if") {
                return Err(ParseError::new(UNKNOWN_TAG, token.at, "expected `@if`"));
            }
            self.sequence.blocks[index].guard = Some(self.guard_string()?);
        }
        if let Some(comment) = self.end_statement()? {
            self.sequence.blocks[index]
                .annotations
                .comments
                .push(comment);
        }
        Ok(())
    }

    fn guard_string(&mut self) -> Result<String, ParseError> {
        let token = self.lx.next()?;
        match token.tok {
            Tok::Str(text) if !text.trim().is_empty() => Ok(text),
            _ => Err(ParseError::new(
                STRAY_TOKEN,
                token.at,
                "`@if` requires a nonblank quoted guard",
            )),
        }
    }

    /// Read a sparse override; the owner may be declared later in the document.
    pub(super) fn port(&mut self, keyword: Location) -> Result<(), ParseError> {
        room(self.port_statements.len(), keyword, "port overrides")?;
        let (path, at) = self.dotted("a block port")?;
        let Some((owner, name)) = path.split_once('.').filter(|(_, name)| !name.contains('.'))
        else {
            return Err(ParseError::new(
                STRAY_TOKEN,
                at,
                "a port override names `block.port`",
            ));
        };
        let owner = crate::Identifier::unchecked(owner);
        let mut port = PortBounds::new(crate::Identifier::unchecked(name), None, None);
        port.annotations = self.take_pending();
        while self.lx.peek()?.tok == Tok::Punct(b'@') {
            let sigil = self.lx.next()?;
            let token = self.lx.next()?;
            let tag = token.text(self.lx.src());
            let bound = match tag {
                "io" => {
                    return Err(ParseError::from_io(
                        sigil.at,
                        crate::IoFault::at(
                            &self.sequence.io_subject(Some(&path)),
                            crate::IoFaultKind::Placement,
                            "io",
                        ),
                    ));
                }
                "min" => &mut port.min,
                "max" => &mut port.max,
                _ => {
                    return Err(ParseError::new(
                        UNKNOWN_TAG,
                        sigil.at,
                        "an instance port takes only @min and @max",
                    ));
                }
            };
            if bound.is_some() {
                return Err(ParseError::new(
                    DUPLICATE_TAG,
                    sigil.at,
                    format!("duplicate `@{tag}`"),
                ));
            }
            *bound = Some(self.bound(tag)?);
        }
        if let Some(comment) = self.end_statement()? {
            port.annotations.comments.push(comment);
        }
        self.port_statements.push((owner, port, at));
        Ok(())
    }

    /// The parenthesized assignment list of block `index`, which may span lines.
    fn assignments(&mut self, index: usize) -> Result<(), ParseError> {
        let open = self.lx.next()?;
        let mut pending = Annotations::default();
        let mut pending_at: Option<Location> = None;
        let mut owner: Option<usize> = None;
        let mut expect_item = true;
        let mut items = 0usize;
        loop {
            let token = self.lx.peek()?;
            match &token.tok {
                Tok::Newline => {
                    if self.lx.line_is_empty() {
                        pending.blank_line_before = true;
                    }
                    self.lx.bump(&token);
                }
                Tok::Comment { text, eol } => {
                    let block = &mut self.sequence.blocks[index];
                    match (eol, owner) {
                        (true, Some(j)) => {
                            block.assignments[j].annotations.comments.push(text.clone())
                        }
                        (true, None) => block.annotations.comments.push(text.clone()),
                        (false, _) => {
                            pending_at.get_or_insert(token.at);
                            pending.comments.push(text.clone());
                        }
                    }
                    self.lx.bump(&token);
                }
                Tok::Punct(b')') => {
                    if expect_item && items > 0 {
                        return Err(ParseError::new(
                            STRAY_TOKEN,
                            token.at,
                            "expected an assignment after `,`, found `)`",
                        ));
                    }
                    if let Some(at) = pending_at.filter(|_| !pending.comments.is_empty()) {
                        return Err(ParseError::new(
                            COMMENT_BEFORE_CLOSE,
                            at,
                            "a comment after the last assignment precedes nothing; move it above the block or an assignment",
                        ));
                    }
                    self.lx.bump(&token);
                    return Ok(());
                }
                Tok::Eof => {
                    return Err(ParseError::new(
                        UNCLOSED_BRACKET,
                        open.at,
                        "the block's `(` is never closed",
                    ));
                }
                Tok::Punct(b',') if !expect_item => {
                    self.lx.bump(&token);
                    expect_item = true;
                }
                Tok::Word if expect_item => {
                    let annotations = std::mem::take(&mut pending);
                    pending_at = None;
                    owner = Some(self.assignment(index, annotations)?);
                    expect_item = false;
                    items += 1;
                }
                _ => {
                    let want = if expect_item {
                        "an assignment or `)`"
                    } else {
                        "`,` or `)`"
                    };
                    return Err(ParseError::new(
                        STRAY_TOKEN,
                        token.at,
                        format!("expected {want}, found {}", token.describe(self.lx.src())),
                    ));
                }
            }
        }
    }
}
