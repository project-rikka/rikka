use rikka_app::prelude::*;
use social_surface::Translations;
use social_translate::{Item, Passage, Role};
use youtube_api::{Link, Rich};

use crate::cards;
use crate::surface::SERVICE;

pub(crate) struct Rendered {
    pub(crate) body: Element,
    pub(crate) note: Option<Element>,
    pub(crate) phase: u64,
}

pub(crate) fn comment_item(id: &str) -> Item {
    Item::new(SERVICE.slug, "comment", id)
}

pub(crate) fn description_item(video: &str) -> Item {
    Item::new(SERVICE.slug, "description", video)
}

pub(crate) fn rich(translations: &Translations, item: &Item, content: &Rich) -> Rendered {
    let passage = Passage::from_spans(
        &content.text,
        content
            .links
            .iter()
            .map(|link| (link.range.clone(), Role::Keep(link.target.clone()))),
    );
    let shown = translations.shown(item, &passage, passage.guess());
    let body = match shown.translated() {
        Some(translated) => {
            let (text, spans) = translated.passage().flattened();
            cards::rich(&Rich {
                text,
                links: spans
                    .into_iter()
                    .map(|(range, target)| Link { range, target })
                    .collect(),
            })
        }
        None => cards::rich(content),
    };
    Rendered {
        body,
        note: translations.note(item, &shown).view(),
        phase: shown.phase(),
    }
}
