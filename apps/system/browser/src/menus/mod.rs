mod items;
mod state;

pub(crate) use items::{Entries, profile_name, space_name};
pub(crate) use state::{Menus, Subject};

use rikka_app::prelude::*;

use crate::shell::Shell;
use crate::widgets::presence;

const MENU: &str = "rikka-browser-menu";

pub(crate) fn main_items(private: bool) -> Vec<MenuItem> {
    items::main(private).finish().0
}

pub(crate) fn clear_history_items() -> Vec<MenuItem> {
    items::clear_history().finish().0
}

pub(crate) fn view(shell: &Shell) -> Element {
    presence(panel(shell))
}

fn panel(shell: &Shell) -> Option<Element> {
    let shown = shell.menus().shown()?;
    let model = shell.model();
    let window = shell.id();
    let entries = match shown.subject {
        Subject::Tab(tab) => items::tab(&model, window, tab),
        Subject::Pin(pin) => items::pin(&model, window, pin),
        Subject::Folder(folder) => items::folder(&model, folder),
        Subject::Favorite(favorite) => items::favorite(&model, window, favorite),
        Subject::TopSite(place) => crate::home::top_site_menu(shell, place),
        Subject::Space(space) => items::space(&model, space),
        Subject::Back => items::history(&model, window, false),
        Subject::Forward => items::history(&model, window, true),
        Subject::Split => crate::split::split_menu(&model, window),
    };
    let (items, branches) = entries.finish();
    if items.is_empty() {
        return None;
    }
    Some(
        menu()
            .items(items)
            .on_activate(move |menus: &mut Menus, index: usize| {
                if !branches.get(index).copied().unwrap_or(false) {
                    menus.close();
                }
            })
            .on_dismiss(|menus: &mut Menus| menus.close())
            .build()
            .keyed((MENU, shown.key))
            .anchored(shown.anchor),
    )
}
