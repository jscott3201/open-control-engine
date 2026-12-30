//! `oce catalog --param NAME=VALUE`: the parameter table a class's ports are resolved at.
//!
//! Each pair is parsed against the class's parameters (`oce_api::class_metadata`): the name is a
//! scalar parameter or one element of an array template (`k_2` of `k_<i>`), and the value is
//! read by the parameter's type. A number is spelled as the text form spells it (issue #534): no
//! leading `+` or zero, and a digit on each side of a `.`. An enumeration value is a member name, bare (`PI`) or qualified
//! by the type (`SimpleController.PI`), resolved through the facade's enumeration table
//! (`oce_api::enumeration_by_id`, GitHub #488). Every refusal is one of the tool's error codes
//! (exit `2`).

use std::collections::BTreeSet;

use oce_api::{
    ClassMetadata, MemberValue, PARAM_COL_PLACEHOLDER, PARAM_INDEX_PLACEHOLDER,
    PARAM_ROW_PLACEHOLDER, Value as EngineValue, ValueType, enumeration_by_id, param_element_name,
};

use crate::codes;

/// Parse `NAME=VALUE` pairs against the class's parameters.
///
/// # Errors
///
/// The error code and its detail: `malformed-param`, `unknown-param`, `duplicate-param` or
/// `malformed-value`.
pub(super) fn parse_params(
    meta: &ClassMetadata,
    params: &[String],
) -> Result<Vec<(String, EngineValue)>, (&'static str, String)> {
    let mut seen = BTreeSet::new();
    let mut table = Vec::with_capacity(params.len());
    for param in params {
        let Some((name, value)) = param.split_once('=') else {
            return Err((
                codes::MALFORMED_PARAM,
                format!("`{param}` is not NAME=VALUE"),
            ));
        };
        let Some(parameter) = meta.parameters.iter().find(|p| names_element(p.name, name)) else {
            return Err((
                codes::UNKNOWN_PARAM,
                format!("`{name}` is not a parameter of {}", meta.class_path),
            ));
        };
        if !seen.insert(name.to_owned()) {
            return Err((codes::DUPLICATE_PARAM, format!("`{name}` is given twice")));
        }
        let value = parse_value(parameter.value_type, value).ok_or_else(|| {
            (
                codes::MALFORMED_VALUE,
                format!(
                    "`{value}` is not a {} value for `{name}`{}",
                    text_type_name(parameter.value_type),
                    spelling_hint(parameter.value_type, value)
                ),
            )
        })?;
        table.push((name.to_owned(), value));
    }
    Ok(table)
}

/// Whether `name` is the scalar parameter `template` or one element of the array it spells.
pub(super) fn names_element(template: &str, name: &str) -> bool {
    if template == name {
        return true;
    }
    let mut indices = Vec::new();
    let (mut rest_template, mut rest_name) = (template, name);
    loop {
        let next = [
            PARAM_INDEX_PLACEHOLDER,
            PARAM_ROW_PLACEHOLDER,
            PARAM_COL_PLACEHOLDER,
        ]
        .iter()
        .filter_map(|placeholder| {
            rest_template
                .find(placeholder)
                .map(|at| (at, placeholder.len()))
        })
        .min();
        let Some((at, len)) = next else {
            if rest_template != rest_name || indices.is_empty() {
                return false;
            }
            break;
        };
        let Some(after) = rest_name.strip_prefix(&rest_template[..at]) else {
            return false;
        };
        let digits = after.bytes().take_while(u8::is_ascii_digit).count();
        let Ok(index) = after[..digits].parse::<usize>() else {
            return false;
        };
        indices.push(index);
        rest_name = &after[digits..];
        rest_template = &rest_template[at + len..];
    }
    param_element_name(template, &indices).as_deref() == Some(name)
}

/// Whether `text` is spelled as a number of the text form:
/// `-?(0|[1-9][0-9]*)(.[0-9]+)?([eE][+-]?[0-9]+)?`. A value that `oce catalog` took and a sequence
/// refuses would mislead the author who copies it.
fn is_number(text: &str) -> bool {
    /// `text` without its leading digits; `None` where it has none.
    fn after_digits(text: &str) -> Option<&str> {
        let rest = text.trim_start_matches(|c: char| c.is_ascii_digit());
        (rest.len() < text.len()).then_some(rest)
    }
    let body = text.strip_prefix('-').unwrap_or(text);
    let Some(mut rest) = after_digits(body) else {
        return false;
    };
    if body.starts_with('0') && body.len() - rest.len() > 1 {
        return false;
    }
    if let Some(fraction) = rest.strip_prefix('.') {
        let Some(after) = after_digits(fraction) else {
            return false;
        };
        rest = after;
    }
    if let Some(exponent) = rest.strip_prefix(['e', 'E']) {
        let Some(after) = after_digits(exponent.strip_prefix(['+', '-']).unwrap_or(exponent))
        else {
            return false;
        };
        rest = after;
    }
    rest.is_empty()
}

