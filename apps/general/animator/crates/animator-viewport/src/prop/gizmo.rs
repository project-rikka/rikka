use animator_cast::PropRole;
use animator_prop::{PropLevels, PropSetting};
use animator_stage::{PropFrame, Stage};
use rikka_app::prelude::*;
use rikka_model::glam::{EulerRot, Quat, Vec3};

use crate::Gesture;
use crate::rig::{Part, Rig, Slide};
use crate::ring_drag::RingDrag;

pub(super) fn rig(frame: &PropFrame, rect: Rect) -> Rig {
    Rig::at(
        frame.view_projection,
        frame.parent,
        frame.levels.position(),
        rect,
    )
}

#[derive(Clone, Copy, Debug)]
enum Motion {
    Slide(Slide),
    Turn { axis: usize, ring: RingDrag },
}

#[derive(Clone, Copy, Debug)]
struct Drag {
    role: PropRole,
    part: Part,
    rig: Rig,
    start: PropLevels,
    motion: Motion,
    moved: Option<PropLevels>,
}

#[derive(Debug, Default)]
pub(crate) struct PropGizmo {
    drag: Option<Drag>,
    lit: Option<Part>,
}

impl PropGizmo {
    pub(crate) fn lit(&self) -> Option<Part> {
        self.drag.as_ref().map(|drag| drag.part).or(self.lit)
    }

    pub(crate) fn press(&mut self, frame: &PropFrame, rect: Rect, at: Point) -> bool {
        let rig = rig(frame, rect);
        let (Some(part), Some(centre)) = (rig.hit(at), rig.lens.project(rig.origin)) else {
            return false;
        };
        let motion = match (rig.slide(part, centre, at), part) {
            (Some(slide), _) => Motion::Slide(slide),
            (None, Part::Ring(axis)) => Motion::Turn {
                axis,
                ring: RingDrag::new(
                    &rig.lens,
                    rig.origin,
                    rig.axes[axis],
                    rig.grip(axis, at),
                    at,
                ),
            },
            (None, Part::Free | Part::Axis(_) | Part::Plane(_)) => return false,
        };
        self.drag = Some(Drag {
            role: frame.role,
            part,
            rig,
            start: frame.levels,
            motion,
            moved: None,
        });
        true
    }

    pub(crate) fn travel(&mut self, stage: &mut Stage, frame_at: u32, at: Point) {
        let Some(drag) = &mut self.drag else {
            return;
        };
        let rig = drag.rig;
        let mut levels = drag.start;
        match &mut drag.motion {
            Motion::Slide(slide) => {
                let position = drag.start.position() + slide.shift(&rig, at);
                levels.x = position.x;
                levels.y = position.y;
                levels.z = position.z;
            }
            Motion::Turn { axis, ring } => {
                let turned = ring.advance(&rig.lens, at);
                let unit = [Vec3::X, Vec3::Y, Vec3::Z][*axis];
                let rotation = Quat::from_axis_angle(unit, turned) * drag.start.rotation();
                let (yaw, pitch, roll) = rotation.to_euler(EulerRot::YXZ);
                levels.yaw = nearest(yaw.to_degrees(), drag.start.yaw);
                levels.pitch = nearest(pitch.to_degrees(), drag.start.pitch);
                levels.roll = nearest(roll.to_degrees(), drag.start.roll);
            }
        }
        drag.moved = Some(levels);
        let drafts = &mut stage.drafts_mut().props;
        for setting in settings_of(drag.part) {
            drafts.set(drag.role, frame_at, setting, levels.get(setting));
        }
    }

    pub(crate) fn release(&mut self) -> Option<Gesture> {
        let drag = self.drag.take()?;
        let moved = drag.moved.filter(|moved| *moved != drag.start)?;
        Some(Gesture::Arrange {
            role: drag.role,
            settings: settings_of(drag.part)
                .into_iter()
                .map(|setting| (setting, moved.get(setting)))
                .collect(),
        })
    }

    pub(crate) fn cancel(&mut self, stage: &mut Stage) -> bool {
        let Some(drag) = self.drag.take() else {
            return false;
        };
        let drafts = &mut stage.drafts_mut().props;
        for setting in settings_of(drag.part) {
            drafts.clear(drag.role, setting);
        }
        true
    }

    pub(crate) fn hover(
        &mut self,
        frame: Option<&PropFrame>,
        rect: Rect,
        at: Option<Point>,
    ) -> bool {
        let lit = frame
            .zip(at)
            .and_then(|(frame, at)| rig(frame, rect).hit(at));
        std::mem::replace(&mut self.lit, lit) != lit
    }
}

fn settings_of(part: Part) -> [PropSetting; 3] {
    match part {
        Part::Ring(_) => PropSetting::ROTATION,
        Part::Free | Part::Axis(_) | Part::Plane(_) => PropSetting::POSITION,
    }
}

fn nearest(degrees: f32, near: f32) -> f32 {
    degrees + ((near - degrees) / 360.0).round() * 360.0
}
