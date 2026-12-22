use rikka_tool::Schema;
use serde_json::Value;

use crate::{Fields, Op, Parsed};

const MOST_STEPS: usize = 256;
const MOST_REFUSALS: usize = 8;
const LONGEST_NAME: usize = 80;
const OP: &str = "op";

/// The schema of a step list: one closed variant per operation.
#[must_use]
pub fn schema(ops: &[Op]) -> Schema {
    Schema::array(Schema::any_of(ops.iter().map(|op| {
        let named = match op.about() {
            "" => Schema::object(),
            about => Schema::object().describe(about),
        }
        .param(OP, Schema::string().enumerate([op.name()]));
        op.fields()
            .fold(named, |variant, field| field.declared(variant))
            .closed()
    })))
}

/// Reads every step through `read`, refusing the whole list with all that is
/// wrong in it.
pub fn steps<T>(
    value: Value,
    ops: &'static [Op],
    read: impl Fn(&mut Fields) -> Parsed<T>,
) -> Parsed<Vec<T>> {
    let Value::Array(values) = value else {
        return Err("`steps` takes a list of steps".to_owned());
    };
    match values.len() {
        0 => return Err("`steps` is empty".to_owned()),
        count if count > MOST_STEPS => {
            return Err(format!(
                "{count} steps were given; at most {MOST_STEPS} fit one call"
            ));
        }
        _ => {}
    }
    let mut parsed = Vec::with_capacity(values.len());
    let mut refusals = Vec::new();
    for (index, value) in values.into_iter().enumerate() {
        let op = value.get(OP).and_then(Value::as_str).map(str::to_owned);
        let step = Fields::of_step(value, ops).and_then(|mut fields| {
            let step = read(&mut fields)?;
            fields.finish()?;
            Ok(step)
        });
        match step {
            Ok(step) => parsed.push(step),
            Err(reason) => refusals.push(match op {
                Some(op) => format!("step {} ({op}): {reason}", index + 1),
                None => format!("step {}: {reason}", index + 1),
            }),
        }
    }
    if refusals.is_empty() {
        return Ok(parsed);
    }
    let more = refusals.len().saturating_sub(MOST_REFUSALS);
    refusals.truncate(MOST_REFUSALS);
    if more > 0 {
        refusals.push(format!("and {more} more"));
    }
    Err(refusals.join("\n"))
}

/// Checks the name a change gets in the history.
pub fn change_name(name: &str) -> Parsed<String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("`name` is empty; name the change in the person's language".to_owned());
    }
    if name.chars().count() > LONGEST_NAME {
        return Err(format!(
            "`name` is longer than {LONGEST_NAME} characters; keep it a short history entry"
        ));
    }
    Ok(name.to_owned())
}
