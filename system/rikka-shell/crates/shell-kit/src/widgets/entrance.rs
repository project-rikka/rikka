use rikka_ui::{DurationToken, Motion, Property, Transition, fade, motion, scale};

pub const EXIT_DURATION: DurationToken = DurationToken::Short4;

const ENTER_FROM: f32 = 0.94;

#[must_use]
pub(crate) fn entrance() -> Transition {
    (fade() + scale(ENTER_FROM))
        .enter(motion::SWELL)
        .exit(Motion::exit(EXIT_DURATION).curve(Property::Effects))
}
