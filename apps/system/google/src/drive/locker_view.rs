use rikka_app::prelude::*;
use rikka_widgets::column;

use crate::desk::STAGE;
use crate::drive::DriveState;
use crate::drive::lockers::{Form, Purpose, Unlock};

const WIDTH: f32 = 440.0;
const PASSPHRASE: f32 = 280.0;
const KEY: &str = "google-drive-locker-form";

pub(super) fn locked_page(unlock: &Unlock) -> Element {
    let refused = unlock.refusal.is_some();
    status_page(MaterialSymbol::LOCK, tr!("google.drive.locker.needed"))
        .action(
            column! {
                text_field(&unlock.passphrase)
                    .secret(true)
                    .placeholder(tr!("google.drive.locker.passphrase"))
                    .error(refused)
                    .autofocus(true)
                    .enabled(!unlock.busy)
                    .on_submit(DriveState::unlock)
                    .width(PASSPHRASE);
                if let Some(refusal) = &unlock.refusal {
                    text(refusal.clone()).caption().danger();
                }
                match unlock.busy {
                    true => spinner().extent(Length::px(20.0)).any(),
                    false => button(text(tr!("google.drive.locker.unlock")))
                        .primary()
                        .on_press(DriveState::unlock)
                        .any(),
                };
            }
            .gap(Space::SNUG)
            .align_items(Align::Center),
        )
        .any()
}

pub(super) fn sheet(form: &Form) -> Vec<Element> {
    let (title, accept) = match form.purpose {
        Purpose::Create { .. } => (
            tr!("google.drive.locker.create-title"),
            tr!("google.drive.locker.create"),
        ),
        Purpose::Renew { .. } => (
            tr!("google.drive.locker.renew-title"),
            tr!("google.drive.locker.renew"),
        ),
    };
    let body = column! {
        match form.purpose {
            Purpose::Create { .. } => labeled(
                tr!("google.drive.locker.folder-name"),
                text_field(&form.name).autofocus(true).fill_width(),
            )
            .any(),
            Purpose::Renew { .. } => labeled(
                tr!("google.drive.locker.current"),
                text_field(&form.current)
                    .secret(true)
                    .autofocus(true)
                    .fill_width(),
            )
            .any(),
        };
        labeled(
            tr!("google.drive.locker.passphrase"),
            text_field(&form.passphrase).secret(true).fill_width(),
        );
        labeled(
            tr!("google.drive.locker.confirm"),
            text_field(&form.confirm)
                .secret(true)
                .on_submit(DriveState::submit_form)
                .fill_width(),
        );
        banner(tr!("google.drive.locker.warning").to_string())
            .symbol(MaterialSymbol::WARNING)
            .tint(palette().warning);
        if let Some(refusal) = &form.refusal {
            text(refusal.clone()).caption().danger();
        }
        if form.busy {
            spinner().extent(Length::px(18.0));
        }
    }
    .gap(Space::NORMAL)
    .fill_width();
    dialog(title, body)
        .cancel(tr!("google.cancel"), DriveState::cancel_form)
        .accept(accept, DriveState::submit_form)
        .width(WIDTH)
        .keyed((KEY, form.key))
        .centered_on(STAGE)
        .with_scrim()
}

fn labeled(label: Label, control: impl View) -> impl View {
    column! {
        text(label).caption().muted();
        control;
    }
    .gap(Space::TIGHT)
    .fill_width()
}
