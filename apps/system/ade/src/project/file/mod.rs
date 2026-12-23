mod pane;
mod preview;
pub(in crate::project) mod state;
mod strip;

pub(crate) use preview::TabId;
pub(crate) use state::Viewer;

pub(super) use pane::view as page;
