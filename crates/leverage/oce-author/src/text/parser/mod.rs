//! The recursive-descent parser (decision 1): the file production, the header, statement
//! dispatch, and the layout rules — blank lines and comments — every statement shares.
//!
//! Layout. A blank line before a statement (or before its comments) sets its
//! `blank_line_before`; comment lines on their own lines are that statement's `comments`; a comment
//! after a token on the same line (an end-of-line comment) is appended to the comments of the
//! statement on that line, so `fmt` moves it to its own line above. Comments before `sequence`
//! and between `sequence` and `derived_from` are the header's
//! ([`crate::Sequence::annotations`]); the comments after the last statement are
//! [`crate::Sequence::trailing_comments`].

mod connections;
mod statements;
mod values;

pub(in crate::text) use statements::TAGS;
pub(in crate::text) use values::template_base;

use crate::identifier::{Identifier, ProvenanceId};
use crate::location::Location;
use crate::model::{Annotations, PortBounds, Sequence};
use std::collections::BTreeMap;

use super::ParseError;
use super::codes::{
    MALFORMED_ATOM, MAX_STATEMENTS_PER_KIND, MISPLACED_STATEMENT, MISSING_DERIVED_FROM,
    MISSING_SEQUENCE, STRAY_TOKEN, TOO_MANY_STATEMENTS,
};
use super::lexer::{IoArgument, Lexer, Tok, Token};
use super::spans::SourceMap;

/// The parser state: the lexer, the model being built, the source map and the annotations
/// waiting for the next statement.
pub(crate) struct Parser<'a> {
    lx: Lexer<'a>,
    records: usize,
    io: oce_api::engineering::IoBudget,
    written_io: usize,
    sequence: Sequence,
    spans: SourceMap,
    pending: Annotations,
    port_statements: Vec<(Identifier, PortBounds, Location)>,
}

impl<'a> Parser<'a> {
    /// A parser over a pre-scanned document.
    pub(crate) fn new(text: &'a str) -> Self {
        Self {
            lx: Lexer::new(text),
            records: 0,
            io: Default::default(),
            written_io: 0,
            sequence: Sequence::new(Identifier::unchecked("")),
            spans: SourceMap::new(Location::new(1, 1)),
            pending: Annotations::default(),
            port_statements: Vec::new(),
        }
    }

    /// Parse the whole document.
    pub(crate) fn run(mut self) -> Result<(Sequence, SourceMap), ParseError> {
        let mut header = Some(self.header()?);
        loop {
            let token = self.lx.peek()?;
            match &token.tok {
                Tok::Eof => {
                    if let Some(settings) = header {
                        self.resolve_root_io(settings)?;
                    }
                    break;
                }
                Tok::Newline => {
                    if self.lx.line_is_empty() {
                        self.pending.blank_line_before = true;
                    }
                    self.lx.bump(&token);
                }
                Tok::Comment { text, .. } => {
                    self.pending.comments.push(text.clone());
                    self.lx.bump(&token);
                }
                Tok::Word if header.is_some() && self.is_word(&token, "origin_root") => {
                    self.sequence
                        .annotations
                        .comments
                        .append(&mut self.pending.comments);
                    self.pending.blank_line_before = false;
                    self.lx.bump(&token);
                    self.sequence.origin_root = Some(self.quoted_argument()?);
                    self.end_header_statement()?;
                    if let Some(settings) = header.take() {
                        self.resolve_root_io(settings)?;
                    }
                }
                Tok::Word => {
                    if let Some(settings) = header.take() {
                        self.resolve_root_io(settings)?;
                    }
                    self.statement(token)?;
                }
                _ => {
                    return Err(ParseError::new(
                        STRAY_TOKEN,
                        token.at,
                        format!(
                            "expected a statement, found {}",
                            token.describe(self.lx.src())
                        ),
                    ));
                }
            }
        }
        self.attach_ports()?;
        self.sequence.trailing_comments = std::mem::take(&mut self.pending.comments);
        Ok((self.sequence, self.spans))
    }

