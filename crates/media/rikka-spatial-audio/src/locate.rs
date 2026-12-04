use glam::{Mat3, Vec3};

const CELLS: usize = 8;

const FACES: usize = 6;

const INSIDE_TOLERANCE: f32 = 1e-6;

const LEAST_WEIGHT: f32 = 1e-6;

const UNUSED: u32 = u32::MAX;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Selection {
    pub(crate) measurements: [u32; 3],
    pub(crate) weights: [f32; 3],
}

impl Selection {
    pub(crate) fn blend(&self) -> impl Iterator<Item = (usize, f32)> + '_ {
        self.measurements
            .iter()
            .zip(self.weights)
            .filter(|&(&measurement, _)| measurement != UNUSED)
            .map(|(&measurement, weight)| (measurement as usize, weight))
    }
}

#[derive(Debug)]
pub(crate) struct Locator {
    triangles: Vec<[u32; 3]>,
    inverses: Vec<Mat3>,
    neighbours: Vec<[u32; 3]>,
    starts: Vec<u32>,
}

impl Locator {
    pub(crate) fn new(
        directions: &[Vec3],
        triangles: &[[u32; 3]],
        neighbours: &[[u32; 3]],
    ) -> Locator {
        let inverses = triangles
            .iter()
            .map(|&[a, b, c]| {
                Mat3::from_cols(
                    directions[a as usize],
                    directions[b as usize],
                    directions[c as usize],
                )
                .inverse()
            })
            .collect();
        let mut locator = Locator {
            triangles: triangles.to_vec(),
            inverses,
            neighbours: neighbours.to_vec(),
            starts: Vec::with_capacity(FACES * CELLS * CELLS),
        };
        let mut start = 0;
        for cell in 0..FACES * CELLS * CELLS {
            start = locator.walk(cell_centre(cell), start);
            locator.starts.push(start);
        }
        locator
    }

    pub(crate) fn locate(&self, direction: Vec3) -> Selection {
        let triangle = self.walk(direction, self.starts[cell_of(direction)]);
        self.selection(triangle, direction)
    }

    fn walk(&self, direction: Vec3, start: u32) -> u32 {
        let mut triangle = start;
        for _ in 0..self.triangles.len() {
            let barycentric = self.inverses[triangle as usize] * direction;
            let (corner, least) = least(barycentric);
            let spread = barycentric.abs().element_sum();
            if least >= -INSIDE_TOLERANCE * spread && barycentric.element_sum() > 0.0 {
                return triangle;
            }
            triangle = self.neighbours[triangle as usize][corner];
        }
        self.containing(direction)
    }

    fn containing(&self, direction: Vec3) -> u32 {
        let mut best = (0, f32::NEG_INFINITY);
        for (index, inverse) in self.inverses.iter().enumerate() {
            let barycentric = *inverse * direction;
            let total = barycentric.element_sum();
            if total <= 0.0 {
                continue;
            }
            let score = least(barycentric).1 / total;
            if score > best.1 {
                best = (index as u32, score);
            }
        }
        best.0
    }

    fn selection(&self, triangle: u32, direction: Vec3) -> Selection {
        let barycentric = (self.inverses[triangle as usize] * direction).max(Vec3::ZERO);
        let normalized = barycentric / barycentric.element_sum();
        let kept = normalized
            .to_array()
            .map(|weight| match weight < LEAST_WEIGHT {
                true => 0.0,
                false => weight,
            });
        let total: f32 = kept.iter().sum();
        let mut entries: [(u32, f32); 3] = std::array::from_fn(|corner| match kept[corner] {
            0.0 => (UNUSED, 0.0),
            weight => (self.triangles[triangle as usize][corner], weight / total),
        });
        entries.sort_by_key(|&(measurement, _)| measurement);
        Selection {
            measurements: entries.map(|(measurement, _)| measurement),
            weights: entries.map(|(_, weight)| weight),
        }
    }
}

fn least(values: Vec3) -> (usize, f32) {
    let values = values.to_array();
    let mut corner = 0;
    for index in 1..3 {
        if values[index] < values[corner] {
            corner = index;
        }
    }
    (corner, values[corner])
}

fn cell_of(direction: Vec3) -> usize {
    let size = direction.abs();
    let (face, u, v) = if size.x >= size.y && size.x >= size.z {
        (
            usize::from(direction.x < 0.0),
            direction.y / size.x,
            direction.z / size.x,
        )
    } else if size.y >= size.z {
        (
            2 + usize::from(direction.y < 0.0),
            direction.x / size.y,
            direction.z / size.y,
        )
    } else {
        (
            4 + usize::from(direction.z < 0.0),
            direction.x / size.z,
            direction.y / size.z,
        )
    };
    let cell =
        |coordinate: f32| (((coordinate + 1.0) * 0.5 * CELLS as f32) as usize).min(CELLS - 1);
    (face * CELLS + cell(u)) * CELLS + cell(v)
}

fn cell_centre(cell: usize) -> Vec3 {
    let face = cell / (CELLS * CELLS);
    let coordinate = |index: usize| (index as f32 + 0.5) / CELLS as f32 * 2.0 - 1.0;
    let u = coordinate(cell / CELLS % CELLS);
    let v = coordinate(cell % CELLS);
    let sign = if face.is_multiple_of(2) { 1.0 } else { -1.0 };
    let direction = match face / 2 {
        0 => Vec3::new(sign, u, v),
        1 => Vec3::new(u, sign, v),
        _ => Vec3::new(u, v, sign),
    };
    direction.normalize()
}
