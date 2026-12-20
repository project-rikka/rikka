use crate::chromaticity::Chromaticity;
use crate::matrix::Matrix3;

const BRADFORD: Matrix3 = Matrix3([
    [0.8951, 0.2664, -0.1614],
    [-0.7502, 1.7135, 0.0367],
    [0.0389, -0.0685, 1.0296],
]);

pub fn bradford(from: Chromaticity, to: Chromaticity) -> Matrix3 {
    if from == to {
        return Matrix3::IDENTITY;
    }
    bradford_xyz(from.to_xyz(), to.to_xyz())
}

/// The Bradford adaptation carrying the XYZ tristimulus `from` onto `to`, keeping their
/// luminances as given.
pub fn bradford_xyz(from: [f64; 3], to: [f64; 3]) -> Matrix3 {
    let source = BRADFORD.apply(from);
    let destination = BRADFORD.apply(to);
    let scale = Matrix3::diagonal(std::array::from_fn(|channel| {
        destination[channel] / source[channel]
    }));
    let inverse = BRADFORD
        .inverse()
        .expect("the Bradford matrix is invertible");
    inverse * scale * BRADFORD
}
