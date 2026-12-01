use std::ops::Range;

use crate::body::Body;
use crate::edit::owner;
use crate::error::{Error, Result};
use crate::excerpt::Excerpt;
use crate::matching::Replacement;

#[derive(Clone, Copy)]
enum Edge {
    Above,
    Below,
}

struct Echo {
    edit: usize,
    lines: Range<usize>,
    edge: Edge,
    line: usize,
}

pub(crate) fn check_echoes(
    path: &str,
    body: &Body<'_>,
    replacements: &[Replacement],
    edits: usize,
) -> Result<()> {
    let before = body.lines();
    let touched: Vec<Range<usize>> = replacements
        .iter()
        .map(|replacement| body.line_range(&replacement.span))
        .collect();
    let untouched = |line: usize| !touched.iter().any(|lines| lines.contains(&line));

    let blocks: Vec<String> = replacements
        .iter()
        .filter_map(|replacement| {
            let echoes = echoes(body, replacement, &untouched);
            let lines = &echoes.first()?.lines;
            let mut block: Vec<String> = echoes.iter().map(|echo| describe(echo, edits)).collect();
            block.push(Excerpt::of(before, std::slice::from_ref(lines)).to_string());
            block.extend(echoes.iter().map(suggestion));
            Some(block.join("\n"))
        })
        .collect();
    if blocks.is_empty() {
        return Ok(());
    }
    Err(Error::EchoedLine {
        path: path.to_owned(),
        report: blocks.join("\n\n"),
    })
}

fn echoes(
    body: &Body<'_>,
    replacement: &Replacement,
    untouched: &impl Fn(usize) -> bool,
) -> Vec<Echo> {
    let before = body.lines();
    let span = &replacement.span;
    let found = &body.text()[span.clone()];
    let closed = found.ends_with('\n');
    let old = found.strip_suffix('\n').unwrap_or(found);
    let (new, below) = match (closed, replacement.text.strip_suffix('\n')) {
        (true, Some(new)) => (new, true),
        (true, None) => (replacement.text.as_str(), false),
        (false, _) => (replacement.text.as_str(), body.ends_line(span.end)),
    };
    if replacement.text.is_empty() {
        return Vec::new();
    }

    let lines = body.line_range(span);
    let first = |text: &str| text.split('\n').next().unwrap_or_default().to_owned();
    let last = |text: &str| text.rsplit('\n').next().unwrap_or_default().to_owned();
    let mut echoes = Vec::new();

    if let Some(neighbour) = lines.start.checked_sub(1)
        && body.starts_line(span.start)
        && untouched(neighbour)
        && !same_trimmed(&first(old), &first(new))
        && is_echo(before[neighbour], &first(new))
    {
        echoes.push(Echo {
            edit: replacement.edit,
            lines: lines.clone(),
            edge: Edge::Above,
            line: neighbour + 1,
        });
    }
    let neighbour = lines.end;
    if below
        && neighbour < before.len()
        && untouched(neighbour)
        && !same_trimmed(&last(old), &last(new))
        && is_echo(before[neighbour], &last(new))
    {
        echoes.push(Echo {
            edit: replacement.edit,
            lines,
            edge: Edge::Below,
            line: neighbour + 1,
        });
    }
    echoes
}

fn describe(echo: &Echo, edits: usize) -> String {
    let place = match echo.lines.len() {
        1 => format!("line {}", echo.lines.start + 1),
        _ => format!("lines {}-{}", echo.lines.start + 1, echo.lines.end),
    };
    let (verb, side) = match echo.edge {
        Edge::Above => ("begins", "above"),
        Edge::Below => ("ends", "below"),
    };
    format!(
        "{}new_string for {place} {verb} with line {}, which stays {side} it:",
        owner(echo.edit, edits),
        echo.line
    )
}

fn suggestion(echo: &Echo) -> String {
    let line = echo.line;
    match echo.edge {
        Edge::Above => format!(
            "Leave line {line} out of new_string, or start old_string at line {line} to rewrite it too."
        ),
        Edge::Below => format!(
            "Leave line {line} out of new_string, or end old_string with line {line} to rewrite it too."
        ),
    }
}

fn same_trimmed(one: &str, other: &str) -> bool {
    one.trim() == other.trim()
}

fn is_echo(unchanged: &str, written: &str) -> bool {
    same_trimmed(unchanged, written) && unchanged.chars().any(char::is_alphanumeric)
}