    fn attach_ports(&mut self) -> Result<(), ParseError> {
        if self.port_statements.is_empty() {
            return Ok(());
        }
        let mut owners = BTreeMap::new();
        for (index, block) in self.sequence.blocks.iter().enumerate() {
            owners.entry(block.name.as_str()).or_insert(index);
        }
        let mut attached = Vec::with_capacity(self.port_statements.len());
        for (owner, port, at) in self.port_statements.drain(..) {
            let index = owners.get(owner.as_str()).ok_or_else(|| {
                ParseError::new(
                    MISPLACED_STATEMENT,
                    at,
                    format!("port override names undeclared block `{owner}`"),
                )
            })?;
            attached.push((*index, port, at));
        }
        for (index, port, at) in attached {
            self.sequence.blocks[index].ports.push(port);
            self.spans.ports[index].push(at);
        }
        Ok(())
    }

    /// `sequence name` and `derived_from ( none | id )`, with the comments around them.
    fn header(&mut self) -> Result<Vec<IoArgument<'a>>, ParseError> {
        let mut root_io = Vec::new();
        let keyword = self.skip_header_layout()?;
        if !self.is_word(&keyword, "sequence") {
            return Err(ParseError::new(
                MISSING_SEQUENCE,
                keyword.at,
                format!(
                    "a document starts with `sequence <name>`, found {}",
                    keyword.describe(self.lx.src())
                ),
            ));
        }
        self.lx.bump(&keyword);
        let (name, at) = self.name("the sequence name")?;
        self.sequence.name = name;
        self.spans.sequence = at;
        while self.lx.peek()?.tok == Tok::Punct(b'@') {
            self.lx.next()?;
            let tag = self.lx.next()?;
            if self.is_word(&tag, "rootPrefix") && self.sequence.root_prefix.is_empty() {
                self.sequence.root_prefix = self.dotted("a root qualifier")?.0;
            } else if self.is_word(&tag, "io") {
                // Keep at most the first value and the first duplicate, in source order.
                let argument = self.io_argument()?;
                if root_io.len() < 2 {
                    root_io.push(argument);
                }
            } else {
                return Err(ParseError::new(
                    super::codes::UNKNOWN_TAG,
                    tag.at,
                    "expected @rootPrefix or @io",
                ));
            }
        }
        self.end_header_statement()?;

