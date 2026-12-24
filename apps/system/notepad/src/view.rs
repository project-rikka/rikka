use notepad_preferences::Font;
use rikka_app::prelude::*;
use rikka_encoding::Unencodable;
use rikka_text_file::Format;
use rikka_ui::search::Action;
use rikka_ui::{Accept, DragAction, DragOffer};
use rikka_widgets::column;

use crate::command::Command;
use crate::encodings;
use crate::go_to;
use crate::note::{Note, Notice, Phase};
use crate::notepad::{Notepad, Prompt};
use crate::status;

const URI_LIST: &str = "text/uri-list";
const STAGE: &str = "notepad-stage";
const FIND: &str = "notepad-find";
const PERCENT: f32 = 100.0;

pub(crate) fn view(notepad: &Notepad) -> impl View {
    let body = notepad.active_note().map(|note| {
        page_stack(notepad.active_index(), page(notepad, note))
            .named(note.id())
            .grow(1.0)
            .fill_width()
    });
    let notice = notepad.notice().map(|notice| {
        container(motion::swap(
            notice.to_string(),
            banner(notice.clone())
                .on_dismiss(tr!("notepad.notice.dismiss"), Notepad::dismiss_notice),
        ))
        .fill_width()
    });
    let stage = column! {
        collapsible(notice).fill_width();
        body;
    }
    .fill()
    .build()
    .keyed(STAGE);
    let mut layers = vec![stage];
    layers.extend(prompt(notepad));
    let commanded = shortcuts(
        column_of(layers).fill(),
        Command::pressed,
        Command::enabled,
        Command::run,
    )
    .standard(Command::from_standard);
    let mut content = container(commanded).fill();
    if notepad.is_finding() {
        content = content.on_chord(Key::Escape, Modifiers::NONE, |notepad: &mut Notepad| {
            notepad.find(Action::Close);
        });
    }
    drop_zone(content)
        .accepts(|offer: &DragOffer| offer.offers(URI_LIST).then(|| Accept::copy(URI_LIST)))
        .on_drop(|offer: DragOffer, _: DragAction| Notepad::dropped(offer))
        .fill()
}

fn page(notepad: &Notepad, note: &Note) -> impl View {
    column! {
        collapsible(notice(note)).fill_width();
        find_mark(FIND);
        container(body(notepad, note)).grow(1.0).fill_width();
        find_bar(note.search())
            .anchored_to(FIND)
            .replaceable(note.is_editable())
            .on_action(|notepad: &mut Notepad, action| notepad.find(action));
        rule();
        status::bar(notepad, note);
    }
    .grow(1.0)
    .fill_width()
}

fn body(notepad: &Notepad, note: &Note) -> Element {
    match note.phase() {
        Phase::Loading => motion::swap("loading", container(spinner()).center().grow(1.0)),
        Phase::Denied => {
            let id = note.id();
            motion::swap(
                "denied",
                status_page(MaterialSymbol::LOCK, tr!("notepad.denied"))
                    .action(
                        button(text(tr!("notepad.open-as-admin")))
                            .primary()
                            .on_press(move |notepad: &mut Notepad| notepad.open_as_admin(id)),
                    )
                    .grow(1.0),
            )
        }
        Phase::Failed(reason) => motion::swap(
            "failed",
            status_page(MaterialSymbol::ERROR, reason.clone()).grow(1.0),
        ),
        Phase::Ready => motion::swap("ready", editor(notepad, note)),
    }
}

fn editor(notepad: &Notepad, note: &Note) -> impl View {
    let presentation = notepad.presentation();
    let family = match presentation.font {
        Font::Monospace => Family::Monospace,
        Font::Proportional => Family::SansSerif,
    };
    text_editor(note.document())
        .read_only(!note.is_editable())
        .wrap(presentation.word_wrap)
        .gutter(presentation.line_numbers)
        .family(family)
        .font_size(env().font_size * f32::from(notepad.zoom()) / PERCENT)
        .search(note.search())
        .claims_focus(true)
        .on_zoom(|notepad: &mut Notepad, steps: i32| notepad.zoom_by(steps))
        .grow(1.0)
}

