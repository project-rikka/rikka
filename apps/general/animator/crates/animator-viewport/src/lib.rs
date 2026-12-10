mod bone_gizmo;
mod cloth;
mod easy;
mod emitter;
mod fluid;
mod gesture;
mod handles;
mod overlay;
mod prop;
mod ring_drag;
mod screen;
mod speaker;
mod strokes;
mod wind;
mod wording;

pub use easy::Marker;
pub use gesture::Gesture;
pub use screen::{Aim, ClothAim, FigureAim, Marked, Screen};
pub use speaker::SpeakerMark;

pub static CATALOGS: &[(&str, &str)] = rikka_i18n::catalogs!();
