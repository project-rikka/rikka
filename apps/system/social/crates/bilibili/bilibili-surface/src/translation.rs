use rikka_app::prelude::*;
use rikka_ui::hash_of;
use social_kit::Rich;
use social_surface::Translations;
use social_translate::{Item, Passage, Role};

use crate::brand;
use crate::hub::Bili;
use crate::surface::SERVICE;

const SIZE: f32 = 14.0;
const LEADING: f32 = 1.5;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
enum Mark {
    Kit(social_kit::Mark),
    Emote,
}

pub(crate) struct Rendered {
    pub(crate) body: Element,
    pub(crate) note: Option<Element>,
    pub(crate) phase: u64,
}

pub(crate) fn comment_item(rpid: u64) -> Item {
    Item::new(SERVICE.slug, "comment", rpid)
}

pub(crate) fn description_item(aid: u64) -> Item {
    Item::new(SERVICE.slug, "description", aid)
}

pub(crate) fn message_item(talker: u64, key: u64) -> Item {
    Item::new(SERVICE.slug, "message", format!("{talker}/{key}")).private()
}

pub(crate) fn rich(
    translations: &Translations,
    item: &Item,
    content: &Rich,
    emotes: &[&str],
) -> Rendered {
    let text = content.text();
    let marks = content.marks().iter().map(|marked| {
        let shown = &text[marked.range.clone()];
        let role = match &marked.mark {
            social_kit::Mark::Link(url) if shown == url || shown.starts_with('@') => {
                Role::Keep(Mark::Kit(marked.mark.clone()))
            }
            mark => Role::Style(Mark::Kit(mark.clone())),
        };
        (marked.range.clone(), role)
    });
    let emoted = emotes
        .iter()
        .filter(|emote| !emote.is_empty())
        .flat_map(|emote| {
            text.match_indices(*emote)
                .map(|(start, found)| (start..start + found.len(), Role::Keep(Mark::Emote)))
        });
    let passage = Passage::from_spans(text, marks.chain(emoted).collect::<Vec<_>>());
    let shown = translations.shown(item, &passage, passage.guess());
    let translated = shown.translated().map(|translated| {
        let (text, spans) = translated.passage().flattened();
        let mut rich = Rich::plain(text);
        for (range, mark) in spans {
            if let Mark::Kit(mark) = mark {
                rich.mark(range, mark);
            }
        }
        rich
    });
    let body = social_surface::rich(
        translated.as_ref().unwrap_or(content),
        SIZE,
        LEADING,
        brand::link(),
        hash_of(item),
        |bili: &mut Bili, url: String| bili.follow_url(url),
    );
    Rendered {
        body,
        note: translations.note(item, &shown).view(),
        phase: shown.phase(),
    }
}
