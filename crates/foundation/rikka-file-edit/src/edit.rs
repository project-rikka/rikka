use crate::anchor::Anchor;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Edit {
    Replace {
        first: Anchor,
        last: Anchor,
        text: String,
    },
    InsertAfter {
        anchor: Anchor,
        text: String,
    },
    InsertBefore {
        anchor: Anchor,
        text: String,
    },
}

impl Edit {
    pub(crate) fn text(&self) -> &str {
        match self {
            Edit::Replace { text, .. }
            | Edit::InsertAfter { text, .. }
            | Edit::InsertBefore { text, .. } => text,
        }
    }

    pub(crate) fn anchors(&self) -> Vec<Anchor> {
        match self {
            Edit::Replace { first, last, .. } if first == last => vec![*first],
            Edit::Replace { first, last, .. } => vec![*first, *last],
            Edit::InsertAfter { anchor, .. } | Edit::InsertBefore { anchor, .. } => vec![*anchor],
        }
    }

    pub(crate) fn moved(&self, mut to: impl FnMut(Anchor) -> Option<Anchor>) -> Option<Edit> {
        Some(match self {
            Edit::Replace { first, last, text } => Edit::Replace {
                first: to(*first)?,
                last: to(*last)?,
                text: text.clone(),
            },
            Edit::InsertAfter { anchor, text } => Edit::InsertAfter {
                anchor: to(*anchor)?,
                text: text.clone(),
            },
            Edit::InsertBefore { anchor, text } => Edit::InsertBefore {
                anchor: to(*anchor)?,
                text: text.clone(),
            },
        })
    }
}