        let keyword = self.skip_header_layout()?;
        if !self.is_word(&keyword, "derived_from") {
            return Err(ParseError::new(
                MISSING_DERIVED_FROM,
                keyword.at,
                format!(
                    "`sequence` is followed by `derived_from none` or `derived_from <provenance id>` (decision 5), found {}",
                    keyword.describe(self.lx.src())
                ),
            ));
        }
        self.lx.bump(&keyword);
        let Some((id, at)) = self.lx.raw_run(&[])? else {
            let found = self.lx.peek()?;
            return Err(ParseError::new(
                STRAY_TOKEN,
                found.at,
                "expected `none` or a provenance id after `derived_from`",
            ));
        };
        if let Some(bad) = id.bytes().position(|b| !(b'!'..=b'~').contains(&b)) {
            return Err(ParseError::new(
                MALFORMED_ATOM,
                at,
                format!(
                    "the provenance id `{id}` has a byte other than printable ASCII at byte {bad}"
                ),
            ));
        }
        self.spans.derived_from = at;
        self.sequence.derived_from = (id != "none").then(|| ProvenanceId::unchecked(id));
        self.end_header_statement()?;
        Ok(root_io)
    }

    /// Both a later qualifier and the optional origin statement determine the root IRI.
    fn resolve_root_io(&mut self, pending: Vec<IoArgument<'a>>) -> Result<(), ParseError> {
        for argument in pending {
            let subject = self.sequence.io_subject(None);
            let text =
                argument.decode(&subject, self.sequence.io.is_some(), &mut self.written_io)?;
            self.sequence.io =
                Some(self.io.decode_root(&text).map_err(|e| {
                    ParseError::from_io(argument.at, crate::IoFault::new(&subject, e))
                })?);
        }
        Ok(())
    }

    /// Skip line feeds and collect comment lines into the header; return the next token.
    fn skip_header_layout(&mut self) -> Result<Token, ParseError> {
        loop {
            let token = self.lx.peek()?;
            match &token.tok {
                Tok::Newline => self.lx.bump(&token),
                Tok::Comment { text, .. } => {
                    self.sequence.annotations.comments.push(text.clone());
                    self.lx.bump(&token);
                }
                _ => return Ok(token),
            }
        }
    }

    fn end_header_statement(&mut self) -> Result<(), ParseError> {
        if let Some(comment) = self.end_statement()? {
            self.sequence.annotations.comments.push(comment);
        }
        Ok(())
    }

    /// Dispatch one statement starting with a word.
    fn statement(&mut self, keyword: Token) -> Result<(), ParseError> {
        let word = keyword.text(self.lx.src());
        match word {
            "sequence" | "derived_from" | "origin_root" => Err(ParseError::new(
                MISPLACED_STATEMENT,
                keyword.at,
                format!("`{word}` is written once, at the top of the document"),
            )),
            "param" => {
                self.lx.bump(&keyword);
                self.param(keyword.at)
            }
            "in" | "out" => {
                self.lx.bump(&keyword);
                self.boundary(keyword.at, word == "in")
            }
            "block" => {
                self.lx.bump(&keyword);
                self.block(keyword.at)
            }
            "port" => {
                self.lx.bump(&keyword);
                self.port(keyword.at)
            }
            _ => self.connection(keyword),
        }
    }

    /// The annotations collected for the statement that starts now.
    fn take_pending(&mut self) -> Annotations {
        std::mem::take(&mut self.pending)
    }

    /// After a statement: an optional end-of-line comment (returned), then a line feed or the
    /// end of the document.
    fn end_statement(&mut self) -> Result<Option<String>, ParseError> {
        let token = self.lx.peek()?;
        match &token.tok {
            Tok::Comment { text, .. } => {
                let text = text.clone();
                self.lx.bump(&token);
                // A comment runs to the end of its line, so this is the line feed or the end.
                self.lx.next()?;
                Ok(Some(text))
            }
            Tok::Newline => {
                self.lx.bump(&token);
                Ok(None)
            }
            Tok::Eof => Ok(None),
            _ => Err(ParseError::new(
                STRAY_TOKEN,
                token.at,
                format!(
                    "expected the end of the statement, found {}",
                    token.describe(self.lx.src())
                ),
            )),
        }
    }

    fn is_word(&self, token: &Token, word: &str) -> bool {
        token.tok == Tok::Word && token.text(self.lx.src()) == word
    }

    /// A name: any word, kept unchecked so the validator judges it (`invalid-name`).
    fn name(&mut self, what: &str) -> Result<(Identifier, Location), ParseError> {
        let token = self.lx.peek()?;
        if token.tok != Tok::Word {
            return Err(ParseError::new(
                STRAY_TOKEN,
                token.at,
                format!("expected {what}, found {}", token.describe(self.lx.src())),
            ));
        }
        self.lx.bump(&token);
        Ok((Identifier::unchecked(token.text(self.lx.src())), token.at))
    }

    /// Consume the punctuation `want` or refuse with `expected ...`.
    fn punct(&mut self, want: u8, what: &str) -> Result<Token, ParseError> {
        let token = self.lx.peek()?;
        if token.tok != Tok::Punct(want) {
            return Err(ParseError::new(
                STRAY_TOKEN,
                token.at,
                format!(
                    "expected `{}` {what}, found {}",
                    char::from(want),
                    token.describe(self.lx.src())
                ),
            ));
        }
        self.lx.bump(&token);
        Ok(token)
    }
}

/// Refuse one more statement of a kind already at [`MAX_STATEMENTS_PER_KIND`].
fn room(len: usize, at: Location, what: &str) -> Result<(), ParseError> {
    if len >= MAX_STATEMENTS_PER_KIND {
        return Err(ParseError::new(
            TOO_MANY_STATEMENTS,
            at,
            format!("more than {MAX_STATEMENTS_PER_KIND} {what}"),
        ));
    }
    Ok(())
}
