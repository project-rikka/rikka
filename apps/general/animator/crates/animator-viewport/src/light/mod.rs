mod paint;

use animator_look::world::{LightAim, LightFrame, LightPlacement};
use animator_stage::{Lens, LightDraft, LightMark, LightMarks, Stage};
use rikka_app::prelude::*;
use rikka_model::glam::{Mat4, Quat, Vec3};
use rikka_shader_graph::NodeId;

use crate::easy::Follow;
use crate::rig::{Part, Rig, Slide};
use crate::ring_drag::RingDrag;
use crate::{Gesture, Marked};

pub(crate) use paint::Painted;

const AIM: f32 = 130.0;
const KNOB_REACH: f32 = 9.0;
const ICON_REACH: f32 = 12.0;
const STEEPEST: f32 = std::f32::consts::FRAC_PI_2 - 0.01;
const PITCH_RING: usize = 0;
const YAW_RING: usize = 1;
const AIM_RINGS: [bool; 3] = [true, true, false];

#[derive(Clone, Copy, Debug)]
pub(crate) struct Lights<'a> {
    pub(crate) marks: &'a LightMarks,
    pub(crate) chosen: Option<Marked>,
    pub(crate) rect: Rect,
}

impl<'a> Lights<'a> {
    fn lens(&self) -> Lens {
        Lens::new(self.marks.view_projection, self.rect)
    }

