pub trait Int: Copy {
    const LOWEST: i128;
    const HIGHEST: i128;

    fn to_i128(self) -> i128;

    fn from_i128(value: i128) -> Self;
}

macro_rules! int {
    ($($type:ty),*) => {
        $(
            impl Int for $type {
                const LOWEST: i128 = <$type>::MIN as i128;
                const HIGHEST: i128 = <$type>::MAX as i128;

                fn to_i128(self) -> i128 {
                    self as i128
                }

                fn from_i128(value: i128) -> Self {
                    value as $type
                }
            }
        )*
    };
}

int!(u8, u16, u32, u64, usize, i8, i16, i32, i64, isize);

pub trait Float: Copy + PartialOrd + 'static {
    const SPECIALS: &'static [Self];

    fn to_f64(self) -> f64;

    fn from_f64(value: f64) -> Self;

    fn from_low_bits(bits: u64) -> Self;
}

impl Float for f64 {
    const SPECIALS: &'static [f64] = &[
        0.0,
        -0.0,
        1.0,
        -1.0,
        0.5,
        f64::EPSILON,
        f64::MIN_POSITIVE,
        f64::from_bits(1),
        f64::MAX,
        f64::MIN,
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::NAN,
    ];

    fn to_f64(self) -> f64 {
        self
    }

    fn from_f64(value: f64) -> Self {
        value
    }

    fn from_low_bits(bits: u64) -> Self {
        f64::from_bits(bits)
    }
}

impl Float for f32 {
    const SPECIALS: &'static [f32] = &[
        0.0,
        -0.0,
        1.0,
        -1.0,
        0.5,
        f32::EPSILON,
        f32::MIN_POSITIVE,
        f32::from_bits(1),
        f32::MAX,
        f32::MIN,
        f32::INFINITY,
        f32::NEG_INFINITY,
        f32::NAN,
    ];

    fn to_f64(self) -> f64 {
        f64::from(self)
    }

    fn from_f64(value: f64) -> Self {
        value as f32
    }

    fn from_low_bits(bits: u64) -> Self {
        f32::from_bits(bits as u32)
    }
}
