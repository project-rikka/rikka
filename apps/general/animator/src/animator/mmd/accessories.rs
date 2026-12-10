use animator_inspector::PropEditing;

use animator_cast::{MmdPlace, PropRole, Subject};
use animator_mmd_layout::{AccessoryWork, Placement, Placing};
use animator_prop::{PropLevels, PropSetting};
use rikka_model::glam::{EulerRot, Quat};

use crate::animator::Animator;
use crate::wording;

const SHOWN: f32 = 1.0;
const HIDDEN: f32 = 0.0;

fn degrees_of(rotation: Quat) -> (f32, f32, f32) {
    let (yaw, pitch, roll) = rotation.to_euler(EulerRot::YXZ);
    (pitch.to_degrees(), yaw.to_degrees(), roll.to_degrees())
}

impl Animator {
    fn prop_now(&self, role: PropRole) -> Option<PropLevels> {
        let prop = self.prop_of(role)?;
        let mut levels = PropLevels::default();
        for setting in PropSetting::ALL {
            levels.set(*setting, self.prop_value(role, &prop, *setting));
        }
        Some(levels)
    }
}

impl AccessoryWork for Animator {
    fn accessories(&self) -> Vec<(PropRole, String)> {
        self.cast
            .props()
            .map(|track| {
                (
                    track.prop.role(),
                    wording::prop_subject(track.prop.kind, &track.prop.name).to_string(),
                )
            })
            .collect()
    }

    fn chosen_accessory(&self) -> Option<PropRole> {
        self.subject
            .and_then(PropRole::of)
            .or_else(|| self.cast.props().next().map(|track| track.prop.role()))
    }

    fn choose_accessory(&mut self, role: PropRole) {
        self.choose_subject(role.subject());
    }

    fn add_accessory(&mut self) {
        self.choose_accessories();
    }

    fn delete_accessory(&mut self) {
        let Some(role) = self.chosen_accessory() else {
            return;
        };
        self.replace(role.subject(), None);
    }

    fn placement(&self, role: PropRole) -> Option<Placement> {
        let levels = self.prop_now(role)?;
        Some(Placement {
            place: MmdPlace::of(levels.position(), levels.rotation()),
            scale: levels.scale,
        })
    }

    fn set_placing(&mut self, role: PropRole, placing: Placing, value: f32) {
        let Some(levels) = self.prop_now(role) else {
            return;
        };
        let mut place = MmdPlace::of(levels.position(), levels.rotation());
        let settings: Vec<(PropSetting, f32)> = match placing {
            Placing::Scale => vec![(PropSetting::Scale, value)],
            Placing::X | Placing::Y | Placing::Z => {
                let axis = match placing {
                    Placing::X => 0,
                    Placing::Y => 1,
                    _ => 2,
                };
                place.position[axis] = value;
                let position = MmdPlace::point(place.position);
                vec![
                    (PropSetting::X, position.x),
                    (PropSetting::Y, position.y),
                    (PropSetting::Z, position.z),
                ]
            }
            Placing::Rx | Placing::Ry | Placing::Rz => {
                let axis = match placing {
                    Placing::Rx => 0,
                    Placing::Ry => 1,
                    _ => 2,
                };
                place.angles[axis] = value;
                let (pitch, yaw, roll) = degrees_of(MmdPlace::turn(place.angles));
                vec![
                    (PropSetting::Pitch, pitch),
                    (PropSetting::Yaw, yaw),
                    (PropSetting::Roll, roll),
                ]
            }
        };
        self.arrange(role, &settings);
    }

    fn accessory_visible(&self, role: PropRole) -> bool {
        self.prop_of(role)
            .is_some_and(|prop| self.prop_value(role, &prop, PropSetting::Visible) > 0.5)
    }

    fn set_accessory_visible(&mut self, role: PropRole, visible: bool) {
        let value = match visible {
            true => SHOWN,
            false => HIDDEN,
        };
        self.arrange(role, &[(PropSetting::Visible, value)]);
    }

    fn register_accessory(&mut self) {
        let Some(role) = self.chosen_accessory() else {
            return;
        };
        if self.subject != Some(role.subject()) {
            self.choose_accessory(role);
        }
        let frame = self.transport.frame();
        if let Some(Subject::Stage | Subject::Accessory(_)) = self.subject {
            self.in_undo_group(|animator| animator.register_prop(role, frame));
        }
    }
}
