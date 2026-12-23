use rikka_app::prelude::*;
use rikka_web::{PermissionRequest, WantedPermission};
use rikka_widgets::{column, row};

use crate::permissions::symbol;
use crate::requests::TabRequests;
use crate::shell::Shell;
use crate::widgets::glyph_button;
use browser_model::TabId;

const WIDTH: f32 = 340.0;
const GLYPH: f32 = 18.0;

impl Shell {
    fn answer_prompt(&mut self, tab: TabId, answer: fn(PermissionRequest)) {
        let prompt = self
            .browser()
            .page_services()
            .requests_mut()
            .edit_existing(tab)
            .and_then(|requests| requests.prompts.pop_front());
        if let Some(prompt) = prompt {
            answer(prompt);
        }
    }
}

fn wanted(permission: &WantedPermission) -> Element {
    row! {
        icon(symbol(&permission.name)).extent(Length::px(GLYPH)).color(palette().text_muted);
        text(permission.description.clone()).grow(1.0).min_width(0.0);
    }
    .gap(Space::SNUG)
    .align_items(Align::Center)
    .fill_width()
    .any()
}

fn answers(tab: TabId) -> impl View {
    let choice = move |label: Label, answer: fn(PermissionRequest)| {
        button(text(label))
            .small()
            .focusless()
            .on_press(move |shell: &mut Shell| shell.answer_prompt(tab, answer))
    };
    row! {
        spacer().grow(1.0);
        choice(tr!("browser.permission.block"), PermissionRequest::block).secondary();
        choice(tr!("browser.permission.allow-once"), PermissionRequest::allow_once).secondary();
        choice(tr!("browser.permission.allow"), PermissionRequest::allow).primary();
    }
    .gap(Space::SNUG)
    .fill_width()
}

pub(crate) fn prompt(tab_requests: &TabRequests, tab: TabId) -> Option<Element> {
    let request = tab_requests.prompts.front()?;
    let site = crate::address::display_address(&request.origin).host;
    let card = container(
        column! {
            row! {
                text(tr!("browser.permission.title", site = &site))
                    .label()
                    .semibold()
                    .grow(1.0)
                    .min_width(0.0);
                glyph_button(MaterialSymbol::CLOSE, 16.0)
                    .on_press(move |shell: &mut Shell| {
                        shell.answer_prompt(tab, PermissionRequest::dismiss)
                    });
            }
            .gap(Space::SNUG)
            .align_items(Align::Center)
            .fill_width();
            column_of(request.permissions.iter().map(wanted))
                .gap(Space::TIGHT)
                .fill_width();
            answers(tab);
        }
        .gap(Space::NORMAL)
        .fill_width(),
    )
    .padding(Inset::all(Space::NORMAL))
    .background(palette().surface)
    .border(1.0, palette().outline.with_alpha(0.6))
    .radius(Corner::Panel)
    .width(WIDTH);
    Some(
        card.build()
            .keyed(("rikka-browser-prompt", tab))
            .transition(pop()),
    )
}
