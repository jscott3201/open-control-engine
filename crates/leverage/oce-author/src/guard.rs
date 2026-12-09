//! The declaration guard grammar. Both directions parse the same bounded grammar; only the
//! spelling of an enum member changes. Parameter *values* are never available here.

use crate::identifier::check_identifier_syntax;
use crate::model::ParameterType;
use crate::validate::members::named_type;
use oce_api::EnumerationKind;

// The expression engine also bounds the depth of the completed tree (including long flat
// and/or chains). These limits bound both that tree and parenthesized recursive descent.
const MAX_TOKENS: usize = 60;
const MAX_GROUPS: usize = 12;
const MAX_BYTES: usize = crate::MAX_WIRE_STRING_BYTES;

// An unknown name is an error. A known name whose declaration cannot yet supply a type
// still participates in grammar checks; the declaration reader owns its structural error.
type ParamLookup<'p, 'f> = dyn Fn(&str) -> Result<Option<&'p ParameterType>, &'static str> + 'f;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Spelling {
    Author,
    Cxf,
}

/// Check the expression and translate to the other spelling. A supplied lookup enforces
/// owning-scope parameter types; the importer can check canonical member paths before reading
/// parameter assignments. The author spelling uses printable ASCII. CXF token whitespace and
/// Modelica's `not` and `<>` are normalized before the guard enters either author form.
pub(crate) fn translate<'a>(
    expression: &str,
    from: Spelling,
    lookup: &ParamLookup<'a, '_>,
) -> Result<String, &'static str> {
    if expression.len() > MAX_BYTES {
        return Err("guard exceeds its byte limit");
    }
    let mut tokens = Vec::new();
    let whitespace = |c| c == ' ' || from == Spelling::Cxf && matches!(c, '\t' | '\r' | '\n');
    let mut rest = expression.trim_matches(whitespace);
    while !rest.is_empty() {
        if tokens.len() == MAX_TOKENS {
            return Err("guard has too many tokens");
        }
        let length = if rest.starts_with("!=")
            || rest.starts_with("==")
            || from == Spelling::Cxf && rest.starts_with("<>")
        {
            2
        } else if rest.starts_with(['!', '(', ')']) {
            1
        } else {
            rest.bytes()
                .take_while(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.'))
                .count()
        };
        if length == 0 {
            return Err("unexpected character in guard");
        }
        let (token, tail) = rest.split_at(length);
        tokens.push(match (from, token) {
            (Spelling::Cxf, "not") => "!",
            (Spelling::Cxf, "<>") => "!=",
            _ => token,
        });
        rest = tail.trim_start_matches(whitespace);
    }
    let mut parser = Parser {
        tokens: &tokens,
        from,
        lookup,
        output: String::new(),
    };
    parser.group(0)?.boolean()?;
    if !parser.tokens.is_empty() {
        return Err("unexpected token after guard");
    }
    if parser.output.len() > MAX_BYTES {
        return Err("expanded guard exceeds its byte limit");
    }
    Ok(parser.output)
}

struct Parser<'t, 'p> {
    tokens: &'t [&'t str],
    from: Spelling,
    lookup: &'t ParamLookup<'p, 't>,
    output: String,
}

// Parentheses preserve both spelling and operand kind: `!(have)` still negates a
// parameter, but `!(have or other)` does not. No variant contains a parameter value.
enum Operand<'p> {
    Parameter(Option<&'p ParameterType>),
    Member(&'static str),
    Condition,
}

impl Operand<'_> {
    fn boolean(&self) -> Result<(), &'static str> {
        match self {
            Self::Parameter(None | Some(ParameterType::Boolean)) | Self::Condition => Ok(()),
            _ => Err("expected a Boolean guard operand"),
        }
    }
}

impl<'t, 'p> Parser<'t, 'p> {
    fn take(&mut self) -> Result<&'t str, &'static str> {
        let (token, tail) = self
            .tokens
            .split_first()
            .ok_or("expected a guard operand")?;
        self.tokens = tail;
        Ok(token)
    }

    // Reproduce the operator order and every pair of parentheses. There is no need to
    // associate an and/or expression here: both spellings have the engine's precedence.
    fn group(&mut self, depth: usize) -> Result<Operand<'p>, &'static str> {
        if depth > MAX_GROUPS {
            return Err("guard is nested too deeply");
        }
        let mut left = self.factor(depth)?;
        while matches!(self.tokens.first(), Some(&"and" | &"or")) {
            left.boolean()?;
            let operator = self.take()?;
            self.output.push(' ');
            self.output.push_str(operator);
            self.output.push(' ');
            self.factor(depth)?.boolean()?;
            left = Operand::Condition;
        }
        Ok(left)
    }

    fn factor(&mut self, depth: usize) -> Result<Operand<'p>, &'static str> {
        let negated = self.tokens.first() == Some(&"!");
        if negated {
            self.take()?;
            self.output.push('!');
        }
        let left = self.primary(depth)?;
        if matches!(self.tokens.first(), Some(&"==" | &"!=")) {
            let operator = self.take()?;
            self.output.push_str(&format!(" {operator} "));
            let right = self.primary(depth)?;
            match (left, right) {
                (Operand::Parameter(None), Operand::Member(_)) if !negated => {}
                (Operand::Parameter(Some(ParameterType::Enum(name))), Operand::Member(class))
                    if !negated && name == class => {}
                _ => return Err("expected an enumeration parameter compared with its own member"),
            }
            return Ok(Operand::Condition);
        }
        if negated {
            if !matches!(left, Operand::Parameter(_)) {
                return Err("only a Boolean parameter can be negated");
            }
            left.boolean()?;
            return Ok(Operand::Condition);
        }
        Ok(left)
    }

    fn primary(&mut self, depth: usize) -> Result<Operand<'p>, &'static str> {
        let name = self.take()?;
        if name == "(" {
            self.output.push('(');
            let inner = self.group(depth + 1)?;
            if self.take()? != ")" {
                return Err("missing closing parenthesis in guard");
            }
            self.output.push(')');
            return Ok(inner);
        }
        if let Some((class, member)) = name.rsplit_once('.') {
            return self.member(class, member);
        }
        if matches!(name, "pi" | "eps" | "small") {
            return Err("operand reads as a named constant, not a sequence parameter");
        }
        crate::check_declared_name(name).map_err(|_| "expected a sequence parameter in guard")?;
        self.output.push_str(name);
        let ty = (self.lookup)(name)?;
        Ok(Operand::Parameter(ty))
    }

    fn member(&mut self, class: &str, member: &str) -> Result<Operand<'p>, &'static str> {
        check_identifier_syntax(member).map_err(|_| "invalid enumeration member")?;
        let short = class.rsplit('.').next().unwrap_or(class);
        let row = named_type(short)
            .filter(|row| row.kind == EnumerationKind::Enumeration)
            .ok_or("unknown guard enumeration type")?;
        let (expected, rendered) = match self.from {
            Spelling::Author => (short, row.qualified_path),
            Spelling::Cxf => (row.qualified_path, short),
        };
        if class != expected || !row.members.contains(&member) {
            return Err("unknown or incorrectly qualified guard enumeration member");
        }
        self.output.push_str(&format!("{rendered}.{member}"));
        Ok(Operand::Member(row.type_name()))
    }
}
