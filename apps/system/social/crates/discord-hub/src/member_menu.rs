use discord_core::{SpaceId, UserId};
use rikka_app::prelude::*;

#[derive(Clone, Debug, PartialEq)]
pub struct MemberTarget {
    pub key: String,
    pub user: UserId,
    pub space: Option<SpaceId>,
    pub anchor: Anchor,
    pub over_profile: bool,
}

#[derive(Debug, State)]
pub struct MemberMenu {
    pub shown: Tracked<Option<MemberTarget>>,
}

impl MemberMenu {
    pub(crate) fn new() -> MemberMenu {
        MemberMenu {
            shown: Tracked::new(None),
        }
    }

    pub fn shown(&self) -> Option<&MemberTarget> {
        self.shown.as_ref()
    }

    pub fn show(&mut self, member: MemberTarget) {
        self.shown.set(Some(member));
    }

    pub fn close(&mut self) {
        self.shown.set(None);
    }
}
