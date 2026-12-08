use crate::dock::Placement;
use crate::panel::Panel;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Preferences {
    pub placement: Placement,
    pub panel: Panel,
    pub size: f32,
    pub split_console: bool,
    pub persist_logs: bool,
    pub disable_cache: bool,
    pub timestamps: bool,
    pub indent: u32,
}
