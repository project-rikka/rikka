use rikka_app::prelude::*;
use rikka_widgets::row;

use crate::content;
use crate::menus::{self, Menus};
use crate::shell::Shell;
use crate::site_info::{self, security_glyph};
use crate::widgets::favicon;

const GLYPH: f32 = 15.0;
const TOOL: f32 = 18.0;
const DEVTOOLS: &str = "devtools://";

pub(crate) fn view(_: &Shell) -> Element {
    let layers = column_of([
        content::column().fill().any(),
        component(|shell: &Shell| shell, menus::view),
        component(|shell: &Shell| shell, crate::overlays::view),
    ])
    .fill();
    context_request(layers, |menus: &mut Menus, at: Point| menus.open_at(at))
        .fill()
        .build()
}

pub(crate) fn caption_bar(_: &Shell) -> Option<CaptionBar> {
    Some(
        caption()
            .leading(component(|shell: &Shell| shell, site))
            .fill(spacer().fill_width())
            .trailing(component(|shell: &Shell| shell, tools))
            .into(),
    )
}

fn site(shell: &Shell) -> Element {
    let model = shell.model();
    let Some(tab_entry) = model.active(shell.id()) else {
        return Element::empty();
    };
    if tab_entry.meta.url.starts_with(DEVTOOLS) {
        return container(text((*tab_entry.meta.title).clone()).label().no_wrap())
            .padding(Inset::xy(Space::SNUG, Space::NONE))
            .any();
    }
    let (symbol, tint) = security_glyph(&tab_entry.meta.security);
    let shown = crate::address::display_address(&tab_entry.meta.url);
    let web = browser_pages::web_host(&tab_entry.meta.url).is_some();
    let capture = *tab_entry.meta.capture;
    row! {
        favicon(tab_entry.meta.favicon.as_ref(), MaterialSymbol::PUBLIC, GLYPH);
        site_info::badge(symbol, tint, web);
        site_info::capturing(capture);
        text(shown.host).label().no_wrap();
        text(shown.rest).label().muted().no_wrap().shrink(1.0).min_width(0.0);
    }
    .gap(Space::TIGHT)
    .align_items(Align::Center)
    .padding(Inset::xy(Space::SNUG, Space::NONE))
    .any()
}

fn tools(shell: &Shell) -> Element {
    let model = shell.model();
    let Some(tab_entry) = model
        .active(shell.id())
        .filter(|tab_entry| !tab_entry.meta.url.starts_with(DEVTOOLS))
    else {
        return Element::empty();
    };
    let loading = *tab_entry.meta.loading;
    drop(model);
    let reload = match loading {
        true => button(icon(MaterialSymbol::CLOSE).extent(Length::px(TOOL)))
            .on_press(|shell: &mut Shell| shell.stop()),
        false => button(icon(MaterialSymbol::REFRESH).extent(Length::px(TOOL)))
            .on_press(|shell: &mut Shell| shell.reload(false)),
    };
    row! {
        reload.ghost().icon_only().small().focusless();
        component(|shell: &Shell| shell, crate::downloads::button);
        button(
            row! {
                icon(MaterialSymbol::OPEN_IN_BROWSER).extent(Length::px(16.0));
                text(tr!("browser.little.open-in-browser")).label();
            }
            .gap(Space::TIGHT)
            .align_items(Align::Center),
        )
        .ghost()
        .small()
        .focusless()
        .on_press(|shell: &mut Shell| shell.move_into_browser());
    }
    .gap(Space::HAIR)
    .align_items(Align::Center)
    .any()
}
