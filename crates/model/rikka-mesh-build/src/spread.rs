use rikka_polymesh::Polymesh;
use rikka_sparse::{Limits, Triplets};

use crate::PARALLEL;

const NOTHING: f32 = 1e-4;

/// Fills values in between known ones, so that every open point holds the mean of the points it
/// is joined to. `among` says which points take part, and the rows of `known` hold one number for
/// each of `count` values. Answers the rows of the points that were open.
#[must_use]
pub fn spread_values(
    mesh: &Polymesh,
    among: &[bool],
    known: &[Option<Vec<f32>>],
    count: usize,
) -> Vec<Option<Vec<f32>>> {
    let open: Vec<usize> = (0..known.len())
        .filter(|&point| among[point] && known[point].is_none())
        .collect();
    let mut rows = vec![None; known.len()];
    if open.is_empty() {
        return rows;
    }
    let mut places = vec![usize::MAX; known.len()];
    for (index, &point) in open.iter().enumerate() {
        places[point] = index;
    }
    let mut triplets = Triplets::new(open.len());
    let mut sides = vec![vec![0.0f64; open.len()]; count];
    for &[a, b] in &mesh.edges {
        let (a, b) = (a as usize, b as usize);
        if !among[a] || !among[b] {
            continue;
        }
        for (own, other) in [(a, b), (b, a)] {
            let index = places[own];
            if index == usize::MAX {
                continue;
            }
            triplets.add(index, index, 1.0);
            match &known[other] {
                Some(row) => {
                    for (side, value) in sides.iter_mut().zip(row) {
                        side[index] += f64::from(*value);
                    }
                }
                None => triplets.add(index, places[other], -1.0),
            }
        }
    }
    let matrix = triplets.build();
    let solutions = PARALLEL.map(&sides, |side| {
        let mut solved = vec![0.0; open.len()];
        matrix.solve(side, &mut solved, Limits::default());
        solved
    });
    let mut filled = vec![vec![0.0f32; count]; open.len()];
    for (value, solved) in solutions.into_iter().enumerate() {
        for (row, solved) in filled.iter_mut().zip(solved) {
            if solved.abs() > f64::from(NOTHING) {
                row[value] = solved as f32;
            }
        }
    }
    for (point, row) in open.into_iter().zip(filled) {
        rows[point] = Some(row);
    }
    rows
}
