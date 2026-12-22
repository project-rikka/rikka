mod account;
mod bell;
mod cards;
mod comments;
mod controls;
mod desk;
mod downloads;
mod feeds;
mod keys;
mod nav;
mod now_playing;
mod pages;
mod pictures;
mod player;
mod search;
mod settings;
mod shorts;
mod sidebar;
mod surface;
mod translation;
mod tube;
mod watch;
mod wording;

use social_surface::{Context, Opened, Provider};
use youtube_library::Library;
use youtube_preferences::Preferences;

use crate::surface::SERVICE;
use crate::tube::{Folders, Tube};

pub static PROVIDER: Provider = Provider {
    catalogs: &[rikka_i18n::catalogs!()],
    open,
};

fn open(context: &Context) -> Opened {
    let folders = Folders {
        state: context.state().join(SERVICE.slug),
    };
    std::fs::create_dir_all(&folders.state)?;
    let library = Library::open(&folders.state);
    Ok(Box::new(Tube::new(
        context.opener(),
        folders,
        library,
        Preferences::open(),
        context.translations(),
    )))
}
