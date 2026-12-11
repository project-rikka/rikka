use animator_cast::SurfacePurpose;
use animator_inspector::SurfacePicking;
use animator_prop::Holder;
use animator_stage::{PickFilter, PropTargets, SurfaceHit};
use animator_ui::ScreenPick;
use animator_viewport::SurfaceAim;

use super::Animator;
use crate::wording;

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct SurfacePick {
    pub(super) purpose: SurfacePurpose,
    pub(super) screen: Option<ScreenPick>,
}

impl Animator {
    pub(crate) fn surface_aim(&self) -> Option<SurfaceAim> {
        let pick = self.surface_pick.as_ref()?;
        Some(SurfaceAim {
            purpose: pick.purpose,
            filter: self.filter_for(pick.purpose)?,
        })
    }

    fn filter_for(&self, purpose: SurfacePurpose) -> Option<PickFilter> {
        let item = self.cast.item(purpose.item())?;
        let only = |props: PropTargets| PickFilter {
            props,
            figures: false,
            floor: false,
        };
        Some(match purpose {
            SurfacePurpose::Screen(item) | SurfacePurpose::Lens(item) => {
                only(PropTargets::One(item))
            }
            SurfacePurpose::HangPoint(_) => {
                let frame = self.transport.frame() as f32;
                let Some(Holder::Item(anchor)) = item.prop.motion.anchor_at(frame) else {
                    return None;
                };
                only(PropTargets::One(
                    self.cast.item_named(&anchor.item)?.prop.id,
                ))
            }
            SurfacePurpose::Lay(garment) => PickFilter {
                props: PropTargets::AllBut(garment),
                figures: false,
                floor: true,
            },
        })
    }

    pub(super) fn start_surface_pick(&mut self, pick: SurfacePick) {
        if self.transport.is_playing() {
            self.transport.pause();
        }
        self.surface_pick = Some(pick);
        if self.surface_aim().is_none() {
            self.surface_pick = None;
        }
    }

    pub(crate) fn surface_picked(&mut self, purpose: SurfacePurpose, hit: Option<SurfaceHit>) {
        let Some(pick) = self.surface_pick.take_if(|pick| pick.purpose == purpose) else {
            return;
        };
        let Some(hit) = hit else {
            self.notice = Some(wording::nothing_picked());
            self.surface_pick = Some(pick);
            return;
        };
        match purpose {
            SurfacePurpose::Screen(item) => self.screen_picked(item, &hit, pick.screen),
            SurfacePurpose::Lens(item) => self.lens_picked(item, &hit),
            SurfacePurpose::HangPoint(garment) => self.hang_point_picked(garment, &hit),
            SurfacePurpose::Lay(garment) => self.lay_picked(garment, &hit),
        }
    }
}

impl SurfacePicking for Animator {
    fn pick_surface(&mut self, purpose: SurfacePurpose) {
        self.start_surface_pick(SurfacePick {
            purpose,
            screen: None,
        });
    }

    fn picking_surface(&self) -> Option<SurfacePurpose> {
        self.surface_aim().map(|aim| aim.purpose)
    }

    fn cancel_surface_pick(&mut self) {
        self.surface_pick = None;
    }
}
