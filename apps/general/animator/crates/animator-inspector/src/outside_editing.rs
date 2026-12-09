use std::collections::BTreeMap;

use animator_cast::{FigureId, MmdPlace};
use animator_motion::{OutsideParent, ParentSubject, Take};
use animator_prop::Anchor;

pub trait OutsideEditing {
    fn chosen_parent_subject(&self) -> Option<ParentSubject>;
    fn relative_place(
        &self,
        figure: FigureId,
        bone: &str,
        parent: &OutsideParent,
    ) -> Option<MmdPlace>;
    fn register_outside_parents(&mut self, figure: FigureId, shown: ParentSubject);
    fn register_relative_place(&mut self, figure: FigureId, bone: String, parent: OutsideParent);
    fn current_follow(&self) -> Option<Anchor>;
    fn follow_bone(&mut self, anchor: Option<Anchor>);
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct OutsidePick {
    pub(crate) figure: FigureId,
    pub(crate) subject: ParentSubject,
    pub(crate) beside: Option<ParentSubject>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct OutsideDraft {
    figure: FigureId,
    frame: u32,
    parents: BTreeMap<ParentSubject, OutsideParent>,
}

impl OutsideDraft {
    pub fn is_for(&self, figure: FigureId, frame: u32) -> bool {
        self.figure == figure && self.frame == frame
    }

    pub fn parent(&self, subject: &ParentSubject) -> Option<&OutsideParent> {
        self.parents.get(subject)
    }

    pub fn differs_from(&self, take: &Take) -> bool {
        self.parents
            .iter()
            .any(|(subject, parent)| take.outside_parent_at(subject, self.frame as f32) != parent)
    }

    pub fn into_parents(self) -> BTreeMap<ParentSubject, OutsideParent> {
        self.parents
    }

    pub(crate) fn draft(
        held: &mut Option<Self>,
        figure: FigureId,
        frame: u32,
        subject: ParentSubject,
        parent: OutsideParent,
    ) {
        let draft = match held {
            Some(draft) if draft.is_for(figure, frame) => draft,
            _ => held.insert(Self {
                figure,
                frame,
                parents: BTreeMap::new(),
            }),
        };
        draft.parents.insert(subject, parent);
    }
}
