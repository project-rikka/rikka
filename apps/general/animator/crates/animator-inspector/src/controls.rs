use animator_body::{Expression, Panel};
use animator_cast::FigureId;
use animator_cloth::{Brush, Field, Knob};
use animator_fluid::{FluidSettings, Property};
use animator_hold::{Grip, HoldId};
use animator_motion::{OutsideParent, ParentSubject, Tag};
use animator_solve::Handle;
use rikka_model::PartSlot;
use rikka_physics_tailor::PieceKey;
use std::collections::BTreeSet;

use crate::card::Card;
use crate::outside_editing::{OutsideDraft, OutsidePick};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Pane {
    #[default]
    Motion,
    Effects,
    Physics,
}

impl Pane {
    pub const ALL: [Pane; 3] = [Self::Motion, Self::Effects, Self::Physics];
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dial {
    Figure(Knob),
    Piece(Knob),
    Field(Field),
    Gravity,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HoldDial {
    Reach,
    Ease,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HoldChange {
    Grip(Grip),
    Loosens(bool),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Controls {
    pub tag: Tag,
    pub card: Option<Card>,
    pub joint: Option<Handle>,
    pub split_eyes: bool,
    pub morph_panel: Panel,
    pub mood: Option<Expression>,
    pub jiggle_draft: Option<f32>,
    pub refining_open: bool,
    pub adjusting_refining: bool,
    pub paths: bool,
    pub linked: bool,
    pub pane: Pane,
    pub blob_draft: Option<f32>,
    pub liquid_draft: Option<(Property, animator_fluid::EmitterValue)>,
    pub scene_draft: Option<FluidSettings>,
    pub brush: Brush,
    pub painting: bool,
    pub piece: Option<PieceKey>,
    pub cloth_draft: Option<(Dial, f32)>,
    pub hold_draft: Option<(HoldId, HoldDial, f32)>,
    pub wardrobe_open: bool,
    pub open_slots: BTreeSet<PartSlot>,
    pub(crate) outside_pick: Option<OutsidePick>,
    pub(crate) outside_draft: Option<OutsideDraft>,
}

impl Default for Controls {
    fn default() -> Self {
        Self {
            tag: Tag::default(),
            card: None,
            joint: None,
            split_eyes: false,
            morph_panel: Panel::Eyebrow,
            mood: None,
            jiggle_draft: None,
            refining_open: false,
            adjusting_refining: false,
            paths: true,
            linked: false,
            pane: Pane::default(),
            blob_draft: None,
            liquid_draft: None,
            scene_draft: None,
            brush: Brush::default(),
            painting: false,
            piece: None,
            cloth_draft: None,
            hold_draft: None,
            wardrobe_open: true,
            open_slots: BTreeSet::new(),
            outside_pick: None,
            outside_draft: None,
        }
    }
}

impl Controls {
    pub fn unfocus(&mut self) {
        self.card = None;
        self.joint = None;
    }

    pub fn outside_draft(&self, figure: FigureId, frame: u32) -> Option<&OutsideDraft> {
        self.outside_draft
            .as_ref()
            .filter(|draft| draft.is_for(figure, frame))
    }

    pub fn take_outside_draft(&mut self, figure: FigureId, frame: u32) -> Option<OutsideDraft> {
        self.outside_draft
            .take()
            .filter(|draft| draft.is_for(figure, frame))
    }

    pub(crate) fn draft_outside_parent(
        &mut self,
        figure: FigureId,
        frame: u32,
        subject: ParentSubject,
        parent: OutsideParent,
    ) {
        OutsideDraft::draft(&mut self.outside_draft, figure, frame, subject, parent);
    }
}
