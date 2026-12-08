use installer_core::{Strength, Topic};
use rikka_app::prelude::*;
use rikka_widgets::{column, row};

use crate::installer::Installer;
use crate::view::fields;
use crate::wording;

const METER_WIDTH: f32 = 160.0;

pub(super) fn page(installer: &Installer) -> impl View {
    let forms = installer.forms();
    let answers = installer.answers();
    let root = answers.set_root_password.then(|| {
        row! {
            fields::labeled(
                tr!("installer.account.root-password"),
                fields::secret_input(installer, &forms.root_password).fill_width(),
                fields::problem(installer, Topic::RootPassword),
            )
            .grow(1.0);
            fields::labeled(
                tr!("installer.account.confirm"),
                fields::secret_input(installer, &forms.root_password_confirm).fill_width(),
                fields::problem(installer, Topic::RootPasswordConfirm),
            )
            .grow(1.0);
        }
        .gap(Space::SNUG)
        .fill_width()
    });
    scrollable(
        column! {
            fields::labeled(
                tr!("installer.account.full-name"),
                fields::text_input(&forms.full_name)
                    .placeholder(tr!("installer.account.full-name-placeholder"))
                    .autofocus(true)
                    .fill_width(),
                None,
            )
            .fill_width();
            row! {
                fields::labeled(
                    tr!("installer.account.username"),
                    fields::text_input(&forms.username).placeholder("rikka").fill_width(),
                    fields::problem(installer, Topic::Username),
                )
                .grow(1.0);
                fields::labeled(
                    tr!("installer.account.hostname"),
                    fields::text_input(&forms.hostname).placeholder("rikka-pc").fill_width(),
                    fields::problem(installer, Topic::Hostname),
                )
                .grow(1.0);
            }
            .gap(Space::SNUG)
            .fill_width();
            row! {
                fields::labeled(
                    tr!("installer.account.password"),
                    fields::secret_input(installer, &forms.password).fill_width(),
                    fields::problem(installer, Topic::Password),
                )
                .grow(1.0);
                fields::labeled(
                    tr!("installer.account.confirm"),
                    fields::secret_input(installer, &forms.password_confirm)
                        .trailing(fields::reveal(installer))
                        .on_submit(Installer::next)
                        .fill_width(),
                    fields::problem(installer, Topic::PasswordConfirm),
                )
                .grow(1.0);
            }
            .gap(Space::SNUG)
            .align_items(Align::Start)
            .fill_width();
            meter(answers.password.as_str());
            text(tr!("installer.account.admin")).caption().muted();
            fields::toggle(
                tr!("installer.account.root"),
                Some(tr!("installer.account.root-detail")),
                answers.set_root_password,
                Installer::root_password,
            );
            collapsible(root).fill_width();
        }
        .gap(Space::ROOMY)
        .fill_width(),
    )
    .fill()
}

fn meter(password: &str) -> impl View {
    let shown = (!password.is_empty()).then(|| {
        let strength = Strength::measure(password);
        let (value, color) = match strength {
            Strength::Weak => (0.25, palette().danger),
            Strength::Fair => (0.5, palette().warning),
            Strength::Good => (0.75, palette().accent),
            Strength::Strong => (1.0, palette().success),
        };
        row! {
            progress(value).color(color).width(Length::px(METER_WIDTH));
            motion::roll(
                ("installer-strength", strength as u8),
                text(wording::strength(strength)).caption().color(color),
            );
        }
        .gap(Space::SNUG)
        .align_items(Align::Center)
    });
    collapsible(shown).fill_width()
}