    fn chosen(&self) -> Option<(Marked, &'a LightMark)> {
        let chosen = self.chosen?;
        Some((chosen, self.marks.of(&[chosen.node])?))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Press {
    Grabbed,
    Chose(NodeId),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Grip {
    Move(Part),
    Turn(usize),
    Aim,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Rigs {
    pub(crate) moving: Rig,
    pub(crate) aiming: Option<Rig>,
}

impl Rigs {
    pub(crate) fn new(lens: Lens, frame: &LightFrame, aimed: bool, turn: Quat) -> Self {
        let axes = [Vec3::X, Vec3::Y, Vec3::Z].map(|axis| turn * axis);
        let moving = Rig::with_axes(lens, frame.position, axes);
        let aiming = aimed
            .then(|| Rig::with_axes(lens, frame.position, [-frame.across, axes[1], frame.toward]));
        Self { moving, aiming }
    }

    pub(crate) fn knob(&self) -> Option<Vec3> {
        let aiming = self.aiming?;
        Some(aiming.origin + aiming.axes[2] * (AIM * aiming.pixel))
    }

    fn hit(&self, at: Point, chosen: Marked) -> Option<Grip> {
        let aiming = self.aiming.filter(|_| chosen.turnable);
        if let Some(knob) = aiming.and(self.knob())
            && self
                .moving
                .lens
                .project(knob)
                .is_some_and(|spot| spot.distance(at) <= KNOB_REACH)
        {
            return Some(Grip::Aim);
        }
        if chosen.movable
            && let Some(part) = self.moving.hit_sliding(at)
        {
            return Some(Grip::Move(part));
        }
        aiming
            .and_then(|aiming| aiming.hit_ring(at, AIM_RINGS))
            .map(Grip::Turn)
    }
}

#[derive(Clone, Copy, Debug)]
enum Motion {
    Slide(Slide),
    Turn { axis: usize, ring: RingDrag },
    Aim(Follow),
}

#[derive(Clone, Copy, Debug)]
struct Drag {
    node: NodeId,
    grip: Grip,
    rigs: Rigs,
    space: Mat4,
    start: LightPlacement,
    motion: Motion,
    moved: Option<LightPlacement>,
}

#[derive(Debug, Default)]
pub(crate) struct LightGizmo {
    drag: Option<Drag>,
    lit: Option<Grip>,
    lit_icon: Option<NodeId>,
    painted: Painted,
}

fn pickable(mark: &LightMark) -> Option<NodeId> {
    match mark.look.node.as_slice() {
        [node] => Some(*node),
        _ => None,
    }
}

impl LightGizmo {
    fn shown_frame(&self, mark: &LightMark) -> LightFrame {
        match &self.drag {
            Some(drag) if mark.look.node == [drag.node] => drag
                .moved
                .unwrap_or(drag.start)
                .frame()
                .placed_in(drag.space),
            _ => mark.frame,
        }
    }

    fn rigs(&self, lights: &Lights<'_>, mark: &LightMark) -> Rigs {
        Rigs::new(
            lights.lens(),
            &self.shown_frame(mark),
            mark.look.kind.is_aimed(),
            mark.turn(),
        )
    }

    pub(crate) fn press(&mut self, lights: &Lights<'_>, at: Point) -> Option<Press> {
        match self.grab(lights, at) {
            true => Some(Press::Grabbed),
            false => self.pick(lights, at).map(Press::Chose),
        }
    }

    fn grab(&mut self, lights: &Lights<'_>, at: Point) -> bool {
        let Some((chosen, mark)) = lights.chosen() else {
            return false;
        };
        let rigs = self.rigs(lights, mark);
        let Some(grip) = rigs.hit(at, chosen) else {
            return false;
        };
        let lens = rigs.moving.lens;
        let Some(centre) = lens.project(rigs.moving.origin) else {
            return false;
        };
        let motion = match grip {
            Grip::Move(part) => match rigs.moving.slide(part, centre, at) {
                Some(slide) => Motion::Slide(slide),
                None => return false,
            },
            Grip::Turn(axis) => {
                let Some(aiming) = rigs.aiming else {
                    return false;
                };
                Motion::Turn {
                    axis,
                    ring: RingDrag::new(
                        &lens,
                        aiming.origin,
                        aiming.axes[axis],
                        aiming.grip(axis, at),
                        at,
                    ),
                }
            }
            Grip::Aim => {
                let Some(knob) = rigs.knob() else {
                    return false;
                };
                let Some(spot) = lens.project(knob) else {
                    return false;
                };
                Motion::Aim(Follow::facing(&lens, knob, spot, at))
            }
        };
        self.drag = Some(Drag {
            node: chosen.node,
            grip,
            rigs,
            space: mark.space(),
            start: lights.marks.placement(mark),
            motion,
            moved: None,
        });
        true
    }

    fn pick(&self, lights: &Lights<'_>, at: Point) -> Option<NodeId> {
        let lens = lights.lens();
        lights
            .marks
            .marks
            .iter()
            .filter(|mark| mark.look.enabled)
            .filter_map(|mark| {
                let node = pickable(mark)?;
                let away = lens.project(mark.frame.position)?.distance(at);
                (away <= ICON_REACH && lights.chosen.map(|chosen| chosen.node) != Some(node))
                    .then_some((node, away))
            })
            .min_by(|one, two| one.1.total_cmp(&two.1))
            .map(|(node, _)| node)
    }

    pub(crate) fn travel(&mut self, stage: &mut Stage, frame: u32, at: Point) {
        let Some(drag) = &mut self.drag else {
            return;
        };
        let start = drag.start;
        let unturn = drag.space.to_scale_rotation_translation().1.inverse();
        let mut placed = start;
        match &mut drag.motion {
            Motion::Slide(slide) => {
                placed.position = start.position + unturn * slide.reach(&drag.rigs.moving, at);
            }
            Motion::Turn { axis, ring } => {
                let turned = ring.advance(&drag.rigs.moving.lens, at);
                match *axis {
                    PITCH_RING => {
                        placed.aim.pitch = (start.aim.pitch + turned).clamp(-STEEPEST, STEEPEST);
                    }
                    YAW_RING => placed.aim.yaw = start.aim.yaw + turned,
                    _ => {}
                }
            }
            Motion::Aim(follow) => {
                let reached = follow.advance(&drag.rigs.moving.lens, at);
                let from = drag.space.transform_point3(start.position);
                placed.aim = LightAim::toward_near(unturn * (reached - from), start.aim);
                placed.aim.pitch = placed.aim.pitch.clamp(-STEEPEST, STEEPEST);
            }
        }
        drag.moved = Some(placed);
        stage.draft_light(Some(LightDraft {
            node: drag.node,
            frame,
            placement: placed,
        }));
    }

    pub(crate) fn release(&mut self) -> Option<Gesture> {
        let drag = self.drag.take()?;
        let moved = drag.moved.filter(|moved| *moved != drag.start)?;
        Some(Gesture::PlaceLight {
            node: drag.node,
            from: drag.start,
            to: moved,
        })
    }

    pub(crate) fn cancel(&mut self, stage: &mut Stage) -> bool {
        if self.drag.take().is_none() {
            return false;
        }
        stage.draft_light(None);
        true
    }

    pub(crate) fn hover(&mut self, lights: Option<&Lights<'_>>, at: Option<Point>) -> bool {
        let (lit, lit_icon) = match (lights, at) {
            (Some(lights), Some(at)) => {
                let lit = lights
                    .chosen()
                    .and_then(|(chosen, mark)| self.rigs(lights, mark).hit(at, chosen));
                let icon = lit.is_none().then(|| self.pick(lights, at)).flatten();
                (lit, icon)
            }
            _ => (None, None),
        };
        let changed = self.lit != lit || self.lit_icon != lit_icon;
        self.lit = lit;
        self.lit_icon = lit_icon;
        changed
    }

    fn lit(&self) -> Option<Grip> {
        self.drag.as_ref().map(|drag| drag.grip).or(self.lit)
    }
}