fn notice(note: &Note) -> Option<Element> {
    let id = note.id();
    let dismiss = move |notepad: &mut Notepad| notepad.dismiss_note_notice(id);
    let (kind, banner) = match note.notice()? {
        Notice::Damaged => (
            "damaged",
            banner(tr!(
                "notepad.notice.damaged",
                encoding = encodings::short_name(note.form().format).as_str()
            ))
            .symbol(MaterialSymbol::WARNING)
            .tint(palette().warning)
            .on_dismiss(tr!("notepad.notice.dismiss"), dismiss),
        ),
        Notice::ChangedOnDisk => (
            "changed",
            banner(tr!("notepad.notice.changed"))
                .symbol(MaterialSymbol::SYNC_PROBLEM)
                .tint(palette().warning)
                .on_action(
                    tr!("notepad.notice.reload"),
                    move |notepad: &mut Notepad| {
                        notepad.reload_from_disk(id);
                    },
                )
                .on_dismiss(tr!("notepad.notice.keep"), dismiss),
        ),
        Notice::RemovedFromDisk => (
            "removed",
            banner(tr!("notepad.notice.removed"))
                .symbol(MaterialSymbol::WARNING)
                .tint(palette().warning)
                .on_dismiss(tr!("notepad.notice.dismiss"), dismiss),
        ),
        Notice::Unencodable(unencodable) => (
            "unencodable",
            banner(unencodable_message(*unencodable))
                .on_action(tr!("notepad.notice.save-utf-8"), |notepad: &mut Notepad| {
                    notepad.save_with(Format::default());
                })
                .on_dismiss(tr!("notepad.notice.dismiss"), dismiss),
        ),
        Notice::SaveDenied(_) => (
            "save-denied",
            banner(tr!("notepad.notice.save-denied"))
                .symbol(MaterialSymbol::LOCK)
                .tint(palette().warning)
                .on_action(
                    tr!("notepad.notice.save-as-admin"),
                    move |notepad: &mut Notepad| notepad.save_as_admin(id),
                )
                .on_dismiss(tr!("notepad.notice.dismiss"), dismiss),
        ),
        Notice::SaveFailed(reason) => (
            "save-failed",
            banner(tr!("notepad.notice.save-failed", reason = reason.as_str()))
                .on_dismiss(tr!("notepad.notice.dismiss"), dismiss),
        ),
    };
    Some(motion::swap((kind, id), container(banner).fill_width()))
}

fn unencodable_message(unencodable: Unencodable) -> Label {
    match unencodable {
        Unencodable::Character {
            encoding,
            character,
        } => tr!(
            "notepad.notice.unencodable-character",
            character = character.to_string().as_str(),
            encoding = encoding.name()
        ),
        Unencodable::Encoding { encoding } => tr!(
            "notepad.notice.unencodable-encoding",
            encoding = encoding.name()
        ),
    }
}

fn prompt(notepad: &Notepad) -> Vec<Element> {
    match notepad.prompt() {
        Some(Prompt::Unsaved(prompt)) => match notepad.prompted_note() {
            Some(note) => unsaved_prompt(&note.name(), prompt.is_saving(), Notepad::answer)
                .keyed(("notepad-unsaved", prompt.asking()))
                .centered_on(STAGE)
                .with_scrim(),
            None => Vec::new(),
        },
        Some(Prompt::GoTo(go_to)) => {
            let count = notepad
                .active_note()
                .map_or(1, |note| note.document().line_count());
            go_to::sheet(go_to, count)
                .keyed("notepad-go-to")
                .centered_on(STAGE)
                .with_scrim()
        }
        None => Vec::new(),
    }
}
