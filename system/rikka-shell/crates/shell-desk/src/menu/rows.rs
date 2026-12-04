use rikka_ui::{Label, MaterialSymbol, tr};
use rikka_widgets::{MenuItem, menu_item, menu_separator};

use crate::menu::flyout::Flyout;

#[must_use]
pub(crate) fn rows(on_widget: bool) -> Vec<MenuItem> {
    let mut rows = vec![command(
        tr!("shell.desk.menu.edit"),
        MaterialSymbol::DASHBOARD_CUSTOMIZE,
        Flyout::edit,
    )];
    if on_widget {
        rows.push(command(
            tr!("shell.desk.menu.remove"),
            MaterialSymbol::DELETE,
            Flyout::remove,
        ));
    }
    rows.push(menu_separator());
    rows.push(command(
        tr!("shell.desk.menu.wallpaper"),
        MaterialSymbol::WALLPAPER,
        Flyout::change_wallpaper,
    ));
    rows.push(command(
        tr!("shell.desk.menu.settings"),
        MaterialSymbol::DISPLAY_SETTINGS,
        Flyout::open_settings,
    ));
    rows
}

fn command(label: Label, symbol: MaterialSymbol, act: fn(&mut Flyout)) -> MenuItem {
    menu_item(label).icon(symbol).on_press(act)
}
