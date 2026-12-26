mod act;
mod agent_folder;
mod assembly;
mod attaching;
mod browsing;
mod catalogs;
mod chat;
mod composer;
mod explorer;
mod file;
mod git;
mod glyph;
mod handle;
mod hub;
mod live;
mod machine;
mod machine_input;
mod outside;
mod palette;
mod places;
mod runner;
mod runners;
mod screens;
mod shelf;
mod sidebar;
mod state;
mod tab;
mod terminal;
mod terminals;
mod threads;
mod tool_call;
mod view;
mod workspace;
mod worktree;

use std::time::Duration;

use rikka_app::prelude::*;

pub(crate) const QUIET: Duration = Duration::from_millis(400);

pub(crate) use handle::ProjectHandle;
pub(crate) use hub::{hub, titled};
pub(crate) use screens::CANVAS;
pub(crate) use sidebar::toggle as sidebar_toggle;
pub(crate) use state::{Project, glance};
pub(crate) use view::{heading, place, tool_details_toggle, view};
