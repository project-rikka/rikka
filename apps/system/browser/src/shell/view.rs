use rikka_app::prelude::*;
use rikka_widgets::row;

use crate::menus::{self, Menus};
use crate::shell::Shell;

pub(crate) fn view(shell: &Shell) -> Element {
    if shell.little() {
        return crate::little::view(shell);
    }
    let body = row! {
        component(|shell: &Shell| shell, crate::overlays::sidebar);
        component(|shell: &Shell| shell, crate::corners::page)
            .grow(1.0)
            .fill_height();
    }
    .fill();
    let layers = column_of([
        body.any(),
        component(|shell: &Shell| shell, crate::sidebar::naming),
        component(|shell: &Shell| shell, menus::view),
        component(|shell: &Shell| shell, crate::overlays::view),
        component(
            |bar: &crate::command_bar::CommandBar| bar,
            crate::command_bar::view,
        ),
    ])
    .fill();
    context_request(layers, |menus: &mut Menus, at: Point| menus.open_at(at))
        .fill()
        .build()
}
