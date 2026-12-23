use rikka_app::prelude::*;
use rikka_web::SignIn;
use rikka_widgets::{column, row};

use crate::requests::sheets::framed;
use crate::shell::Shell;
use crate::widgets::confirm_keys;
use browser_model::TabId;

#[derive(Debug)]
pub(crate) struct Signing {
    pub(crate) request: SignIn,
    user: TextDocument,
    password: TextDocument,
}

impl Signing {
    fn new(request: SignIn) -> Signing {
        Signing {
            request,
            user: TextDocument::new(""),
            password: TextDocument::new(""),
        }
    }
}

impl Shell {
    pub(crate) fn sign_in_asked(&mut self, tab: TabId, request: SignIn) {
        let replaced = self
            .browser()
            .page_services()
            .requests_mut()
            .edit(tab)
            .signing
            .replace(Signing::new(request));
        drop(replaced);
    }

    pub(crate) fn answer_sign_in(&mut self, tab: TabId, answered: bool) {
        let Some(signing) = self
            .browser()
            .page_services()
            .requests_mut()
            .edit_existing(tab)
            .and_then(|requests| requests.signing.take())
        else {
            return;
        };
        if !answered {
            return;
        }
        let (user, password) = (signing.user.text(), signing.password.text());
        signing.request.submit(user, password);
    }
}

fn place(origin: &str) -> String {
    origin
        .split_once("://")
        .map_or(origin, |(_, place)| place)
        .to_owned()
}

pub(crate) fn card(signing: &Signing, tab: TabId) -> Element {
    let request = &signing.request;
    let title = match request.proxy {
        true => tr!("browser.sign-in.proxy-title"),
        false => tr!("browser.sign-in.title"),
    };
    let realm = request.realm.clone();
    let card = framed(
        column! {
            text(title).label().semibold();
            text(place(&request.origin)).caption().muted();
            (!realm.is_empty()).then(|| text(realm).caption().muted());
            request.insecure.then(|| {
                text(tr!("browser.sign-in.insecure"))
                    .caption()
                    .color(palette().danger)
            });
            text_field(&signing.user)
                .placeholder(tr!("browser.sign-in.user"))
                .claims_focus(true)
                .on_submit(move |shell: &mut Shell| shell.answer_sign_in(tab, true))
                .fill_width();
            text_field(&signing.password)
                .placeholder(tr!("browser.sign-in.password"))
                .secret(true)
                .on_submit(move |shell: &mut Shell| shell.answer_sign_in(tab, true))
                .fill_width();
            row! {
                spacer().grow(1.0);
                button(text(tr!("browser.dialog.cancel")))
                    .secondary()
                    .on_press(move |shell: &mut Shell| shell.answer_sign_in(tab, false));
                button(text(tr!("browser.sign-in.sign-in")))
                    .primary()
                    .on_press(move |shell: &mut Shell| shell.answer_sign_in(tab, true));
            }
            .gap(Space::SNUG)
            .fill_width();
        }
        .gap(Space::NORMAL)
        .fill_width(),
    );
    confirm_keys(
        card,
        move |shell: &mut Shell| shell.answer_sign_in(tab, true),
        move |shell: &mut Shell| shell.answer_sign_in(tab, false),
    )
}
