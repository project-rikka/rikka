use std::collections::BTreeMap;
use std::fmt::Write as _;

use rikka_rk3d::{Changes, Document, PartRef, compare};

use crate::{Told, millimetres, words};

const MOST_LINES: usize = 40;

fn counts(document: &Document) -> BTreeMap<PartRef, usize> {
    document
        .parts()
        .map(|(place, part)| (place, part.mesh.triangle_count()))
        .collect()
}

/// What changed from one version to another, in lines.
pub(crate) fn difference(before: &Document, after: &Document) -> Told<String> {
    let changes: Changes = compare(before, after).map_err(words)?;
    let (old, new) = (counts(before), counts(after));
    let mut lines = Vec::new();
    for (place, triangles) in &new {
        if !old.contains_key(place) {
            lines.push(format!("+ {place}: {triangles} triangles"));
        }
    }
    lines.extend(
        old.keys()
            .filter(|place| !new.contains_key(place))
            .map(|place| format!("- {place}")),
    );
    for mesh in &changes.meshes {
        let (Some(from), Some(to)) = (old.get(&mesh.part), new.get(&mesh.part)) else {
            continue;
        };
        let mut line = format!("~ {}:", mesh.part);
        if from != to {
            let _ = write!(line, " {from} → {to} triangles,");
        }
        let moved = mesh.moved_points();
        if !moved.is_empty() {
            let farthest = moved.iter().map(|(_, far)| *far).fold(0.0, f32::max);
            let _ = write!(
                line,
                " {} points moved up to {},",
                moved.len(),
                millimetres(farthest)
            );
        }
        let mut columns: Vec<&str> = mesh
            .columns
            .iter()
            .filter_map(|column| column.column.split('/').next())
            .filter(|column| !matches!(*column, "positions" | "normals"))
            .collect();
        columns.dedup();
        if from == to && !columns.is_empty() {
            let _ = write!(line, " {} changed,", columns.join(", "));
        }
        lines.push(line.trim_end_matches([',', ':']).to_owned());
    }
    for held in &changes.documents {
        let part = held.part();
        if part.is_some_and(|place| old.contains_key(&place) != new.contains_key(&place)) {
            continue;
        }
        let paths: Vec<String> = held
            .changes
            .iter()
            .take(6)
            .map(|change| change.path.iter().map(ToString::to_string).collect())
            .collect();
        let more = held.changes.len().saturating_sub(paths.len());
        let more = if more > 0 {
            format!(" and {more} more")
        } else {
            String::new()
        };
        lines.push(format!("~ {} {}{more}", held.document, paths.join(", ")));
    }
    for image in &changes.images {
        lines.push(format!(
            "~ picture {}#{}",
            image.owner.as_str(),
            image.image
        ));
    }
    if lines.is_empty() {
        return Ok("nothing changed".to_owned());
    }
    let more = lines.len().saturating_sub(MOST_LINES);
    lines.truncate(MOST_LINES);
    if more > 0 {
        lines.push(format!("and {more} more"));
    }
    Ok(lines.join("\n"))
}
