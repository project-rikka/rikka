use crate::document::{Child, Element};
use crate::traits::Traits;

use super::block::Block;
use super::phrasing::{Phrasing, Style};
use super::reading::Reading;
use super::walk::{self, Flow};

const WIDEST_SPAN: usize = 1000;
const MOST_CELLS: usize = 1 << 15;
const CELL_SEPARATOR: &str = " · ";
const COMPLEX: &[&str] = &[
    "blockquote",
    "dir",
    "dl",
    "h1",
    "h2",
    "h3",
    "h4",
    "h5",
    "h6",
    "hr",
    "listing",
    "menu",
    "ol",
    "plaintext",
    "pre",
    "table",
    "ul",
    "xmp",
];

pub(super) fn table(element: Element<'_>, style: &Style, flow: &mut Flow, reading: Reading<'_>) {
    flow.paragraph_break();
    let mut rows = Vec::new();
    let mut headed = false;
    for child in element.children() {
        match child {
            Child::Element(part) if reading.hides(part) => {}
            Child::Element(row) if row.name() == "tr" => rows.push(row),
            Child::Element(group) if group.traits().has(Traits::ROW_GROUP) => {
                headed |= group.name() == "thead";
                for inner in group.children() {
                    match inner {
                        Child::Element(row) if row.name() == "tr" => {
                            if !reading.hides(row) {
                                rows.push(row);
                            }
                        }
                        other => walk::node(other, style, flow, reading.deeper(1)),
                    }
                }
            }
            Child::Element(columns) if matches!(columns.name(), "colgroup" | "col") => {}
            other => walk::node(other, style, flow, reading),
        }
    }
    flow.paragraph_break();
    let reading = reading.deeper(2);
    let grid = is_data(element, &rows, headed, reading)
        .then(|| data(&rows, style, reading))
        .flatten();
    match grid {
        Some(grid) => flow.push(Block::Table(grid)),
        None => layout(&rows, style, flow, reading),
    }
}

fn cells<'a>(row: Element<'a>, reading: Reading<'_>) -> impl Iterator<Item = Element<'a>> {
    row.children().filter_map(move |child| match child {
        Child::Element(cell) if matches!(cell.name(), "td" | "th") && !reading.hides(cell) => {
            Some(cell)
        }
        Child::Element(_) | Child::Text(_) => None,
    })
}

fn is_data(table: Element<'_>, rows: &[Element<'_>], headed: bool, reading: Reading<'_>) -> bool {
    if matches!(
        table.attribute("role").as_deref(),
        Some("presentation" | "none")
    ) || rows.len() < 2
    {
        return false;
    }
    let all_cells = || rows.iter().flat_map(|row| cells(*row, reading));
    (headed || all_cells().any(|cell| cell.name() == "th"))
        && rows.iter().any(|row| cells(*row, reading).nth(1).is_some())
        && all_cells().all(|cell| {
            !cell
                .descendants()
                .any(|inner| COMPLEX.contains(&inner.name()))
        })
}

fn data(rows: &[Element<'_>], style: &Style, reading: Reading<'_>) -> Option<Vec<Vec<Phrasing>>> {
    let widest = MOST_CELLS / rows.len();
    let mut grid: Vec<Vec<Phrasing>> = Vec::with_capacity(rows.len());
    let mut covered: Vec<usize> = Vec::new();
    for (index, row) in rows.iter().enumerate() {
        let mut line = Vec::new();
        let mut placed = Vec::new();
        let mut pending = cells(*row, reading);
        let mut column = 0;
        loop {
            if let Some(rest) = covered.get_mut(column).filter(|rest| **rest > 0) {
                *rest -= 1;
                line.push(Phrasing::default());
                column += 1;
                continue;
            }
            let Some(cell) = pending.next() else {
                if column < covered.len() {
                    line.push(Phrasing::default());
                    column += 1;
                    continue;
                }
                break;
            };
            let across = count(cell, "colspan").map_or(1, |span| span.clamp(1, WIDEST_SPAN));
            if column + across > widest {
                return None;
            }
            line.push(Phrasing::joined(
                walk::contents(cell, style, reading)
                    .into_iter()
                    .filter_map(Block::into_paragraph),
                " ",
            ));
            line.extend((1..across).map(|_| Phrasing::default()));
            let rest = rows.len() - index;
            let down = count(cell, "rowspan").map_or(1, |span| match span {
                0 => rest,
                span => span.min(rest),
            });
            placed.push((column..column + across, down - 1));
            column += across;
        }
        for (columns, rest) in placed {
            if covered.len() < columns.end {
                covered.resize(columns.end, 0);
            }
            covered[columns].fill(rest);
        }
        grid.push(line);
    }
    let columns = grid.iter().map(Vec::len).max().unwrap_or(0);
    for line in &mut grid {
        line.resize_with(columns, Phrasing::default);
    }
    Some(grid)
}

fn count(cell: Element<'_>, attribute: &str) -> Option<usize> {
    cell.attribute(attribute)
        .and_then(|count| count.trim().parse::<usize>().ok())
}

fn layout(rows: &[Element<'_>], style: &Style, flow: &mut Flow, reading: Reading<'_>) {
    for row in rows {
        let mut parts: Vec<Vec<Block>> = Vec::new();
        let mut loose = Flow::default();
        for child in row.children() {
            match child {
                Child::Element(cell) if matches!(cell.name(), "td" | "th") => {
                    parts.push(walk::contents(cell, style, reading));
                }
                other => walk::node(other, style, &mut loose, reading),
            }
        }
        parts.push(loose.finish());
        parts.retain(|blocks| !blocks.is_empty());
        let inline = parts.len() >= 2
            && parts.iter().all(|blocks| {
                matches!(blocks.as_slice(), [Block::Paragraph(phrasing)] if !phrasing.has_breaks())
            });
        if inline {
            let joined = Phrasing::joined(
                parts
                    .into_iter()
                    .flatten()
                    .filter_map(Block::into_paragraph),
                CELL_SEPARATOR,
            );
            flow.push(Block::Paragraph(joined));
        } else {
            for block in parts.into_iter().flatten() {
                flow.push(block);
            }
        }
    }
}
