pub mod account_menu;
pub mod channels;
pub mod directs;
pub mod header;
pub mod rows;
pub mod user_panel;

use discord_core::{RailItem, SpaceId};
use discord_hub::account::Scope;
use discord_hub::chat::Chat;
use discord_hub::sidebar::WIDTH;
use rikka_app::prelude::*;
use rikka_widgets::column;

const HOME: usize = 0;
const SPACES: usize = 1;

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

pub fn view(chat: &Chat) -> impl View {
    let scope = chat.current().map(|_| chat.location().scope);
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
        component(|chat: &Chat| chat, crate::voice::panel::view);
        component(|chat: &Chat| chat, user_panel::view);
    }
    .width(WIDTH)
    .fill_height()
    .background(palette().background)
}
