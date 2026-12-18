use std::slice::Iter;

use discord_core::{Block, Inline, Message, Rich};
use discord_hub::surface::SERVICE;
use discord_parts::rich::Shaping;
use social_surface::{Shown, Translations};
use social_translate::{Item, Passage, Piece, Translated};

const TIME: &str = "\u{23f2}";

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Mark {
    Bold,
    Italic,
    Underline,
    Strike,
    Spoiler,
    Link(String),
    Atom(Inline),
}

pub(crate) struct Translation {
    pub item: Item,
    pub shown: Shown<Mark>,
}

pub(crate) fn of_message(
    translations: &Translations,
    message: &Message,
    shaping: &Shaping<'_>,
) -> Option<Translation> {
    if message.content.is_empty() {
        return None;
    }
    let item = Item::new(SERVICE.slug, "message", message.id.get());
    let passage = passage(&message.content, shaping);
    let shown = translations.shown(&item, &passage, passage.guess());
    Some(Translation { item, shown })
}

fn passage(rich: &Rich, shaping: &Shaping<'_>) -> Passage<Mark> {
    let mut paragraphs = Vec::new();
    for block in &rich.0 {
        collect(block, shaping, &mut paragraphs);
    }
    Passage::new(paragraphs)
}

pub(crate) fn translated(rich: &Rich, translated: &Translated<Mark>) -> Rich {
    let mut paragraphs = translated.passage().paragraphs().iter();
    Rich(
        rich.0
            .iter()
            .map(|block| rebuild(block, &mut paragraphs))
            .collect(),
    )
}

fn collect(block: &Block, shaping: &Shaping<'_>, paragraphs: &mut Vec<Vec<Piece<Mark>>>) {
    match block {
        Block::Paragraph(inlines)
        | Block::Subtext(inlines)
        | Block::Heading {
            content: inlines, ..
        } => paragraphs.push(pieces(inlines, shaping)),
        Block::Quote(blocks) => {
            for block in blocks {
                collect(block, shaping, paragraphs);
            }
        }
        Block::List { items, .. } => {
            for block in items.iter().flatten() {
                collect(block, shaping, paragraphs);
            }
        }
        Block::Code { .. } => {}
    }
}

fn rebuild(block: &Block, paragraphs: &mut Iter<'_, Vec<Piece<Mark>>>) -> Block {
    let mut next = |inlines: &Vec<Inline>| {
        paragraphs
            .next()
            .map_or_else(|| inlines.clone(), |pieces| inlines_of(pieces))
    };
    match block {
        Block::Paragraph(inlines) => Block::Paragraph(next(inlines)),
        Block::Subtext(inlines) => Block::Subtext(next(inlines)),
        Block::Heading { level, content } => Block::Heading {
            level: *level,
            content: next(content),
        },
        Block::Quote(blocks) => Block::Quote(
            blocks
                .iter()
                .map(|block| rebuild(block, paragraphs))
                .collect(),
        ),
        Block::List { start, items } => Block::List {
            start: *start,
            items: items
                .iter()
                .map(|item| {
                    item.iter()
                        .map(|block| rebuild(block, paragraphs))
                        .collect()
                })
                .collect(),
        },
        Block::Code { .. } => block.clone(),
    }
}

fn pieces(inlines: &[Inline], shaping: &Shaping<'_>) -> Vec<Piece<Mark>> {
    inlines
        .iter()
        .map(|inline| {
            let marked = |mark: Mark, inner: &[Inline]| Piece::Marked {
                mark,
                pieces: pieces(inner, shaping),
            };
            let kept = |text: String| Piece::Kept {
                mark: Mark::Atom(inline.clone()),
                text,
            };
            match inline {
                Inline::Text(text) => Piece::Text(text.clone()),
                Inline::Break => Piece::Text("\n".to_owned()),
                Inline::Bold(inner) => marked(Mark::Bold, inner),
                Inline::Italic(inner) => marked(Mark::Italic, inner),
                Inline::Underline(inner) => marked(Mark::Underline, inner),
                Inline::Strike(inner) => marked(Mark::Strike, inner),
                Inline::Spoiler(inner) => marked(Mark::Spoiler, inner),
                Inline::Link { url, label } => {
                    let shown = Rich(vec![Block::Paragraph(label.clone())]).plain_text();
                    match shown.trim() == url.as_str() || shown.trim().is_empty() {
                        true => kept(shown),
                        false => marked(Mark::Link(url.clone()), label),
                    }
                }
                Inline::Code(code) => kept(code.clone()),
                Inline::Mention(mention) => kept(shaping.mention_label(mention)),
                Inline::Emoji(emoji) => kept(match emoji.is_custom() {
                    true => format!(":{}:", emoji.name),
                    false => emoji.name.clone(),
                }),
                Inline::Time { .. } => kept(TIME.to_owned()),
            }
        })
        .collect()
}

fn inlines_of(pieces: &[Piece<Mark>]) -> Vec<Inline> {
    let mut inlines = Vec::new();
    for piece in pieces {
        match piece {
            Piece::Text(text) => {
                for (at, line) in text.split('\n').enumerate() {
                    if at > 0 {
                        inlines.push(Inline::Break);
                    }
                    if !line.is_empty() {
                        inlines.push(Inline::Text(line.to_owned()));
                    }
                }
            }
            Piece::Kept {
                mark: Mark::Atom(inline),
                ..
            } => inlines.push(inline.clone()),
            Piece::Kept { text, .. } => inlines.push(Inline::Text(text.clone())),
            Piece::Marked { mark, pieces } => {
                let inner = inlines_of(pieces);
                inlines.push(match mark {
                    Mark::Bold => Inline::Bold(inner),
                    Mark::Italic => Inline::Italic(inner),
                    Mark::Underline => Inline::Underline(inner),
                    Mark::Strike => Inline::Strike(inner),
                    Mark::Spoiler => Inline::Spoiler(inner),
                    Mark::Link(url) => Inline::Link {
                        url: url.clone(),
                        label: inner,
                    },
                    Mark::Atom(atom) => atom.clone(),
                });
            }
        }
    }
    inlines
}
