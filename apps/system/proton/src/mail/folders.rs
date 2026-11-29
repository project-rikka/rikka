use std::sync::Arc;

use proton_mailbox::{Folder, Kind};
use rikka_app::prelude::*;
use rikka_proton_mail::LabelId;
use rikka_ui::hash_of;
use rikka_widgets::{column, row};

use crate::mail::Mail;
use crate::{pane, wording};

const LEAF: f32 = 32.0;

pub(crate) fn view(mail: &Mail) -> impl View {
    let folders = Arc::clone(mail.mailbox().folders());
    let named = Arc::clone(&folders);
    let chosen = mail.folder_at();

    column! {
        container(
            button(
                row! {
                    icon(MaterialSymbol::EDIT_SQUARE).extent(Length::px(16.0));
                    text(tr!("proton.mail.write")).no_wrap();
                }
                .gap(Space::SNUG)
                .align_items(Align::Center),
            )
            .primary()
            .on_press(|mail: &mut Mail| mail.write())
            .fill_width(),
        )
        .padding(Inset::xy(12.0, 12.0))
        .fill_width();
        lazy_column(folders.len(), move |slot| {
            leaf(&folders[slot.index], slot.selected).height(LEAF)
        })
        .uniform(LEAF)
        .gap(Space::HAIR)
        .padding(Inset::xy(8.0, 0.0))
        .selected(chosen)
        .lit(true)
        .named(move |at| hash_of(&named[at].id))
        .on_select(|mail: &mut Mail, at: usize| mail.show_at(at))
        .grow(1.0)
        .fill_width();
    }
    .width(pane::SIDEBAR)
    .fill_height()
}

fn leaf(folder: &Folder, chosen: bool) -> Container {
    let tint = match chosen {
        true => palette().accent,
        false => palette().text,
    };
    let unread = usize::try_from(folder.unread).unwrap_or_default();

    container(
        row! {
            spacer().width(f32::from(u8::try_from(folder.depth).unwrap_or(0)) * 12.0);
            icon(symbol(folder.kind)).extent(Length::px(16.0)).color(tint);
            text(named(folder)).label().color(tint).no_wrap().grow(1.0);
            if unread > 0 {
                text(wording::count(unread))
                    .caption()
                    .color(match chosen {
                        true => palette().accent,
                        false => palette().text_muted,
                    })
                    .no_wrap();
            }
        }
        .gap(Space::SNUG)
        .align_items(Align::Center)
        .fill_width(),
    )
    .padding(Inset::xy(10.0, 0.0))
    .center()
    .fill_width()
}

pub(crate) fn named(folder: &Folder) -> Label {
    match folder.kind {
        Kind::Inbox => tr!("proton.mail.folder.inbox"),
        Kind::Drafts => tr!("proton.mail.folder.drafts"),
        Kind::Scheduled => tr!("proton.mail.folder.scheduled"),
        Kind::Sent => tr!("proton.mail.folder.sent"),
        Kind::Starred => tr!("proton.mail.folder.starred"),
        Kind::Archive => tr!("proton.mail.folder.archive"),
        Kind::Spam => tr!("proton.mail.folder.spam"),
        Kind::Trash => tr!("proton.mail.folder.trash"),
        Kind::All => tr!("proton.mail.folder.all"),
        Kind::Folder | Kind::Label => Label::from(folder.name.as_str()),
    }
}

pub(crate) fn symbol(kind: Kind) -> MaterialSymbol {
    match kind {
        Kind::Inbox => MaterialSymbol::INBOX,
        Kind::Drafts => MaterialSymbol::DRAFT,
        Kind::Scheduled => MaterialSymbol::SCHEDULE,
        Kind::Sent => MaterialSymbol::SEND,
        Kind::Starred => MaterialSymbol::STAR,
        Kind::Archive => MaterialSymbol::ARCHIVE,
        Kind::Spam => MaterialSymbol::REPORT,
        Kind::Trash => MaterialSymbol::DELETE,
        Kind::All => MaterialSymbol::MAIL,
        Kind::Folder => MaterialSymbol::FOLDER,
        Kind::Label => MaterialSymbol::LABEL,
    }
}

#[must_use]
pub(crate) fn moving(mail: &Mail) -> Vec<(LabelId, Label, MaterialSymbol)> {
    mail.mailbox()
        .folders()
        .iter()
        .filter(|folder| {
            matches!(
                folder.kind,
                Kind::Inbox | Kind::Archive | Kind::Spam | Kind::Folder
            )
        })
        .map(|folder| (folder.id.clone(), named(folder), symbol(folder.kind)))
        .collect()
}

#[must_use]
pub(crate) fn labels(mail: &Mail) -> Vec<(LabelId, Label)> {
    mail.mailbox()
        .folders()
        .iter()
        .filter(|folder| folder.kind == Kind::Label)
        .map(|folder| (folder.id.clone(), Label::from(folder.name.as_str())))
        .collect()
}
