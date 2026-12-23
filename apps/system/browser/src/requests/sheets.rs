use rikka_app::prelude::*;
use rikka_format::truncate;
use rikka_web::{Dialog, DialogKind};
use rikka_widgets::{column, row};

use crate::requests::{TabRequests, signing};
use crate::shell::Shell;
use crate::widgets::confirm_keys;
use browser_model::TabId;

const WIDTH: f32 = 420.0;
const TOP: f32 = 24.0;
const LONGEST: usize = 4000;

impl TabRequests {
    pub(super) fn prepare_dialog(&mut self) {
        let text = self
            .dialogs
            .front()
            .map(|dialog| dialog.default_text.clone())
            .unwrap_or_default();
        self.answer.reset(text);
        self.answer.select_all();
    }
}

impl Shell {
    pub(crate) fn dialog_arrived(&mut self, tab: TabId, dialog: Dialog) {
        let page_services = self.browser().page_services();
        let mut requests = page_services.requests_mut();
        let tab_requests = requests.edit(tab);
        tab_requests.dialogs.push_back(dialog);
        if tab_requests.dialogs.len() == 1 {
            tab_requests.prepare_dialog();
        }
    }

    pub(crate) fn answer_dialog(&mut self, tab: TabId, accepted: bool) {
        let page_services = self.browser().page_services();
        let mut requests = page_services.requests_mut();
        let Some(tab_requests) = requests.edit_existing(tab) else {
            return;
        };
        let typed = tab_requests.answer.text();
        let Some(dialog) = tab_requests.dialogs.pop_front() else {
            return;
        };
        tab_requests.prepare_dialog();
        match accepted {
            true => dialog.accept(typed),
            false => dialog.dismiss(),
        }
    }
}

pub(crate) fn sheet(tab_requests: &TabRequests, tab: TabId, site: &str) -> Option<Element> {
    if let Some(dialog) = tab_requests.dialogs.front() {
        return Some(scrimmed(dialog_card(tab_requests, dialog, tab, site)));
    }
    tab_requests
        .signing
        .as_ref()
        .map(|signing| scrimmed(signing::card(signing, tab)))
}

pub(crate) fn scrimmed(card: Element) -> Element {
    column_of(vec![scrim().build(), card])
        .align_items(Align::Center)
        .padding(Inset::edges(
            TOP,
            Space::NORMAL,
            Space::NORMAL,
            Space::NORMAL,
        ))
        .position(0.0, 0.0)
        .fill()
        .transition(fade())
}

pub(crate) fn framed(content: impl View) -> impl View {
    container(content)
        .padding(Inset::all(Space::WIDE))
        .background(palette().surface)
        .border(1.0, palette().outline.with_alpha(0.6))
        .radius(Corner::Panel)
        .width(WIDTH)
}

struct Shape {
    title: Label,
    message: String,
    accept: Label,
    cancel: Option<Label>,
}

fn shape(dialog: &Dialog, site: &str) -> Shape {
    let said = |cancel: Option<Label>| Shape {
        title: tr!("browser.dialog.says", site = site),
        message: truncate(&dialog.message, LONGEST).into_owned(),
        accept: tr!("browser.dialog.ok"),
        cancel,
    };
    let unsaved = |title: Label, accept: Label| Shape {
        title,
        message: tr!("browser.dialog.leave-message").to_string(),
        accept,
        cancel: Some(tr!("browser.dialog.stay")),
    };
    match dialog.kind {
        DialogKind::Alert => said(None),
        DialogKind::Confirm | DialogKind::Prompt => said(Some(tr!("browser.dialog.cancel"))),
        DialogKind::Leave => unsaved(
            tr!("browser.dialog.leave-title"),
            tr!("browser.dialog.leave"),
        ),
        DialogKind::Reload => unsaved(
            tr!("browser.dialog.reload-title"),
            tr!("browser.dialog.reload"),
        ),
    }
}

fn dialog_card(tab_requests: &TabRequests, dialog: &Dialog, tab: TabId, site: &str) -> Element {
    let Shape {
        title,
        message,
        accept,
        cancel,
    } = shape(dialog, site);
    let field = (dialog.kind == DialogKind::Prompt).then(|| {
        text_field(&tab_requests.answer)
            .claims_focus(true)
            .on_submit(move |shell: &mut Shell| shell.answer_dialog(tab, true))
            .fill_width()
    });
    let buttons = row! {
        spacer().grow(1.0);
        cancel.map(|label| {
            button(text(label))
                .secondary()
                .on_press(move |shell: &mut Shell| shell.answer_dialog(tab, false))
        });
        button(text(accept))
            .primary()
            .on_press(move |shell: &mut Shell| shell.answer_dialog(tab, true));
    }
    .gap(Space::SNUG)
    .fill_width();
    let card = framed(
        column! {
            text(title).label().semibold();
            (!message.is_empty()).then(|| text(message).fill_width());
            field;
            buttons;
        }
        .gap(Space::NORMAL)
        .fill_width(),
    );
    confirm_keys(
        card,
        move |shell: &mut Shell| shell.answer_dialog(tab, true),
        move |shell: &mut Shell| shell.answer_dialog(tab, false),
    )
}
