//! Symmetric positive definite systems with few entries per row, as mesh smoothing, deformation
//! and flattening make them.

/// Collects the entries of a symmetric matrix. Entries at the same place add up.
#[derive(Clone, Debug, Default)]
pub struct Triplets {
    size: usize,
    entries: Vec<(u32, u32, f64)>,
}

/// A square matrix in compressed rows.
#[derive(Clone, Debug, Default)]
pub struct Matrix {
    offsets: Vec<usize>,
    columns: Vec<u32>,
    values: Vec<f64>,
    diagonal: Vec<f64>,
}

/// How far [`Matrix::solve`] goes.
#[derive(Clone, Copy, Debug)]
pub struct Limits {
    /// The remaining error as a share of the right side.
    pub tolerance: f64,
    pub iterations: usize,
}

impl Default for Limits {
    fn default() -> Limits {
        Limits {
            tolerance: 1e-7,
            iterations: 4000,
        }
    }
}

impl Triplets {
    #[must_use]
    pub fn new(size: usize) -> Triplets {
        Triplets {
            size,
            entries: Vec::new(),
        }
    }

    pub fn add(&mut self, row: usize, column: usize, value: f64) {
        self.entries.push((row as u32, column as u32, value));
    }

    #[must_use]
    pub fn build(mut self) -> Matrix {
        self.entries
            .sort_unstable_by_key(|&(row, column, _)| (row, column));
        let mut matrix = Matrix {
            offsets: Vec::with_capacity(self.size + 1),
            columns: Vec::with_capacity(self.entries.len()),
            values: Vec::with_capacity(self.entries.len()),
            diagonal: vec![0.0; self.size],
        };
        matrix.offsets.push(0);
        let mut entries = self.entries.into_iter().peekable();
        for row in 0..self.size as u32 {
            while let Some((_, column, mut value)) = entries.next_if(|entry| entry.0 == row) {
                while let Some((_, _, more)) =
                    entries.next_if(|entry| entry.0 == row && entry.1 == column)
                {
                    value += more;
                }
                if column == row {
                    matrix.diagonal[row as usize] = value;
                }
                matrix.columns.push(column);
                matrix.values.push(value);
            }
            matrix.offsets.push(matrix.columns.len());
        }
        matrix
    }
}

impl Matrix {
    #[must_use]
    pub fn size(&self) -> usize {
        self.diagonal.len()
    }

    fn multiply(&self, vector: &[f64], product: &mut [f64]) {
        for (row, sum) in product.iter_mut().enumerate() {
            let range = self.offsets[row]..self.offsets[row + 1];
            *sum = self.columns[range.clone()]
                .iter()
                .zip(&self.values[range])
                .map(|(&column, value)| value * vector[column as usize])
                .sum();
        }
    }

    /// Improves `solution` until the matrix times it is `right`, by conjugate gradients.
    /// Returns whether the tolerance was reached.
    pub fn solve(&self, right: &[f64], solution: &mut [f64], limits: Limits) -> bool {
        let size = self.size();
        let scale = dot(right, right).sqrt();
        if scale == 0.0 {
            solution.fill(0.0);
            return true;
        }
        let mut product = vec![0.0; size];
        self.multiply(solution, &mut product);
        let mut residual: Vec<f64> = right.iter().zip(&product).map(|(b, p)| b - p).collect();
        let precondition = |residual: &[f64], scaled: &mut [f64]| {
            for ((scaled, value), &diagonal) in scaled.iter_mut().zip(residual).zip(&self.diagonal)
            {
                *scaled = match diagonal > 0.0 {
                    true => value / diagonal,
                    false => *value,
                };
            }
        };
        let mut scaled = vec![0.0; size];
        precondition(&residual, &mut scaled);
        let mut direction = scaled.clone();
        let mut energy = dot(&residual, &scaled);
        for _ in 0..limits.iterations {
            if dot(&residual, &residual).sqrt() <= limits.tolerance * scale {
                return true;
            }
            self.multiply(&direction, &mut product);
            let curvature = dot(&direction, &product);
            if curvature <= 0.0 || !curvature.is_finite() {
                return false;
            }
            let step = energy / curvature;
            for index in 0..size {
                solution[index] += step * direction[index];
                residual[index] -= step * product[index];
            }
            precondition(&residual, &mut scaled);
            let next = dot(&residual, &scaled);
            let keep = next / energy;
            energy = next;
            for (along, value) in direction.iter_mut().zip(&scaled) {
                *along = value + keep * *along;
            }
        }
        false
    }
}

fn dot(a: &[f64], b: &[f64]) -> f64 {
    a.iter().zip(b).map(|(a, b)| a * b).sum()
}
