use animator_edit::Clip;
use animator_sound::ClipBoard;

use crate::animator::{Animator, DockLayout, DockTab};

#[derive(Clone, Debug)]
pub(crate) enum Clipboard {
    Keys(Clip),
    Clips(ClipBoard),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Picking {
    Keys,
    Clips,
}

impl Animator {
    pub(crate) fn picking(&self) -> Picking {
        match self.dock().layout() {
            DockLayout::Tab(DockTab::Sound) => Picking::Clips,
            DockLayout::TimelineOverSound if self.has_sound_picks() && !self.has_picks() => {
                Picking::Clips
            }
            DockLayout::Tab(_)
            | DockLayout::TimelineOverSound
            | DockLayout::TimelineBesideNodes => Picking::Keys,
        }
    }

    pub(crate) fn pasting(&self) -> Option<Picking> {
        self.clipboard.as_ref().map(|clipboard| match clipboard {
            Clipboard::Keys(_) => Picking::Keys,
            Clipboard::Clips(_) => Picking::Clips,
        })
    }

    pub(crate) fn can_copy(&self) -> bool {
        match self.picking() {
            Picking::Keys => self.has_picks(),
            Picking::Clips => self.has_sound_picks(),
        }
    }

    pub(crate) fn can_delete(&self) -> bool {
        match self.picking() {
            Picking::Keys => self.has_picks() || self.chosen_hold().is_some(),
            Picking::Clips => self.has_sound_picks(),
        }
    }

    pub(crate) fn can_paste(&self) -> bool {
        match &self.clipboard {
            Some(Clipboard::Keys(_)) => self.can_paste_keys(),
            Some(Clipboard::Clips(_)) => self.dock().shows_sound(),
            None => false,
        }
    }

    pub(crate) fn can_duplicate(&self) -> bool {
        self.picking() == Picking::Clips && self.has_sound_picks()
    }

    pub(crate) fn copy(&mut self) {
        match self.picking() {
            Picking::Keys => self.copy_keys(),
            Picking::Clips => self.copy_sound_picks(),
        }
    }

    pub(crate) fn cut(&mut self) {
        match self.picking() {
            Picking::Keys => self.cut_keys(),
            Picking::Clips => self.cut_sound_picks(),
        }
    }

    pub(crate) fn delete(&mut self) {
        match self.picking() {
            Picking::Keys => self.delete_keys(),
            Picking::Clips => self.remove_sound_picks(),
        }
    }

    pub(crate) fn paste(&mut self) {
        match self.pasting() {
            Some(Picking::Keys) => self.paste_keys(),
            Some(Picking::Clips) => self.paste_sound_clips(),
            None => {}
        }
    }
}
