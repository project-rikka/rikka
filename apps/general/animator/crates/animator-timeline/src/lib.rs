mod dope;
mod layout;
mod playhead;
mod readout;
mod state;
mod wording;

pub use dope::{Dope, Names, paint_ruler, paint_selection};
pub use layout::{Axis as ScrollAxis, Geometry, NAMES_WIDTH, RULER_HEIGHT, SCROLLBAR_SIZE};
pub use playhead::playhead;
pub use readout::{Readout, WIDTH as READOUT_WIDTH};
pub use state::Timeline;

pub static CATALOGS: &[(&str, &str)] = rikka_i18n::catalogs!();
