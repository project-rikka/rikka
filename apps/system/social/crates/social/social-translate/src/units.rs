use rikka_translate::{Node, Output, OutputNode, Unit, majority};

use crate::passage::{Passage, Piece};
use crate::translated::Translated;

const MOST_UNIT_CHARS: usize = 4_500;

pub(crate) struct Encoded<M> {
    pub(crate) units: Vec<Unit>,
    pub(crate) plans: Plans<M>,
}

pub(crate) struct Plans<M>(Vec<Plan<M>>);

struct Plan<M> {
    paragraph: usize,
    form: Form<M>,
}

enum Form<M> {
    Sent(Vec<Slot<M>>),
    Untouched(Vec<Piece<M>>),
}

enum Slot<M> {
    Kept { mark: M, text: String },
    Marked(M),
}

pub(crate) fn encode<M: Clone>(passage: &Passage<M>) -> Encoded<M> {
    let mut units = Vec::new();
    let mut plans = Vec::new();
    for (paragraph, pieces) in passage.paragraphs().iter().enumerate() {
        for chunk in chunks(pieces) {
            let mut slots = Vec::new();
            let nodes = nodes_of(&chunk, &mut slots);
            let form = match Unit::new(nodes) {
                Ok(unit) => {
                    units.push(match has_break(&chunk) {
                        true => unit.preformatted(),
                        false => unit,
                    });
                    Form::Sent(slots)
                }
                Err(error) => {
                    tracing::debug!(%error, "passage chunk left untranslated");
                    Form::Untouched(chunk)
                }
            };
            plans.push(Plan { paragraph, form });
        }
    }
    Encoded {
        units,
        plans: Plans(plans),
    }
}

impl<M> Plans<M> {
    pub(crate) fn decode(self, outputs: Vec<Output>) -> Translated<M>
    where
        M: Clone,
    {
        let source = majority(outputs.iter().filter_map(|output| output.source));
        let paragraphs = self
            .0
            .iter()
            .map(|plan| plan.paragraph + 1)
            .max()
            .unwrap_or_default();
        let mut decoded: Vec<Vec<Piece<M>>> = (0..paragraphs).map(|_| Vec::new()).collect();
        let mut outputs = outputs.into_iter();
        for plan in self.0 {
            let pieces = match plan.form {
                Form::Untouched(pieces) => pieces,
                Form::Sent(slots) => {
                    let Some(output) = outputs.next() else {
                        break;
                    };
                    pieces_of(&output.nodes, &slots)
                }
            };
            let paragraph = &mut decoded[plan.paragraph];
            for piece in pieces {
                push_piece(paragraph, piece);
            }
        }
        Translated::new(Passage::new(decoded), source)
    }
}

fn nodes_of<M: Clone>(pieces: &[Piece<M>], slots: &mut Vec<Slot<M>>) -> Vec<Node> {
    pieces
        .iter()
        .map(|piece| match piece {
            Piece::Text(text) => Node::Text(text.clone()),
            Piece::Kept { mark, text } => {
                let id = slots.len() as u32;
                slots.push(Slot::Kept {
                    mark: mark.clone(),
                    text: text.clone(),
                });
                Node::Keep {
                    id,
                    text: text.clone(),
                }
            }
            Piece::Marked { mark, pieces } => {
                let id = slots.len() as u32;
                slots.push(Slot::Marked(mark.clone()));
                Node::Element {
                    id,
                    nodes: nodes_of(pieces, slots),
                }
            }
        })
        .collect()
}

fn pieces_of<M: Clone>(nodes: &[OutputNode], slots: &[Slot<M>]) -> Vec<Piece<M>> {
    let mut pieces = Vec::new();
    for node in nodes {
        match node {
            OutputNode::Text(text) => push_piece(&mut pieces, Piece::Text(text.clone())),
            OutputNode::Keep(id) => {
                if let Some(Slot::Kept { mark, text }) = slots.get(*id as usize) {
                    pieces.push(Piece::Kept {
                        mark: mark.clone(),
                        text: text.clone(),
                    });
                }
            }
            OutputNode::Element { id, nodes } => {
                let inner = pieces_of(nodes, slots);
                match slots.get(*id as usize) {
                    Some(Slot::Marked(mark)) => pieces.push(Piece::Marked {
                        mark: mark.clone(),
                        pieces: inner,
                    }),
                    _ => inner
                        .into_iter()
                        .for_each(|piece| push_piece(&mut pieces, piece)),
                }
            }
        }
    }
    pieces
}

fn push_piece<M>(pieces: &mut Vec<Piece<M>>, piece: Piece<M>) {
    if let (Some(Piece::Text(before)), Piece::Text(text)) = (pieces.last_mut(), &piece) {
        before.push_str(text);
        return;
    }
    if !matches!(&piece, Piece::Text(text) if text.is_empty()) {
        pieces.push(piece);
    }
}

fn has_break<M>(pieces: &[Piece<M>]) -> bool {
    pieces.iter().any(|piece| match piece {
        Piece::Text(text) => text.contains('\n'),
        Piece::Kept { .. } => false,
        Piece::Marked { pieces, .. } => has_break(pieces),
    })
}

fn chars_of<M>(piece: &Piece<M>) -> usize {
    match piece {
        Piece::Text(text) | Piece::Kept { text, .. } => text.chars().count(),
        Piece::Marked { pieces, .. } => pieces.iter().map(chars_of).sum(),
    }
}

fn chunks<M: Clone>(paragraph: &[Piece<M>]) -> Vec<Vec<Piece<M>>> {
    let mut chunks = Vec::new();
    let mut current: Vec<Piece<M>> = Vec::new();
    let mut size = 0;
    for piece in paragraph {
        let Piece::Text(text) = piece else {
            let length = chars_of(piece);
            if size + length > MOST_UNIT_CHARS && !current.is_empty() {
                chunks.push(std::mem::take(&mut current));
                size = 0;
            }
            current.push(piece.clone());
            size += length;
            continue;
        };
        let mut rest = text.as_str();
        while size + rest.chars().count() > MOST_UNIT_CHARS {
            let room = MOST_UNIT_CHARS.saturating_sub(size);
            let cut = match (cut_point(rest, room), current.is_empty()) {
                (0, false) => {
                    chunks.push(std::mem::take(&mut current));
                    size = 0;
                    continue;
                }
                (0, true) => hard_cut(rest, room),
                (cut, _) => cut,
            };
            push_piece(&mut current, Piece::Text(rest[..cut].to_owned()));
            chunks.push(std::mem::take(&mut current));
            size = 0;
            rest = &rest[cut..];
        }
        if !rest.is_empty() {
            size += rest.chars().count();
            push_piece(&mut current, Piece::Text(rest.to_owned()));
        }
    }
    if !current.is_empty() || chunks.is_empty() {
        chunks.push(current);
    }
    chunks
}

fn cut_point(text: &str, room: usize) -> usize {
    let limit = text
        .char_indices()
        .nth(room)
        .map_or(text.len(), |(at, _)| at);
    let window = &text[..limit];
    if let Some(at) = window.rfind('\n') {
        return at + 1;
    }
    window
        .char_indices()
        .rev()
        .find(|(_, character)| character.is_whitespace())
        .map_or(0, |(at, character)| at + character.len_utf8())
}

fn hard_cut(text: &str, room: usize) -> usize {
    text.char_indices()
        .nth(room.max(1))
        .map_or(text.len(), |(at, _)| at)
}