/// What to add to the refusal of a number that only its spelling makes malformed (`+3`, `03`, `.5`).
fn spelling_hint(value_type: ValueType, text: &str) -> &'static str {
    let read = match value_type {
        ValueType::Real => text.parse::<f64>().is_ok_and(f64::is_finite),
        ValueType::Integer => text.parse::<i64>().is_ok(),
        _ => false,
    };
    if read && !is_number(text) {
        ": write it as a sequence does, with no leading `+` or zero and a digit on each side of a `.`"
    } else {
        ""
    }
}

/// A `--param` value of type `value_type`.
fn parse_value(value_type: ValueType, text: &str) -> Option<EngineValue> {
    match value_type {
        ValueType::Real | ValueType::Integer if !is_number(text) => None,
        ValueType::Real => text
            .parse::<f64>()
            .ok()
            .filter(|v| v.is_finite())
            .map(EngineValue::Real),
        ValueType::Integer => text.parse::<i64>().ok().map(EngineValue::Integer),
        ValueType::Boolean => match text {
            "true" => Some(EngineValue::Boolean(true)),
            "false" => Some(EngineValue::Boolean(false)),
            _ => None,
        },
        ValueType::String => Some(EngineValue::String(text.into())),
        ValueType::Enum(class) => {
            let row = enumeration_by_id(class)?;
            let member = match text.split_once('.') {
                Some((type_name, member)) if type_name == row.type_name() => member,
                Some(_) => return None,
                None => text,
            };
            match row.member_value(member)? {
                MemberValue::Ordinal(ordinal) => Some(EngineValue::Enum { class, ordinal }),
                MemberValue::Integer(_) => None,
            }
        }
    }
}

/// The type as the report spells it: every enumeration is `Enum`.
pub(super) fn type_name(value_type: ValueType) -> &'static str {
    match value_type {
        ValueType::Real => "Real",
        ValueType::Integer => "Integer",
        ValueType::Boolean => "Boolean",
        ValueType::String => "String",
        ValueType::Enum(_) => "Enum",
    }
}

/// The type as the text listing spells it: an enumeration by its type name (`SimpleController`).
pub(super) fn text_type_name(value_type: ValueType) -> &'static str {
    match value_type {
        ValueType::Enum(id) => enumeration_by_id(id).map_or("Enum", |row| row.type_name()),
        other => type_name(other),
    }
}

#[cfg(test)]
mod tests {
    use oce_api::class_metadata;

    use super::*;

    #[test]
    fn a_name_matches_a_scalar_or_an_element_of_its_array_template() {
        assert!(names_element("nin", "nin"));
        assert!(!names_element("nin", "nin1"));
        assert!(names_element("k_<i>", "k_1"));
        assert!(names_element("k_<i>", "k_12"));
        assert!(!names_element("k_<i>", "k_0"));
        assert!(!names_element("k_<i>", "k_"));
        assert!(!names_element("k_<i>", "k_01"));
        assert!(!names_element("k_<i>", "k_1x"));
        assert!(!names_element("k_<i>", "k"));
        assert!(names_element("K_<row>_<col>", "K_2_1"));
        assert!(!names_element("K_<row>_<col>", "K_2"));
        assert!(!names_element("K_<row>_<col>", "K_2_1_1"));
        assert!(!names_element("K_<row>_<col>", "k_2_1"));
    }

    /// `Value` has no `PartialEq`; its `Debug` spelling is exact for these cases.
    fn parsed(value_type: ValueType, text: &str) -> String {
        format!("{:?}", parse_value(value_type, text))
    }

    fn some(value: EngineValue) -> String {
        format!("{:?}", Some(value))
    }

    #[test]
    fn values_parse_by_the_parameter_type() {
        assert_eq!(parsed(ValueType::Real, "1"), some(EngineValue::Real(1.0)));
        assert_eq!(
            parsed(ValueType::Real, "-0.5e1"),
            some(EngineValue::Real(-5.0))
        );
        for refused in ["NaN", "inf", "-infinity", "1e999", "", "one"] {
            assert_eq!(parsed(ValueType::Real, refused), "None", "{refused}");
        }
        assert_eq!(
            parsed(ValueType::Integer, "-3"),
            some(EngineValue::Integer(-3))
        );
        assert_eq!(parsed(ValueType::Integer, "1.0"), "None");
        assert_eq!(parsed(ValueType::Integer, "9223372036854775808"), "None");
        assert_eq!(
            parsed(ValueType::Boolean, "true"),
            some(EngineValue::Boolean(true))
        );
        assert_eq!(parsed(ValueType::Boolean, "True"), "None");
        assert_eq!(
            parsed(ValueType::String, "a b"),
            some(EngineValue::String("a b".into()))
        );
    }

