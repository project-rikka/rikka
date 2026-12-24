use glam::{Vec2, Vec3};
use rikka_polymesh::Polymesh;

use crate::chains::Chain;
use crate::error::{Error, Result};
use crate::fill::{Filling, fill};

/// How the open end of a tube is closed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Cap {
    #[default]
    Open,
    Filled(Filling),
}

/// A surface given by rows of points. A row of one point is a tip.
#[derive(Clone, Debug, Default)]
pub struct Sheet {
    pub rows: Vec<Vec<Vec3>>,
    /// Every row is a ring.
    pub ringed: bool,
    /// The last row joins the first.
    pub looped: bool,
    pub start: Cap,
    pub end: Cap,
}

impl Sheet {
    /// Builds the faces, with a UV map that runs along the rows and across them.
    pub fn build(&self, uv_map: &str) -> Result<Polymesh> {
        let rows = &self.rows;
        if rows.len() < 2 {
            return Err(Error::TooFew {
                what: "sections",
                needed: 2,
                given: rows.len(),
            });
        }
        let width = rows.iter().map(Vec::len).max().unwrap_or(0);
        let needed = if self.ringed { 3 } else { 2 };
        if width < needed {
            return Err(Error::TooFew {
                what: "points per section",
                needed,
                given: width,
            });
        }
        if let Some((section, row)) = rows
            .iter()
            .enumerate()
            .find(|(_, row)| row.len() != width && row.len() != 1)
        {
            return Err(Error::UnevenSections {
                section,
                given: row.len(),
                expected: width,
            });
        }
        let mut starts = Vec::with_capacity(rows.len());
        let mut positions = Vec::new();
        for row in rows {
            starts.push(positions.len() as u32);
            positions.extend_from_slice(row);
        }
        let columns = width - usize::from(!self.ringed);
        let bands = rows.len() - usize::from(!self.looped);
        let down = self.lengths_down();
        let mut polygons: Vec<Vec<u32>> = Vec::with_capacity(columns * bands);
        let mut uvs: Vec<Vec2> = Vec::new();
        for band in 0..bands {
            let next = (band + 1) % rows.len();
            let point = |row: usize, column: usize| match rows[row].len() {
                1 => starts[row],
                _ => starts[row] + (column % width) as u32,
            };
            for column in 0..columns {
                let (left, right) = (
                    column as f32 / columns as f32,
                    (column + 1) as f32 / columns as f32,
                );
                let (near, far) = (down[band], down[band + 1]);
                let corners = [
                    (point(band, column), Vec2::new(left, near)),
                    (point(band, column + 1), Vec2::new(right, near)),
                    (point(next, column + 1), Vec2::new(right, far)),
                    (point(next, column), Vec2::new(left, far)),
                ];
                let mut polygon: Vec<(u32, Vec2)> = Vec::with_capacity(4);
                for corner in corners {
                    if polygon.iter().all(|known| known.0 != corner.0) {
                        polygon.push(corner);
                    }
                }
                if polygon.len() >= 3 {
                    uvs.extend(polygon.iter().map(|corner| corner.1));
                    polygons.push(polygon.into_iter().map(|corner| corner.0).collect());
                }
            }
        }
        let mut mesh = Polymesh::from_polygons(positions, polygons);
        mesh.add_uv_map(uv_map, uvs);
        if self.ringed && !self.looped {
            let last = rows.len() - 1;
            let ring = |row: usize, forward: bool| Chain {
                points: match forward {
                    true => (0..width as u32).map(|at| starts[row] + at).collect(),
                    false => (0..width as u32).rev().map(|at| starts[row] + at).collect(),
                },
                closed: true,
            };
            for (cap, row, forward) in [(self.start, 0, true), (self.end, last, false)] {
                if let Cap::Filled(filling) = cap
                    && rows[row].len() == width
                {
                    mesh = fill(&mesh, &ring(row, forward), filling)?.mesh;
                }
            }
        }
        Ok(mesh)
    }

    fn lengths_down(&self) -> Vec<f32> {
        let count = self.rows.len();
        let mut along = vec![0.0f32];
        for band in 0..count - usize::from(!self.looped) {
            let (here, there) = (&self.rows[band], &self.rows[(band + 1) % count]);
            let steps = here.len().max(there.len());
            let mean = (0..steps)
                .map(|at| here[at % here.len()].distance(there[at % there.len()]))
                .sum::<f32>()
                / steps as f32;
            along.push(along[band] + mean);
        }
        let total = along[along.len() - 1].max(f32::MIN_POSITIVE);
        along.iter().map(|length| length / total).collect()
    }
}
