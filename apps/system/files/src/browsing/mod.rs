mod commands;
pub(crate) mod items;
pub(crate) mod jobs;
pub(crate) mod keys;
pub(crate) mod menus;
pub(crate) mod sheets;
mod undo;

use crate::services::Services;
use crate::tab::Tab;

pub(crate) use commands::{Commands, Elevation};
pub(crate) use jobs::{After, Asking, Finished, Jobs};
pub(crate) use menus::{Menu, Menus, Rows};
pub(crate) use sheets::Sheet;

pub(crate) trait Browsing: Sized + 'static {
    fn services(&self) -> &Services;

    fn tab(&self) -> &Tab;

    fn browsed(&mut self) -> (&mut Tab, &Services);

    fn tab_by_id(&mut self, id: u64) -> Option<&mut Tab>;

    fn jobs(&self) -> &Jobs;

    fn jobs_mut(&mut self) -> &mut Jobs;

    fn sheet(&self) -> Option<&Sheet>;

    fn show_sheet(&mut self, sheet: Sheet);

    fn close_sheet(&mut self);

    fn fail(&mut self, reason: String);

    fn refresh(&mut self);

    fn tab_mut(&mut self) -> &mut Tab {
        self.browsed().0
    }
}
