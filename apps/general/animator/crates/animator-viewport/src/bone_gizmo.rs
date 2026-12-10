use animator_cast::{BoneTool, FigureId, MmdAxis, Skeleton};
use animator_motion::Take;
use animator_stage::{Lens, Local, Nudge, Projection, Space, Stage, nudged};
use rikka_app::prelude::*;
use rikka_model::glam::{Quat, Vec3};

use crate::prop::{Handles, Part, Rig, Slide, paint_rig};
use crate::ring_drag::RingDrag;

const AXES: [MmdAxis; 3] = [MmdAxis::X, MmdAxis::Y, MmdAxis::Z];

pub(crate) fn has_handles(tool: BoneTool) -> bool {
    Shown::of(tool).is_some()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Shown {
    Rings,
    Arrows,
}

impl Shown {
    fn of(tool: BoneTool) -> Option<Self> {
        match tool {
            BoneTool::Rotate => Some(Self::Rings),
            BoneTool::Move => Some(Self::Arrows),
            BoneTool::Select | BoneTool::Box => None,
        }
    }

    fn allows(self, part: Part) -> bool {
        match self {
            Self::Rings => matches!(part, Part::Ring(_)),
            Self::Arrows => !matches!(part, Part::Ring(_)),
        }
    }

    fn handles(self) -> Handles {
        match self {
            Self::Rings => Handles::Rings,
            Self::Arrows => Handles::Arrows,
        }
    }
}

#[derive(Clone, Copy, Debug)]
enum Motion {
    Slide(Slide),
    Turn { axis: usize, ring: RingDrag },
}

#[derive(Clone, Debug)]
struct Drag {
    figure: FigureId,
    part: Part,
    rig: Rig,
    motion: Motion,
    space: Space,
    starts: Vec<(usize, Local, Quat)>,
}

#[derive(Debug, Default)]
pub(crate) struct BoneGizmo {
    drag: Option<Drag>,
    lit: Option<Part>,
}

pub(crate) struct Bones<'a> {
    pub(crate) figure: FigureId,
    pub(crate) projection: &'a Projection,
    pub(crate) skeleton: &'a Skeleton,
    pub(crate) take: &'a Take,
    pub(crate) chosen: Vec<usize>,
    pub(crate) tool: BoneTool,
    pub(crate) space: Space,
    pub(crate) frame: u32,
}

impl Bones<'_> {
    fn shown(&self) -> Option<Shown> {
        let shown = Shown::of(self.tool)?;
        let primary = self.skeleton.bone(*self.chosen.first()?)?;
        let fits = match shown {
            Shown::Rings => primary.turns,
            Shown::Arrows => primary.moves,
        };
        fits.then_some(shown)
    }

    fn rig(&self, rect: Rect) -> Option<Rig> {
        let primary = *self.chosen.first()?;
        let world = self.projection.worlds.get(primary)?;
        let (_, rotation, origin) = world.to_scale_rotation_translation();
        let turned = match self.space {
            Space::Global => Quat::IDENTITY,
            Space::Local => rotation,
        };
        let lens = Lens::new(self.projection.view_projection, rect);
        Some(Rig::with_axes(
            lens,
            origin,
            AXES.map(|axis| turned * axis_of(axis)),
        ))
    }

    fn hit(&self, rect: Rect, at: Point) -> Option<(Rig, Part)> {
        let shown = self.shown()?;
        let rig = self.rig(rect)?;
        let part = rig.hit(at).filter(|part| shown.allows(*part))?;
        Some((rig, part))
    }
}

fn axis_of(axis: MmdAxis) -> Vec3 {
    let turn = axis.turn(1.0);
    Vec3::new(turn.x, turn.y, turn.z).normalize_or(Vec3::X)
}

impl BoneGizmo {
    pub(crate) fn press(
        &mut self,
        bones: &Bones<'_>,
        stage: &Stage,
        rect: Rect,
        at: Point,
    ) -> bool {
        let Some((rig, part)) = bones.hit(rect, at) else {
            return false;
        };
        let Some(centre) = rig.lens.project(rig.origin) else {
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
        let starts = bones
            .chosen
            .iter()
            .filter_map(|index| {
                let bone = bones.skeleton.bone(*index)?;
                let base =
                    stage.local_at(bones.figure, bones.frame, bones.take, *index, &bone.name);
                Some((*index, base, bones.projection.turn_above(*index)))
            })
            .collect();
        self.drag = Some(Drag {
            figure: bones.figure,
            part,
            rig,
            motion,
            space: bones.space,
            starts,
        });
        true
    }

    pub(crate) fn travel(&mut self, stage: &mut Stage, skeleton: &Skeleton, frame: u32, at: Point) {
        let Some(drag) = &mut self.drag else {
            return;
        };
        let rig = drag.rig;
        let moved: Vec<(usize, Local)> = match &mut drag.motion {
            Motion::Turn { axis, ring } => {
                let turned = ring.advance(&rig.lens, at);
                drag.starts
                    .iter()
                    .filter_map(|(index, start, parent)| {
                        let bone = skeleton.bone(*index).filter(|bone| bone.turns)?;
                        let nudge = Nudge::Turn(AXES[*axis], turned);
                        Some((*index, nudged(*start, nudge, drag.space, *parent, bone)))
                    })
                    .collect()
            }
            Motion::Slide(slide) => {
                let reached = slide.reach(&rig, at);
                drag.starts
                    .iter()
                    .filter(|(index, _, _)| skeleton.bone(*index).is_some_and(|bone| bone.moves))
                    .map(|(index, start, parent)| {
                        let local = Local {
                            translation: start.translation + parent.inverse() * reached,
                            ..*start
                        };
                        (*index, local)
                    })
                    .collect()
            }
        };
        for (index, local) in moved {
            stage.hold(drag.figure, frame, index, local);
        }
    }

    pub(crate) fn release(&mut self) {
        self.drag = None;
    }

    pub(crate) fn cancel(&mut self, stage: &mut Stage, frame: u32) -> bool {
        let Some(drag) = self.drag.take() else {
            return false;
        };
        for (index, start, _) in drag.starts {
            stage.hold(drag.figure, frame, index, start);
        }
        true
    }

    pub(crate) fn hover(
        &mut self,
        bones: Option<&Bones<'_>>,
        rect: Rect,
        at: Option<Point>,
    ) -> bool {
        let lit = bones
            .zip(at)
            .and_then(|(bones, at)| bones.hit(rect, at))
            .map(|(_, part)| part);
        std::mem::replace(&mut self.lit, lit) != lit
    }

    pub(crate) fn paint(&self, ctx: &mut PaintCtx<'_>, bones: &Bones<'_>, rect: Rect) {
        let (Some(shown), Some(rig)) = (bones.shown(), bones.rig(rect)) else {
            return;
        };
        let lit = self.drag.as_ref().map(|drag| drag.part).or(self.lit);
        paint_rig(ctx, &rig, rect, lit, shown.handles());
    }
}
