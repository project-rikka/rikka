mod account_menu;
mod channels;
mod directs;
mod header;
mod rows;
mod user_panel;

use discord_core::{RailItem, SpaceId};
use rikka_app::prelude::*;
use rikka_widgets::column;

use crate::account::Scope;
use crate::chat::Chat;
pub(crate) use rows::kind_symbol;

pub(crate) const WIDTH: f32 = 240.0;
const HOME: usize = 0;
const SPACES: usize = 1;

#[derive(State)]
pub(crate) struct Sidebar {
    #[untracked]
    search: TextDocument,
    query: Tracked<String>,
    menu_open: Tracked<bool>,
}

impl Sidebar {
    pub(crate) fn new() -> Sidebar {
        Sidebar {
            search: TextDocument::new(""),
            query: Tracked::new(String::new()),
            menu_open: Tracked::new(false),
        }
    }

    pub(crate) fn search(&self) -> &TextDocument {
        &self.search
    }

    pub(crate) fn query(&self) -> &str {
        &self.query
    }

    pub(crate) fn menu_open(&self) -> bool {
        *self.menu_open
    }

    pub(crate) fn searched(&mut self) {
        let query = self.search.text().trim().to_lowercase();
        self.query.set(query);
    }

    pub(crate) fn toggle_menu(&mut self) {
        let open = !*self.menu_open;
        self.menu_open.set(open);
    }

    pub(crate) fn close_menu(&mut self) {
        self.menu_open.set(false);
    }
}

impl std::fmt::Debug for Sidebar {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Sidebar")
            .field("query", &*self.query)
            .field("menu_open", &*self.menu_open)
            .finish_non_exhaustive()
    }
}

fn position_of(chat: &Chat, space: &SpaceId) -> usize {
    let Some(linked) = chat.current() else {
        return 0;
    };
    let mut before = 0;
    for item in linked.rail() {
        match item {
            RailItem::Space(known) => {
                if known.id == *space {
                    return before;
                }
                before += 1;
            }
            RailItem::Folder { spaces, .. } => {
                if let Some(inside) = spaces.iter().position(|known| known.id == *space) {
                    return before + inside;
                }
                before += spaces.len();
            }
        }
    }
    0
}

pub(crate) fn view(chat: &Chat) -> impl View {
    let scope = chat.current().map(|linked| linked.location().scope.clone());
    let header = header::area(scope.as_ref());
    let (at, shown, body) = match scope {
        Some(Scope::Space(space)) => (
            (SPACES, position_of(chat, &space)),
            Some(space),
            component_with(|chat: &Chat| chat, space, channels::view).any(),
        ),
        _ => (
            (HOME, 0),
            None,
            component(|chat: &Chat| chat, directs::view).any(),
        ),
    };
    let body = page_stack(at, body).named(shown).grow(1.0).fill_width();
    column! {
        header;
        body;
        component(|chat: &Chat| chat, crate::voice::panel_view);
        component(|chat: &Chat| chat, user_panel::view);
    }
    .width(WIDTH)
    .fill_height()
    .background(palette().surface)
}
