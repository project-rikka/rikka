use std::sync::Arc;

use animator_body::Faces;
use animator_motion::Take;
use animator_prop::{PropKind, PropMotion};

use crate::display::BoneDisplay;
use crate::figure::Listing;
use crate::sheet::{Group, GroupKind, Lane, Sheet, Track};

impl Sheet {
    #[must_use]
    pub fn prop(motion: &PropMotion, kind: PropKind) -> Self {
        Self::new(vec![placement(motion, kind)])
    }

    #[must_use]
    pub fn prop_with_take(
        motion: &PropMotion,
        kind: PropKind,
        display: &BoneDisplay,
        faces: &Faces,
        take: &Take,
    ) -> Self {
        if take.is_still() {
            return Self::prop(motion, kind);
        }
        let keyed = |name: &str| !take.bones.keys(name).is_empty();
        let listing = Listing::Bones {
            display,
            shown: &keyed,
        };
        let taken = Self::of_take(listing, faces, take);
        let groups = std::iter::once(placement(motion, kind))
            .chain(taken.groups.into_iter().map(Arc::unwrap_or_clone))
            .collect();
        Self::new(groups)
    }
}

fn placement(motion: &PropMotion, kind: PropKind) -> Group {
    let settings = kind.settings().iter().map(|setting| {
        Track::plain(
            Lane::Prop(*setting),
            motion
                .tracks()
                .keys(setting)
                .iter()
                .map(|key| key.frame)
                .collect(),
        )
    });
    let anchor = kind.attaches().then(|| {
        Track::plain(
            Lane::Anchor,
            motion
                .anchors()
                .keys(&())
                .iter()
                .map(|key| key.frame)
                .collect(),
        )
    });
    Group::new(GroupKind::Prop, settings.chain(anchor).collect())
}
