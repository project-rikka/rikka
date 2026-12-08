use std::ops::RangeInclusive;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Chromaticity {
    pub x: f64,
    pub y: f64,
}

impl Chromaticity {
    pub const D65: Self = Self::new(0.3127, 0.3290);
    pub const D50: Self = Self::new(0.3457, 0.3585);
    pub const ILLUMINANT_C: Self = Self::new(0.310, 0.316);
    pub const DCI_WHITE: Self = Self::new(0.314, 0.351);
    pub const EQUAL_ENERGY: Self = Self::new(1.0 / 3.0, 1.0 / 3.0);

    pub const PLANCKIAN_KELVIN: RangeInclusive<f64> = 1667.0..=25_000.0;

    pub const fn new(x: f64, y: f64) -> Self {
        Self { x, y }
    }

    pub fn planckian(kelvin: f64) -> Self {
        let kelvin = kelvin.clamp(
            *Self::PLANCKIAN_KELVIN.start(),
            *Self::PLANCKIAN_KELVIN.end(),
        );
        let (inverse, squared, cubed) = (
            1.0e3 / kelvin,
            1.0e6 / (kelvin * kelvin),
            1.0e9 / (kelvin * kelvin * kelvin),
        );
        let x = match kelvin {
            kelvin if kelvin <= 4000.0 => {
                -0.266_123_9 * cubed - 0.234_358_9 * squared + 0.877_695_6 * inverse + 0.179_910
            }
            _ => -3.025_846_9 * cubed + 2.107_037_9 * squared + 0.222_634_7 * inverse + 0.240_390,
        };
        let [a, b, c, d] = match kelvin {
            kelvin if kelvin <= 2222.0 => {
                [-1.106_381_4, -1.348_110_20, 2.185_558_32, -0.202_196_83]
            }
            kelvin if kelvin <= 4000.0 => {
                [-0.954_947_6, -1.374_185_93, 2.091_370_15, -0.167_488_67]
            }
            _ => [3.081_758_0, -5.873_386_70, 3.751_129_97, -0.370_014_83],
        };
        let y = ((a * x + b) * x + c) * x + d;
        Self { x, y }
    }

    pub fn to_xyz(self) -> [f64; 3] {
        [self.x / self.y, 1.0, (1.0 - self.x - self.y) / self.y]
    }

    pub(crate) fn column(self) -> [f64; 3] {
        [self.x, self.y, 1.0 - self.x - self.y]
    }
}
