use rikka_theme::Corner;
use rikka_types::{CornerRadii, Rect, RoundedRect, Size};
use rikka_ui::{Curve, DurationToken, Motion, Property};
use shell_kit::taskbar::Shape;

pub const CARD_RADIUS: f32 = 22.0;

pub const THUMB_RADIUS: f32 = Corner::Item.radius();

pub const RING_WIDTH: f32 = 2.0;

pub const EXIT_DURATION: DurationToken = DurationToken::Medium1;

pub const ARRIVING: Curve = Motion::enter(DurationToken::Medium2).curve(Property::Spatial);

pub const DEPARTING: Curve = Motion::exit(EXIT_DURATION).curve(Property::Spatial);

#[must_use]
pub fn desktop(bounds: Rect, taskbar: Option<Shape>) -> RoundedRect {
    taskbar.map_or(
        RoundedRect::new(bounds, CornerRadii::uniform(0.0)),
        |shape| shape.desktop(bounds),
    )
}

#[must_use]
pub fn lerp_rect(from: Rect, to: Rect, progress: f32) -> Rect {
    Rect::new(
        lerp(from.x(), to.x(), progress),
        lerp(from.y(), to.y(), progress),
        lerp(from.width(), to.width(), progress),
        lerp(from.height(), to.height(), progress),
    )
}

#[must_use]
pub fn lerp(from: f32, to: f32, progress: f32) -> f32 {
    from + (to - from) * progress
}

#[must_use]
pub fn aspect(size: Size) -> f32 {
    match size.width >= 1.0 && size.height >= 1.0 {
        true => size.width / size.height,
        false => 16.0 / 9.0,
    }
}
