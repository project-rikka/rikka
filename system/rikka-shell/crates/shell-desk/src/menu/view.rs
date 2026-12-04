use rikka_ui::{Element, View};
use shell_kit::popup_menu;

use crate::menu::flyout::Flyout;
use crate::menu::rows::rows;

#[must_use]
pub(crate) fn view(flyout: &Flyout) -> Element {
    popup_menu(rows(flyout.on_widget()), Flyout::dismiss)
        .beside(flyout.aim())
        .on_reopen(Flyout::reopen)
        .build()
}