    /// The author's other place for the same number is a sequence: what one takes the other takes.
    #[test]
    fn a_number_is_accepted_exactly_when_the_text_form_reads_it() {
        let bodies = [
            "0", "3", "10", "007", "00", "1.0", "1.", ".5", "0.5", "00.5", "1.5e3", "1e3", "1E+3",
            "1e-3", "1e", "1e+", "1.e3", "e3", "1.5.2", "1_000", "0x10", "1e999", "nan", "inf",
            "infinity", "NaN", "3 ", " 3", "3s", "٣", "", ".", "1,5",
        ];
        let (mut taken, mut refused) = (0, 0);
        for body in bodies {
            for sign in ["", "-", "+", "--", "-+"] {
                let text = format!("{sign}{body}");
                for value_type in [ValueType::Real, ValueType::Integer] {
                    let written = format!(
                        "sequence s\nderived_from none\nparam p : {} = {text}\n",
                        type_name(value_type)
                    );
                    // A space around the number is the text form's layout, never the number's.
                    let reads = text.trim() == text
                        && oce_author::parse_text(&written).is_ok_and(|model| {
                            matches!(
                                (&model.params[0].value, value_type),
                                (oce_author::Literal::Integer(_), _)
                                    | (oce_author::Literal::Real(_), ValueType::Real)
                            )
                        });
                    let accepted = parse_value(value_type, &text).is_some();
                    assert_eq!(accepted, reads, "{value_type:?} {text:?}");
                    if accepted { taken += 1 } else { refused += 1 }
                }
            }
        }
        assert!(taken >= 20 && refused >= 200, "{taken} {refused}");
    }

    #[test]
    fn a_refusal_names_the_spelling_only_when_nothing_else_is_wrong() {
        for (value_type, text) in [
            (ValueType::Integer, "+3"),
            (ValueType::Integer, "003"),
            (ValueType::Real, ".5"),
            (ValueType::Real, "1."),
            (ValueType::Real, "-01.5"),
        ] {
            assert_ne!(spelling_hint(value_type, text), "", "{text}");
        }
        for (value_type, text) in [
            (ValueType::Integer, "three"),
            (ValueType::Integer, "1.0"),
            (ValueType::Integer, "+9223372036854775808"),
            (ValueType::Real, "inf"),
            (ValueType::Real, "+1e999"),
            (ValueType::Boolean, "+1"),
            (ValueType::String, "+1"),
        ] {
            assert_eq!(spelling_hint(value_type, text), "", "{text}");
        }
    }

    #[test]
    fn an_enumeration_value_is_a_member_name_of_its_own_type() {
        let mut checked = 0;
        for row in oce_api::enumeration_types() {
            let Some(class) = row.id else {
                panic!("{} is an enumeration without an id", row.class_path);
            };
            let value_type = ValueType::Enum(class);
            for (index, member) in row.members.iter().enumerate() {
                let ordinal = u32::try_from(index + 1).unwrap_or(u32::MAX);
                let expected = some(EngineValue::Enum { class, ordinal });
                assert_eq!(parsed(value_type, member), expected, "{member}");
                let qualified = format!("{}.{member}", row.type_name());
                assert_eq!(parsed(value_type, &qualified), expected, "{qualified}");
                assert_eq!(parsed(value_type, &format!("Other.{member}")), "None");
                checked += 1;
            }
            assert_eq!(parsed(value_type, "1"), "None", "ordinals are not names");
            assert_eq!(parsed(value_type, "NoSuchMember"), "None");
            assert_eq!(text_type_name(value_type), row.type_name());
            assert_eq!(type_name(value_type), "Enum");
        }
        assert!(checked > 0);
    }

    #[test]
    fn every_class_parameter_name_matches_itself_or_its_first_element() {
        for meta in class_metadata() {
            for parameter in &meta.parameters {
                let first = [vec![1], vec![1, 1]]
                    .iter()
                    .find_map(|indices| param_element_name(parameter.name, indices))
                    .unwrap_or_else(|| parameter.name.to_owned());
                assert!(
                    names_element(parameter.name, &first),
                    "{}.{}",
                    meta.class_path,
                    parameter.name
                );
            }
        }
    }
}
