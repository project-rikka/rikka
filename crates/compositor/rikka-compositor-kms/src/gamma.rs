pub const COLOR_LUT_ENTRY_SIZE: usize = 8;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GammaRamp {
    entries: Vec<[u16; 3]>,
}

impl GammaRamp {
    pub fn from_fn(size: u32, curve: impl Fn(f64) -> [f64; 3]) -> Self {
        let last = f64::from(size.max(2) - 1);
        let entries = (0..size)
            .map(|index| curve(f64::from(index) / last).map(quantize))
            .collect();
        Self { entries }
    }

    pub fn identity(size: u32) -> Self {
        Self::from_fn(size, |level| [level; 3])
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn entries(&self) -> &[[u16; 3]] {
        &self.entries
    }

    pub fn blob(&self) -> Vec<u8> {
        let mut bytes = Vec::with_capacity(self.entries.len() * COLOR_LUT_ENTRY_SIZE);
        for [red, green, blue] in &self.entries {
            for channel in [*red, *green, *blue, 0] {
                bytes.extend_from_slice(&channel.to_ne_bytes());
            }
        }
        bytes
    }
}

fn quantize(level: f64) -> u16 {
    (level.clamp(0.0, 1.0) * f64::from(u16::MAX)).round() as u16
}
