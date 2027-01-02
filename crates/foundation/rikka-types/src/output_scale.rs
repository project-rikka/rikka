use std::num::NonZeroU32;

/// How many physical pixels one logical unit spans, in the 1/120 steps that
/// `wp_fractional_scale_v1` can name, so that clients draw for the exact scale they are shown at.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct OutputScale(NonZeroU32);

impl OutputScale {
    const WHOLE: NonZeroU32 = NonZeroU32::new(120).unwrap();

    pub const ONE: OutputScale = OutputScale(Self::WHOLE);

    /// The closest scale there is to `factor`, and one for what is no scale.
    #[must_use]
    pub fn nearest(factor: f64) -> OutputScale {
        Self::of_steps((factor * f64::from(Self::WHOLE.get())).round())
    }

    /// The largest scale that is no larger than `factor`, and one for what is no scale.
    #[must_use]
    pub fn at_most(factor: f64) -> OutputScale {
        Self::of_steps((factor * f64::from(Self::WHOLE.get())).floor())
    }

    /// The scale with `numerator` steps of 1/120, as `wp_fractional_scale_v1` states it.
    #[must_use]
    pub fn from_numerator(numerator: u32) -> Option<OutputScale> {
        NonZeroU32::new(numerator).map(OutputScale)
    }

    /// The scale of an output that shows `pixels` on `logical` units.
    #[must_use]
    pub fn between(pixels: (i32, i32), logical: (i32, i32)) -> Option<OutputScale> {
        let long = |(width, height): (i32, i32)| width.max(height);
        let (pixels, logical) = (long(pixels), long(logical));
        (pixels > 0 && logical > 0).then(|| Self::nearest(f64::from(pixels) / f64::from(logical)))
    }

    fn of_steps(steps: f64) -> OutputScale {
        match steps.is_finite() && steps > 0.0 {
            true => NonZeroU32::new(steps as u32).map_or(Self::ONE, OutputScale),
            false => Self::ONE,
        }
    }

    #[must_use]
    pub fn factor(self) -> f64 {
        f64::from(self.0.get()) / f64::from(Self::WHOLE.get())
    }

    #[must_use]
    pub fn numerator(self) -> u32 {
        self.0.get()
    }

    /// The smallest whole scale that is no coarser.
    #[must_use]
    pub fn integer(self) -> i32 {
        i32::try_from(self.0.get().div_ceil(Self::WHOLE.get())).unwrap_or(i32::MAX)
    }

    /// The pixels that `logical` units are shown on. A tie goes up.
    #[must_use]
    pub fn pixels(self, logical: u32) -> u32 {
        let whole = u64::from(Self::WHOLE.get());
        let steps = u64::from(logical) * u64::from(self.0.get());
        u32::try_from((steps + whole / 2) / whole).unwrap_or(u32::MAX)
    }

    /// The smallest logical length that covers every one of `pixels`.
    #[must_use]
    pub fn covering(self, pixels: i32) -> i32 {
        let halves = (2 * i64::from(pixels) - 1).max(0) * i64::from(Self::WHOLE.get());
        let step = 2 * i64::from(self.0.get());
        i32::try_from((halves + step - 1) / step).unwrap_or(i32::MAX)
    }
}

impl Default for OutputScale {
    fn default() -> Self {
        Self::ONE
    }
}
