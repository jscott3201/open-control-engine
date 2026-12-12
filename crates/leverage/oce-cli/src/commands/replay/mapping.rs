//! Build the typed CSV declaration from the loaded boundary, never guessing from cell contents.

use oce_api::{Engine, Value, ValueType};
use oce_replay::{ColumnKind, ColumnMap, ColumnSpec, InputMap, MissingPolicy, PathIndex};

use super::Args;

pub(super) fn resolve(engine: &Engine, args: &Args) -> Result<InputMap, String> {
    let inputs = engine.input_definitions().map_err(|e| e.to_string())?;
    if inputs.len() >= args.max_columns as usize {
        return Err("the input columns and time exceed --max-columns".into());
    }
    let paths: Vec<_> = inputs.iter().map(|d| d.path.as_str()).collect();
    let index = PathIndex::new(&paths);
    let assignment = |arg: &String| {
        let (name, value) = arg
            .split_once('=')
            .filter(|(_, v)| !v.is_empty())
            .ok_or_else(|| format!("expected INPUT=VALUE, got `{arg}`"))?;
        let slot = index.resolve(name).map_err(|matches| {
            if matches.is_empty() {
                format!("unknown input `{name}`")
            } else {
                format!("ambiguous input `{name}`; use a full path")
            }
        })?;
        Ok::<_, String>((slot, value.to_owned()))
    };
    let mut names = vec![None; inputs.len()];
    for arg in &args.map {
        let (slot, name) = assignment(arg)?;
        if names[slot].replace(name).is_some() {
            return Err(format!("two mappings for `{}`", paths[slot]));
        }
    }
    let mut specs = Vec::with_capacity(inputs.len());
    let mut entries = Vec::with_capacity(inputs.len());
    for (input, name) in inputs.iter().zip(names) {
        let name =
            name.unwrap_or_else(|| input.path.rsplit('.').next().unwrap_or_default().to_owned());
        if name == args.time_column {
            return Err(format!("`{name}` cannot carry both time and an input"));
        }
        let kind = match input.value_type {
            ValueType::Real => ColumnKind::Real,
            ValueType::Integer => ColumnKind::Integer,
            ValueType::Boolean => ColumnKind::Boolean,
            ValueType::Enum(class) => ColumnKind::Enum(
                oce_api::enumeration_class_path(class)
                    .ok_or_else(|| format!("unknown enumeration for `{}`", input.path))?
                    .to_owned(),
            ),
            ValueType::String => return Err(format!("unsupported String input `{}`", input.path)),
        };
        specs.push(ColumnSpec::new(&name, kind));
        entries.push((name, input.path.clone()));
    }
    let default = policy(&args.missing, None)?;
    let mut overrides = Vec::new();
    for arg in &args.missing_for {
        let (slot, rule) = assignment(arg)?;
        overrides.push((
            paths[slot].to_owned(),
            policy(&rule, Some(inputs[slot].value_type))?,
        ));
    }
    InputMap::resolve(
        &inputs,
        &specs,
        &ColumnMap { entries },
        &default,
        &overrides,
    )
    .map_err(|e| e.to_string())
}

fn policy(rule: &str, kind: Option<ValueType>) -> Result<MissingPolicy, String> {
    let invalid = || format!("invalid missing policy `{rule}`");
    match rule {
        "refuse" => Ok(MissingPolicy::Refuse),
        "skip" => Ok(MissingPolicy::SkipFrame),
        _ => match rule.split_once(':') {
            Some(("hold", age)) => Ok(MissingPolicy::HoldLast {
                max_age: age.parse().map_err(|_| invalid())?,
            }),
            Some(("fallback", text)) => {
                let value = match kind {
                    Some(ValueType::Real) => Value::Real(text.parse().map_err(|_| invalid())?),
                    Some(ValueType::Integer) => {
                        Value::Integer(text.parse().map_err(|_| invalid())?)
                    }
                    Some(ValueType::Boolean) => {
                        Value::Boolean(text.parse().map_err(|_| invalid())?)
                    }
                    Some(ValueType::Enum(class)) => Value::Enum {
                        class,
                        ordinal: text.parse().map_err(|_| invalid())?,
                    },
                    _ => return Err(invalid()),
                };
                Ok(MissingPolicy::Fallback(value))
            }
            _ => Err(invalid()),
        },
    }
}
