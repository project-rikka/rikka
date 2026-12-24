use ade_web::{Error, SearchKey, Web};
use rikka_app::prelude::*;
use rikka_widgets::{column, row};

use crate::notice::notice;

const DASHBOARD: &str = "https://api-dashboard.search.brave.com/app/keys";
const KEY: &str = "ade.settings.web-search.key";
const GLYPH: f32 = 18.0;

#[derive(Debug, State)]
pub(crate) struct WebSearch {
    web: Web,
    typed: TextDocument,
    revealed: bool,
    is_kept: bool,
    standing: Standing,
}

#[derive(Debug, PartialEq, Eq, Hash)]
enum Standing {
    Unread,
    Settled,
    Checking,
    Refused,
    Unsaved(String),
    Unreadable(String),
}

impl WebSearch {
    pub(crate) fn new(web: Web) -> WebSearch {
        WebSearch {
            web,
            typed: TextDocument::new(""),
            revealed: false,
            is_kept: false,
            standing: Standing::Unread,
        }
    }

    pub(crate) fn read(&mut self) {
        spawn_keyed(
            KEY,
            SearchKey::is_kept(),
            |search: &mut WebSearch, kept: Result<bool, Error>| {
                motion::reshape();
                match kept {
                    Ok(is_kept) => {
                        search.is_kept = is_kept;
                        search.standing = Standing::Settled;
                    }
                    Err(error) => search.standing = Standing::Unreadable(error.to_string()),
                }
            },
        );
    }

    fn save(&mut self) {
        let Some(key) = SearchKey::new(&self.typed.text()) else {
            return;
        };
        motion::reshape();
        self.standing = Standing::Checking;
        let web = self.web.clone();
        spawn_keyed(
            KEY,
            async move {
                web.check(&key).await?;
                key.keep().await
            },
            |search: &mut WebSearch, kept: Result<(), Error>| {
                motion::reshape();
                search.standing = match kept {
                    Ok(()) => {
                        search.is_kept = true;
                        search.typed.set_text("");
                        search.revealed = false;
                        Standing::Settled
                    }
                    Err(Error::KeyRefused) => Standing::Refused,
                    Err(error) => Standing::Unsaved(error.to_string()),
                };
            },
        );
    }

    fn remove(&mut self) {
        spawn_keyed(
            KEY,
            SearchKey::forget(),
            |search: &mut WebSearch, forgotten: Result<(), Error>| {
                motion::reshape();
                search.standing = match forgotten {
                    Ok(()) => {
                        search.is_kept = false;
                        Standing::Settled
                    }
                    Err(error) => Standing::Unsaved(error.to_string()),
                };
            },
        );
    }

    fn reveal(&mut self) {
        self.revealed = !self.revealed;
    }
}

pub(crate) fn view(search: &WebSearch) -> impl View {
    section(
        tr!("ade.settings.web-search.key"),
        column! {
            field(search);
            row! {
                container(motion::swap((&search.standing, search.is_kept), standing(search))).grow(1.0);
                button(tr!("ade.settings.web-search.get"))
                    .ghost()
                    .small()
                    .on_press(|| {
                        if let Err(error) = rikka_open::open_link(DASHBOARD) {
                            tracing::warn!(%error, "failed to open Brave's dashboard");
                        }
                    });
                if search.is_kept {
                    button(tr!("ade.settings.web-search.remove"))
                        .ghost()
                        .small()
                        .on_press(WebSearch::remove);
                }
                button(tr!("ade.settings.web-search.save"))
                    .small()
                    .primary()
                    .enabled(!search.typed.is_empty() && search.standing != Standing::Checking)
                    .on_press(WebSearch::save);
            }
            .gap(Space::SNUG)
            .align_items(Align::Center)
            .fill_width();
        }
        .gap(Space::SNUG)
        .fill_width(),
    )
}

fn field(search: &WebSearch) -> impl View {
    let field = text_field(&search.typed)
        .placeholder(match search.is_kept {
            true => tr!("ade.settings.web-search.replace"),
            false => tr!("ade.settings.web-search.placeholder"),
        })
        .on_change(|| {})
        .on_submit(WebSearch::save);
    revealable(field, search.revealed, WebSearch::reveal)
}

fn standing(search: &WebSearch) -> Element {
    let palette = palette();
    let said =
        |symbol: MaterialSymbol, message: Label, color: Color| notice(symbol, message, color).any();
    match &search.standing {
        Standing::Unread => spacer().any(),
        Standing::Checking => row! {
            spinner().extent(Length::px(GLYPH));
            text(tr!("ade.settings.web-search.checking")).caption().muted();
        }
        .gap(Space::SNUG)
        .align_items(Align::Center)
        .any(),
        Standing::Settled if search.is_kept => said(
            MaterialSymbol::CHECK_CIRCLE,
            tr!("ade.settings.web-search.kept"),
            palette.accent,
        ),
        Standing::Settled => said(
            MaterialSymbol::INFO,
            tr!("ade.settings.web-search.missing"),
            palette.text_muted,
        ),
        Standing::Refused => said(
            MaterialSymbol::ERROR,
            tr!("ade.settings.web-search.refused"),
            palette.danger,
        ),
        Standing::Unsaved(reason) => said(
            MaterialSymbol::ERROR,
            tr!("ade.settings.web-search.failed", reason = reason.as_str()),
            palette.danger,
        ),
        Standing::Unreadable(reason) => said(
            MaterialSymbol::ERROR,
            tr!(
                "ade.settings.web-search.unreadable",
                reason = reason.as_str()
            ),
            palette.danger,
        ),
    }
}
