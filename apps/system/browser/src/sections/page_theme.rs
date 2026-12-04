use rikka_app::prelude::*;
use rikka_widgets::{column, row};

use crate::shell::Shell;

const GLYPH: f32 = 16.0;

pub(crate) fn view(shell: &Shell) -> Element {
    let preferences = shell.browser().preferences();
    let on = preferences.page_theme();
    let kept = preferences.page_theme_exceptions();
    section(
        tr!("browser.page-theme.title"),
        column! {
            field(
                tr!("browser.page-theme.follow"),
                switch(on).on_toggle(|shell: &mut Shell, on: bool| {
                    motion::reshape();
                    shell.browser().set_page_theme(on);
                }),
            );
            collapsible(on.then(|| kept_sites(kept))).fill_width();
        }
        .gap(Space::NORMAL)
        .fill_width(),
    )
    .any()
}

fn kept_sites(sites: Vec<String>) -> Element {
    let list = match sites.is_empty() {
        true => motion::swap("none", text(tr!("browser.page-theme.none")).muted()),
        false => motion::swap(
            "list",
            column_of(sites.into_iter().map(kept_site))
                .gap(Space::TIGHT)
                .fill_width(),
        ),
    };
    column! {
        text(tr!("browser.page-theme.kept")).caption().muted();
        list;
    }
    .gap(Space::SNUG)
    .fill_width()
    .any()
}

fn kept_site(site: String) -> Element {
    let restored = site.clone();
    row! {
        icon(MaterialSymbol::PUBLIC).extent(Length::px(GLYPH)).color(palette().text_muted);
        text(site.clone()).label().no_wrap().grow(1.0).min_width(0.0);
        button(icon(MaterialSymbol::CLOSE).extent(Length::px(GLYPH)))
            .ghost()
            .icon_only()
            .small()
            .on_press(move |shell: &mut Shell| {
                motion::reshape();
                shell.browser().set_page_theme_exception(&restored, false);
            });
    }
    .gap(Space::SNUG)
    .align_items(Align::Center)
    .fill_width()
    .build()
    .keyed(site)
    .transition(fade() + offset(0.0, -8.0))
}
