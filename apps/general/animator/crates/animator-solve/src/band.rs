/// A symmetric positive definite matrix whose entries all lie within `width` of the diagonal.
#[derive(Clone, Debug)]
pub struct Band {
    size: usize,
    width: usize,
    cells: Vec<f64>,
}

/// The Cholesky factor of a [`Band`], ready to solve any number of right-hand sides.
#[derive(Clone, Debug)]
pub struct BandFactor {
    band: Band,
}

impl Band {
    #[must_use]
    pub fn new(size: usize, width: usize) -> Self {
        Self {
            size,
            width,
            cells: vec![0.0; size * (width + 1)],
        }
    }

    pub fn add(&mut self, row: usize, column: usize, value: f64) {
        let (row, column) = (row.max(column), row.min(column));
        let apart = row - column;
        debug_assert!(apart <= self.width);
        self.cells[row * (self.width + 1) + apart] += value;
    }

    fn at(&self, row: usize, column: usize) -> f64 {
        self.cells[row * (self.width + 1) + row - column]
    }

    /// Factors the matrix, or returns nothing when it is not positive definite.
    #[must_use]
    pub fn factored(mut self) -> Option<BandFactor> {
        let width = self.width;
        for row in 0..self.size {
            let from = row.saturating_sub(width);
            for column in from..=row {
                let dot: f64 = (from..column)
                    .map(|at| self.at(row, at) * self.at(column, at))
                    .sum();
                let value = self.at(row, column) - dot;
                let slot = row * (width + 1) + row - column;
                if row == column {
                    if value <= 0.0 || !value.is_finite() {
                        return None;
                    }
                    self.cells[slot] = value.sqrt();
                } else {
                    self.cells[slot] = value / self.at(column, column);
                }
            }
        }
        Some(BandFactor { band: self })
    }
}

impl BandFactor {
    #[must_use]
    pub fn solve(&self, mut right: Vec<f64>) -> Vec<f64> {
        let band = &self.band;
        let width = band.width;
        for row in 0..band.size {
            let from = row.saturating_sub(width);
            let dot: f64 = (from..row).map(|at| band.at(row, at) * right[at]).sum();
            right[row] = (right[row] - dot) / band.at(row, row);
        }
        for row in (0..band.size).rev() {
            let to = (row + width + 1).min(band.size);
            let dot: f64 = (row + 1..to).map(|at| band.at(at, row) * right[at]).sum();
            right[row] = (right[row] - dot) / band.at(row, row);
        }
        right
    }
}
