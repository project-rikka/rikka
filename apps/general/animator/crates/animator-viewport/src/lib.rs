mod bone_gizmo;
mod cameras;
mod cloth;
mod easy;
mod emitter;
mod fluid;
mod gesture;
mod handles;
mod light;
mod overlay;
mod prop;
mod rig;
mod ring_drag;
mod screen;
mod speaker;
mod strokes;
mod surface;
mod tracing;
mod wind;
mod wording;

pub use easy::Marker;
pub use gesture::Gesture;
pub use screen::{Aim, ClothAim, FigureAim, Marked, Screen};
pub use speaker::SpeakerMark;
pub use surface::SurfaceAim;
pub use tracing::Tracing;

pub static CATALOGS: &[(&str, &str)] = rikka_i18n::catalogs!();
