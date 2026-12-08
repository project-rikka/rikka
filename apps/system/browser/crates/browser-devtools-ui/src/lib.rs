mod accessibility;
mod application;
mod console;
mod debugger;
mod dock;
mod inspector;
mod live;
mod memory;
mod network;
mod panel;
mod performance;
mod preferences;
mod relay;
mod responsive;
mod save;
mod settings;
mod storage;
mod style_editor;
mod toolbox;
mod widgets;

pub use dock::{Dock, Host, Placement, Request, ToolboxKey, detached, docked, responsive};
pub use panel::Panel;
pub use preferences::Preferences;
pub use toolbox::Toolbox;

pub static CATALOGS: &[(&str, &str)] = rikka_i18n::catalogs!();
