use rikka_ui::{Element, View};
use rikka_widgets::spacer;
use shell_kit::popup_menu;

use crate::tasks::menu::flyout::Flyout;
use crate::tasks::menu::rows::rows;

#[must_use]
pub(crate) fn view(flyout: &Flyout) -> Element {
    let Some(request) = flyout.request() else {
        return spacer().build();
    };
    popup_menu(rows(request), Flyout::dismiss)
        .opening(request.at, request.toward())
        .build()
}
