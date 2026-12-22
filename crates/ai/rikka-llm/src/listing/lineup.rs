use std::cmp::Reverse;
use std::collections::HashMap;

use jiff::ToSpan;
use jiff::civil::Date;

use crate::listing::ListedModel;
use crate::model_info::ModelInfo;

const STALE_AFTER_DAYS: i64 = 183;

struct Described {
    info: ModelInfo,
    line: String,
    released: Option<Date>,
    deprecated: bool,
}

pub fn lineup(listed: Vec<ListedModel>) -> Vec<ModelInfo> {
    let mut described: Vec<Described> = listed.into_iter().filter_map(describe).collect();

    let newest = described.iter().filter_map(|model| model.released).max();
    let newest_of_line = newest_by_line(&described);
    let cutoff = newest.and_then(|newest| newest.checked_sub(STALE_AFTER_DAYS.days()).ok());
    for model in &mut described {
        let line_newest = newest_of_line.get(&model.line).copied().flatten();
        let stale = line_newest
            .zip(cutoff)
            .is_some_and(|(line, cutoff)| line < cutoff);
        let outrun = model
            .released
            .zip(line_newest)
            .is_some_and(|(released, newest)| released < newest);
        model.info = model
            .info
            .clone()
            .with_superseded(model.deprecated || stale || outrun);
    }

    described.sort_by_key(|model| (model.info.is_superseded(), Reverse(model.released)));
    described.into_iter().map(|model| model.info).collect()
}

fn describe(model: ListedModel) -> Option<Described> {
    let context = model.context()?;
    let name = model.name().unwrap_or(model.id()).to_owned();
    let line = line_of(&name).unwrap_or_else(|| model.id().to_owned());
    let info = ModelInfo::new(model.id(), name, context, model.output().unwrap_or(0))
        .with_vision(model.vision().unwrap_or(false))
        .with_efforts(model.efforts().map(<[_]>::to_vec).unwrap_or_default())
        .with_thinking_off(model.thinking_off().unwrap_or_default())
        .with_server_tools(model.server_tools().map(<[_]>::to_vec).unwrap_or_default())
        .with_programmatic_tools(model.programmatic_tools().unwrap_or(false));
    Some(Described {
        info,
        line,
        released: model.released(),
        deprecated: model.is_deprecated(),
    })
}

fn line_of(name: &str) -> Option<String> {
    let mut plain = String::with_capacity(name.len());
    let mut depth = 0usize;
    for character in name.chars() {
        match character {
            '(' => depth += 1,
            ')' => depth = depth.saturating_sub(1),
            _ if depth == 0 => plain.push(character),
            _ => {}
        }
    }
    let words: Vec<String> = plain
        .split(|character: char| character.is_whitespace() || character == '-')
        .filter(|word| {
            !word.is_empty() && !word.chars().any(|character| character.is_ascii_digit())
        })
        .map(str::to_lowercase)
        .collect();
    (!words.is_empty()).then(|| words.join(" "))
}

fn newest_by_line(described: &[Described]) -> HashMap<String, Option<Date>> {
    let mut newest: HashMap<String, Option<Date>> = HashMap::new();
    for model in described {
        let held = newest.entry(model.line.clone()).or_default();
        *held = (*held).max(model.released);
    }
    newest
}
