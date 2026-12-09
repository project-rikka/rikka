mod board;
mod editing;
mod editor;
mod geometry;
mod gesture;
mod header;
mod lanes;
mod meter;
mod pad;
mod placement;
mod reorder;
mod snap;
mod wording;

pub use board::{Reorder, SoundBoard};
pub use editing::{Desk, Reach, SoundEditing};
pub use editor::sound_editor;
pub use geometry::{ClipPart, Frame, TRACK_HEIGHT, Target, hit, level_y, volume_at};
pub use gesture::{Grip, Outcome, VolumeEdit, toggle_key};
pub use pad::{Levels, Pad};
pub use placement::placement;
pub use snap::{Snap, on_frame};

pub static CATALOGS: &[(&str, &str)] = rikka_i18n::catalogs!();
