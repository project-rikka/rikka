use std::sync::{Arc, MutexGuard};
use std::time::Instant;

use animator_body::{Body, Faces, MorphWeights};
use animator_cast::{BoneTool, FigureId, PropRole, Resolution, Skeleton, TakePlayback};
use animator_cloth::Brush;
use animator_fluid::EmitterId;
use animator_motion::Take;
use animator_sheet::Lane;
use animator_sound::TrackId;
use animator_stage::{Aiming, Lens, Nudge, Pending, SharedStage, Space, Stage, nudged};
use animator_timeline::Timeline;
use animator_transport::Transport;
use rikka_app::prelude::*;
use rikka_physics_tailor::PieceKey;
use rikka_shader_graph::NodeId;
use rikka_types::PixelSize;
use rikka_ui::DRAG_SLOP;
use rikka_viewport::Viewport3d;

use crate::Gesture;
use crate::bone_gizmo::{self, BoneGizmo, Bones};
use crate::cameras::{self, Cameras, Chip};
use crate::cloth::{self, ClothOverlay, Stroke};
use crate::easy::{self, CancelOutcome, DragUpdate, PressOutcome, Scene};
use crate::emitter::EmitterGizmo;
use crate::fluid::{self, Gizmo};
use crate::handles::{self, Handle, Layout, Offer, Target};
use crate::light::{LightGizmo, Lights, Press};
use crate::overlay::{self, Lettering};
use crate::prop::{self, PropGizmo};
use crate::speaker::{SpeakerGizmo, SpeakerMark, Speakers};
use crate::surface::{self, Picker, SurfaceAim};
use crate::tracing::Tracing;
use crate::wind::{self, Grip};

#[derive(Clone, Debug)]
pub struct FigureAim {
    pub id: FigureId,
    pub skeleton: Arc<Skeleton>,
    pub body: Option<Arc<Body>>,
    pub faces: Arc<Faces>,
    pub take: Arc<Take>,
    pub playback: Option<Arc<TakePlayback>>,
    pub paths: bool,
    pub chosen: Option<animator_solve::Handle>,
    pub tool: Option<BoneTool>,
}

impl PartialEq for FigureAim {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
            && self.paths == other.paths
            && self.tool == other.tool
            && self.chosen == other.chosen
            && Arc::ptr_eq(&self.skeleton, &other.skeleton)
            && Arc::ptr_eq(&self.take, &other.take)
            && Arc::ptr_eq(&self.faces, &other.faces)
            && match (&self.playback, &other.playback) {
                (Some(one), Some(two)) => Arc::ptr_eq(one, two),
                (one, two) => one.is_none() && two.is_none(),
            }
            && match (&self.body, &other.body) {
                (Some(one), Some(two)) => Arc::ptr_eq(one, two),
                (one, two) => one.is_none() && two.is_none(),
            }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ClothAim {
    pub id: FigureId,
    pub brush: Brush,
    pub piece: Option<PieceKey>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Marked {
    pub node: NodeId,
    pub movable: bool,
    pub turnable: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Aim {
    Idle,
    Figure(FigureAim),
    Cloth(ClothAim),
    Emitter(EmitterId),
    Camera,
    Wind,
    Prop(PropRole),
    Speaker(TrackId),
    Surface(SurfaceAim),
}

pub struct Screen {
    viewport: Viewport3d,
    stage: SharedStage,
    transport: Transport,
    timeline: Timeline,
    aim: Aim,
    marked: Option<Marked>,
    speakers: Vec<SpeakerMark>,
    resolution: Resolution,
    tracing: Option<Tracing>,
    lettering: Lettering,
    on_gesture: Handler<(Gesture,)>,
}

#[derive(Debug, Default)]
pub struct ScreenState {
    frame: Rect,
    grab: Option<Grab>,
    lit: Option<Handle>,
    space: Space,
    easy: easy::EasyDragState,
    gizmo: Gizmo,
    emitter: EmitterGizmo,
    light: LightGizmo,
    prop: PropGizmo,
    speaker: SpeakerGizmo,
    grip: Grip,
    stroke: Option<Stroke>,
    pointer: Option<Point>,
    clicked: Option<Point>,
    bones: BoneGizmo,
    boxing: Option<Boxing>,
    chip: Chip,
    refused: bool,
    picker: Picker,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Boxing {
    from: Point,
    to: Point,
    adding: bool,
}

impl Boxing {
    fn area(&self) -> Rect {
        let (left, top) = (self.from.x.min(self.to.x), self.from.y.min(self.to.y));
        Rect::new(
            left,
            top,
            (self.from.x - self.to.x).abs(),
            (self.from.y - self.to.y).abs(),
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Grab {
    View(Point, Hold),
    Handle(Handle, Modifiers),
    Easy,
    Gizmo,
    Emitter,
    Light,
    Prop,
    Speaker,
    Vane,
    Paint,
    Bones,
    Boxing,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Hold {
    Turn,
    Slide,
}

impl Screen {
    pub fn new<Marker>(
        viewport: &Viewport3d,
        stage: &SharedStage,
        transport: &Transport,
        timeline: &Timeline,
        aim: Aim,
        on_gesture: impl IntoHandler<(Gesture,), (), Marker>,
    ) -> Self {
        Self {
            viewport: viewport.clone(),
            stage: Arc::clone(stage),
            transport: transport.clone(),
            timeline: timeline.clone(),
            aim,
            marked: None,
            speakers: Vec::new(),
            resolution: Resolution::default(),
            tracing: None,
            lettering: Lettering {
                global: tr!("animator.handles.global"),
                local: tr!("animator.handles.local"),
            },
            on_gesture: on_gesture.into_handler(),
        }
    }

    pub fn framed(mut self, resolution: Resolution) -> Self {
        self.resolution = resolution;
        self
    }

    pub fn marking(mut self, marked: Option<Marked>) -> Self {
        self.marked = marked;
        self
    }

    pub fn speakers(mut self, speakers: Vec<SpeakerMark>) -> Self {
        self.speakers = speakers;
        self
    }

    pub fn tracing(mut self, tracing: Tracing) -> Self {
        self.tracing = Some(tracing);
        self
    }

    fn chosen_speaker(&self) -> Option<TrackId> {
        match self.aim {
            Aim::Speaker(track) => Some(track),
            _ => None,
        }
    }

    fn speakers_on<'a>(&'a self, stage: &'a Stage, rect: Rect) -> Speakers<'a> {
        Speakers {
            frames: stage.speaker_frames(),
            marks: match self.transport.is_playing() {
                true => &[],
                false => &self.speakers,
            },
            chosen: self.chosen_speaker(),
            rect,
        }
    }

    fn movable(&self) -> Option<NodeId> {
        self.marked
            .filter(|marked| marked.movable)
            .map(|marked| marked.node)
    }

    fn stage(&self) -> MutexGuard<'_, Stage> {
        self.stage.lock()
    }

    fn lights_on<'a>(&self, stage: &'a Stage, rect: Rect) -> Option<Lights<'a>> {
        if self.transport.is_playing() {
            return None;
        }
        Some(Lights {
            marks: stage.light_marks()?,
            chosen: self.marked,
            rect,
        })
    }

    fn is_easy(&self) -> bool {
        matches!(&self.aim, Aim::Figure(figure_aim) if figure_aim.body.is_some())
    }

    fn surface_aim(&self) -> Option<SurfaceAim> {
        match self.aim {
            Aim::Surface(aim) => Some(aim),
            _ => None,
        }
    }

    fn pick(&self, aim: SurfaceAim, frame: Rect, position: Point, ctx: &mut EventCtx<'_>) {
        let reply = {
            let mut stage = self.stage();
            let Some(ray) = surface::ray_at(&stage, frame, position) else {
                return;
            };
            stage.pick(ray, aim.filter)
        };
        surface::deliver(&self.on_gesture, aim.purpose, reply, ctx);
    }

    pub(super) fn scene(&self, frame: Rect) -> Option<Scene> {
        self.scene_with(frame, false)
    }

    fn scene_with(&self, frame: Rect, feeling: bool) -> Option<Scene> {
        let Aim::Figure(figure_aim) = &self.aim else {
            return None;
        };
        let body = figure_aim.body.clone()?;
        if self.transport.is_playing() {
            return None;
        }
        let at = self.transport.frame();
        let mut stage = self.stage();
        let cloth_snapshot = match feeling {
            true => stage.cloth_snapshot(),
            false => None,
        };
        let graspable = stage.graspable();
        let projection = stage
            .projection()
            .filter(|projection| projection.figure == figure_aim.id)?;
        let human = projection.human.clone()?;
        let view_projection = projection.view_projection;
        let carry = projection.carry;
        let grips = projection.grips.clone();
        let pending = stage.pending_at(figure_aim.id, at);
        let morphs = pending.map_or_else(MorphWeights::default, |pending| pending.morphs.clone());
        let pose_sample = pending.and_then(Pending::posture).map_or_else(
            || figure_aim.take.sample(at as f32, body.rest_pose()),
            |posture| posture.pose_sample.clone(),
        );
        let part = match self.timeline.chosen_lane() {
            Some(Lane::Part(part)) => Some(part),
            _ => None,
        };
        Some(Scene {
            id: figure_aim.id,
            motion_bake: figure_aim
                .playback
                .as_ref()
                .and_then(|playback| playback.motion_bake().cloned()),
            take: Arc::clone(&figure_aim.take),
            lens: Lens::new(view_projection * carry, frame),
            world: Lens::new(view_projection, frame),
            shown: human,
            frame: at,
            pose_sample,
            part,
            chosen: figure_aim.chosen,
            paths: figure_aim.paths,
            cloth_snapshot,
            graspable,
            grips,
            body,
            faces: Arc::clone(&figure_aim.faces),
            morphs,
        })
    }

    fn with_aiming<R>(&self, read: impl FnOnce(Option<&Aiming>) -> R) -> R {
        let stage = self.stage();
        let aiming = match self.aim {
            Aim::Emitter(id) => stage.aiming().filter(|aiming| aiming.emitter == id),
            _ => None,
        };
        read(aiming)
    }

    fn offer(&self) -> Offer {
        let still = !self.transport.is_playing();
        match &self.aim {
            Aim::Figure(figure_aim) if still && figure_aim.body.is_none() => {
                let bone = self
                    .timeline
                    .chosen_bone(&figure_aim.skeleton)
                    .and_then(|bone| figure_aim.skeleton.bone(bone));
                Offer {
                    target: bone.map(|_| Target::Bone),
                    turns: bone.is_some_and(|bone| bone.turns),
                    slides: bone.is_some_and(|bone| bone.moves),
                }
            }
            Aim::Camera if still => Offer {
                target: Some(Target::Camera),
                turns: true,
                slides: true,
            },
            Aim::Idle
            | Aim::Figure(_)
            | Aim::Cloth(_)
            | Aim::Emitter(_)
            | Aim::Camera
            | Aim::Wind
            | Aim::Prop(_)
            | Aim::Speaker(_)
            | Aim::Surface(_) => Offer {
                target: None,
                turns: false,
                slides: false,
            },
        }
    }

    fn press(
        &self,
        state: &mut ScreenState,
        frame: Rect,
        position: Point,
        modifiers: Modifiers,
        ctx: &mut EventCtx<'_>,
    ) -> Option<Grab> {
        let viewing = Some(Grab::View(
            position,
            hold(PointerButton::Primary, modifiers),
        ));
        if self.surface_aim().is_some() {
            return viewing;
        }
        let pressed = {
            let stage = self.stage();
            self.lights_on(&stage, frame)
                .and_then(|lights| state.light.press(&lights, position))
        };
        match pressed {
            Some(Press::Grabbed) => {
                ctx.request_focus();
                return Some(Grab::Light);
            }
            Some(Press::Chose(node)) => {
                ctx.call(&self.on_gesture, (Gesture::ChooseLight(node),));
                return None;
            }
            None => {}
        }
        if let Some(Marked {
            node,
            movable: true,
            ..
        }) = self.marked
            && !self.transport.is_playing()
            && self
                .stage()
                .emitter_marks()
                .is_some_and(|marks| state.emitter.press(marks, node, frame, position))
        {
            return Some(Grab::Emitter);
        }
        if let Aim::Prop(role) = self.aim
            && !self.transport.is_playing()
            && self
                .stage()
                .prop_frame()
                .filter(|placed| placed.role == role)
                .is_some_and(|placed| state.prop.press(placed, frame, position))
        {
            return Some(Grab::Prop);
        }
        if let Aim::Speaker(track) = self.aim
            && !self.transport.is_playing()
            && self
                .stage()
                .speaker_frame(track)
                .is_some_and(|speaker| state.speaker.press(speaker, frame, position))
        {
            return Some(Grab::Speaker);
        }
        let chosen = {
            let stage = self.stage();
            state
                .speaker
                .choose(&self.speakers_on(&stage, frame), position)
        };
        if let Some(gesture) = chosen {
            ctx.call(&self.on_gesture, (gesture,));
            return None;
        }
        if self.is_easy() {
            let Some(scene) = self.scene(frame) else {
                return viewing;
            };
            let restore = self
                .stage()
                .pending_at(scene.id, scene.frame)
                .and_then(Pending::posture)
                .cloned();
            return match state.easy.press(&scene, position, modifiers, restore) {
                PressOutcome::Grabbed => {
                    ctx.request_focus();
                    Some(Grab::Easy)
                }
                PressOutcome::ReleaseHold(hold) => {
                    ctx.call(&self.on_gesture, (Gesture::ReleaseHold(scene.id, hold),));
                    None
                }
                PressOutcome::Ignored => {
                    state.clicked = Some(position);
                    viewing
                }
            };
        }
        if let Aim::Cloth(clothed) = self.aim
            && !self.transport.is_playing()
            && !modifiers.shift
        {
            let stage = self.stage();
            state.stroke = Stroke::begin(
                &stage,
                clothed.id,
                &clothed.brush,
                frame,
                position,
                modifiers.control,
            );
            return match state.stroke {
                Some(_) => Some(Grab::Paint),
                None => viewing,
            };
        }
        if !self.transport.is_playing()
            && self.with_aiming(|aiming| {
                aiming.is_some_and(|aiming| state.gizmo.press(aiming, frame, position, modifiers))
            })
        {
            return Some(Grab::Gizmo);
        }
        if self.aim == Aim::Wind && !self.transport.is_playing() {
            let pressed = self
                .stage()
                .vane()
                .is_some_and(|vane| state.grip.press(vane, frame, position));
            if pressed {
                return Some(Grab::Vane);
            }
        }
        if let Some(handle) = Layout::new(frame).hit(position, self.offer()) {
            if handle == Handle::Space {
                state.space = match state.space {
                    Space::Global => Space::Local,
                    Space::Local => Space::Global,
                };
                return None;
            }
            return Some(Grab::Handle(handle, modifiers));
        }
        if self.press_bones(state, frame, position) {
            return Some(Grab::Bones);
        }
        if let Aim::Figure(figure_aim) = &self.aim
            && !self.transport.is_playing()
        {
            let stage = self.stage();
            let picked = stage
                .projection()
                .filter(|projection| projection.figure == figure_aim.id)
                .and_then(|projection| {
                    overlay::bone_at(projection, &figure_aim.skeleton, frame, position)
                });
            drop(stage);
            if let Some(bone) = picked.and_then(|bone| figure_aim.skeleton.bone(bone)) {
                let lane = Lane::Bone(bone.name.clone());
                match modifiers.shift || modifiers.control {
                    true => self.timeline.toggle_lane(lane),
                    false => self.timeline.choose_lane(lane),
                }
                return None;
            }
            if figure_aim.tool == Some(BoneTool::Box) {
                state.boxing = Some(Boxing {
                    from: position,
                    to: position,
                    adding: modifiers.shift || modifiers.control,
                });
                return Some(Grab::Boxing);
            }
        }
        viewing
    }

    fn bones_of<'a>(
        &self,
        stage: &'a Stage,
        figure_aim: &'a FigureAim,
        space: Space,
    ) -> Option<Bones<'a>> {
        self.bones_with(stage, figure_aim, space, || {
            self.timeline.chosen_bones(&figure_aim.skeleton)
        })
    }

    fn bones_with<'a>(
        &self,
        stage: &'a Stage,
        figure_aim: &'a FigureAim,
        space: Space,
        chosen: impl FnOnce() -> Vec<usize>,
    ) -> Option<Bones<'a>> {
        let tool = figure_aim
            .tool
            .filter(|tool| bone_gizmo::has_handles(*tool))?;
        if figure_aim.body.is_some() || self.transport.is_playing() {
            return None;
        }
        let projection = stage
            .projection()
            .filter(|projection| projection.figure == figure_aim.id)?;
        Some(Bones {
            figure: figure_aim.id,
            projection,
            skeleton: &figure_aim.skeleton,
            take: &figure_aim.take,
            chosen: chosen(),
            tool,
            space,
            frame: self.transport.frame(),
        })
    }

    fn press_bones(&self, state: &mut ScreenState, frame: Rect, position: Point) -> bool {
        let Aim::Figure(figure_aim) = &self.aim else {
            return false;
        };
        let stage = self.stage();
        self.bones_of(&stage, figure_aim, state.space)
            .is_some_and(|bones| state.bones.press(&bones, &stage, frame, position))
    }

    fn box_bones(&self, boxing: Boxing, frame: Rect) {
        let Aim::Figure(figure_aim) = &self.aim else {
            return;
        };
        let stage = self.stage();
        let Some(projection) = stage
            .projection()
            .filter(|projection| projection.figure == figure_aim.id)
        else {
            return;
        };
        let mut lanes = match boxing.adding {
            true => self.timeline.chosen_lanes(),
            false => Vec::new(),
        };
        for index in overlay::bones_within(projection, &figure_aim.skeleton, frame, boxing.area()) {
            if let Some(bone) = figure_aim.skeleton.bone(index) {
                let lane = Lane::Bone(bone.name.clone());
                if !lanes.contains(&lane) {
                    lanes.push(lane);
                }
            }
        }
        drop(stage);
        if !lanes.is_empty() || !boxing.adding {
            self.timeline.mark_lanes(lanes);
        }
    }

    fn drag_handle(&self, handle: Handle, travel: Point, modifiers: Modifiers, space: Space) {
        let rise = -travel.y;
        match (handle, &self.aim) {
            (Handle::Turn(axis), Aim::Camera) => {
                let radians = handles::camera_turn(rise, modifiers);
                self.stage()
                    .reframe(|shot, _| shot.turn_about(axis, radians));
            }
            (Handle::Slide(axis), Aim::Camera) => {
                let units = handles::camera_slide(rise, modifiers);
                self.stage()
                    .reframe(|shot, mounted| shot.slide_along(axis, units, mounted));
            }
            (Handle::Turn(axis), Aim::Figure(figure_aim)) => {
                let nudge = Nudge::Turn(axis, handles::bone_turn(rise, modifiers));
                self.nudge(figure_aim, nudge, space);
            }
            (Handle::Slide(axis), Aim::Figure(figure_aim)) => {
                let nudge = Nudge::Slide(axis, handles::bone_slide(axis, rise, modifiers));
                self.nudge(figure_aim, nudge, space);
            }
            (
                Handle::Turn(_) | Handle::Slide(_),
                Aim::Idle
                | Aim::Cloth(_)
                | Aim::Emitter(_)
                | Aim::Wind
                | Aim::Prop(_)
                | Aim::Speaker(_)
                | Aim::Surface(_),
            )
            | (Handle::Space, _) => {}
        }
    }

    fn nudge(&self, figure_aim: &FigureAim, nudge: Nudge, space: Space) {
        let frame = self.transport.frame();
        let mut stage = self.stage();
        let parents: Vec<_> = {
            let projection = stage
                .projection()
                .filter(|projection| projection.figure == figure_aim.id);
            self.timeline
                .chosen_bones(&figure_aim.skeleton)
                .into_iter()
                .map(|index| {
                    let parent = projection
                        .map(|projection| projection.turn_above(index))
                        .unwrap_or_default();
                    (index, parent)
                })
                .collect()
        };
        for (index, parent) in parents {
            let Some(bone) = figure_aim.skeleton.bone(index) else {
                continue;
            };
            let fits = match nudge {
                Nudge::Turn(..) => bone.turns,
                Nudge::Slide(..) => bone.moves,
            };
            if !fits {
                continue;
            }
            let base = stage.local_at(figure_aim.id, frame, &figure_aim.take, index, &bone.name);
            let moved = nudged(base, nudge, space, parent, bone);
            stage.hold(figure_aim.id, frame, index, moved);
        }
    }

    fn light(
        &self,
        state: &mut ScreenState,
        frame: Rect,
        position: Option<Point>,
        ctx: &mut EventCtx<'_>,
    ) {
        if let Some(aim) = self.surface_aim() {
            state.picker.hover(&mut self.stage(), &aim, frame, position);
            return;
        }
        if state.emitter.hover(
            self.stage().emitter_marks(),
            self.movable(),
            frame,
            position,
        ) {
            ctx.request_paint();
        }
        let lit = {
            let stage = self.stage();
            let lights = self.lights_on(&stage, frame);
            state.light.hover(lights.as_ref(), position)
        };
        if lit {
            ctx.request_paint();
        }
        if let Aim::Prop(role) = self.aim {
            let stage = self.stage();
            let placed = stage.prop_frame().filter(|placed| placed.role == role);
            if state.prop.hover(placed, frame, position) {
                ctx.request_paint();
            }
        }
        let lit = {
            let stage = self.stage();
            state
                .speaker
                .hover(&self.speakers_on(&stage, frame), position)
        };
        if lit {
            ctx.request_paint();
        }
        if matches!(self.aim, Aim::Cloth(_)) {
            if state.pointer != position {
                state.pointer = position;
                ctx.request_paint();
            }
            return;
        }
        if self.is_easy() {
            if let Some(scene) = self.scene(frame)
                && state.easy.hover(&scene, position)
            {
                ctx.request_paint();
            }
            return;
        }
        if matches!(self.aim, Aim::Emitter(_))
            && self.with_aiming(|aiming| state.gizmo.hover(aiming, frame, position))
        {
            ctx.request_paint();
        }
        if self.aim == Aim::Wind && state.grip.hover(self.stage().vane(), frame, position) {
            ctx.request_paint();
        }
        if let Aim::Figure(figure_aim) = &self.aim {
            let lit = {
                let stage = self.stage();
                let bones = self.bones_of(&stage, figure_aim, state.space);
                state.bones.hover(bones.as_ref(), frame, position)
            };
            if lit {
                ctx.request_paint();
            }
        }
        let highlighted =
            position.and_then(|position| Layout::new(frame).hit(position, self.offer()));
        if state.lit != highlighted {
            state.lit = highlighted;
            ctx.request_paint();
        }
    }

    fn travel(
        &self,
        state: &mut ScreenState,
        frame: Rect,
        position: Point,
        ctx: &mut EventCtx<'_>,
    ) {
        let Some(scene) = self.scene_with(frame, state.easy.feels()) else {
            return;
        };
        match state.easy.travel(&scene, position) {
            Some(DragUpdate::Pose(posture)) => {
                self.stage().preview(scene.id, scene.frame, *posture);
                ctx.request_paint();
            }
            Some(DragUpdate::Express(expression, weight)) => {
                ctx.call(&self.on_gesture, (Gesture::Express(expression, weight),));
                ctx.request_paint();
            }
            None if state.easy.feels() => ctx.request_paint(),
            None => {}
        }
    }

    fn shift(&self, state: &mut ScreenState, pressed: bool, ctx: &mut EventCtx<'_>) {
        let Some(scene) = self.scene_with(state.frame, state.easy.feels()) else {
            return;
        };
        if let Some(posture) = state.easy.shift(&scene, pressed) {
            self.stage().preview(scene.id, scene.frame, posture);
            ctx.request_paint();
        }
    }

    fn release_easy_drag(&self, state: &mut ScreenState, frame: Rect, ctx: &mut EventCtx<'_>) {
        let Some(scene) = self.scene_with(frame, state.easy.feels()) else {
            state.easy.drop_grab();
            self.stage().release();
            return;
        };
        let released = state.easy.release(&scene);
        if let Some(part) = released.part() {
            self.timeline.choose_lane(Lane::Part(part));
        }
        if let Some(gesture) = released.gesture {
            ctx.call(&self.on_gesture, (gesture,));
        }
        if let Some(marker) = released.marker {
            ctx.call(&self.on_gesture, (Gesture::Focus(Some(marker)),));
        }
    }

    fn place(&self, state: &mut ScreenState, frame: Rect, position: Point, ctx: &mut EventCtx<'_>) {
        if let Some(marks) = self.stage().emitter_marks() {
            state.emitter.travel(marks, frame, position);
        }
        ctx.request_paint();
    }

    fn pour(&self, state: &mut ScreenState, frame: Rect, position: Point, ctx: &mut EventCtx<'_>) {
        let at = self.transport.frame();
        state.gizmo.travel(&mut self.stage(), at, frame, position);
        ctx.request_paint();
    }

    fn paint_cloth(
        &self,
        state: &mut ScreenState,
        frame: Rect,
        position: Point,
        ctx: &mut EventCtx<'_>,
    ) {
        let (Aim::Cloth(clothed), Some(stroke)) = (&self.aim, state.stroke.as_mut()) else {
            return;
        };
        state.pointer = Some(position);
        stroke.reach(&self.stage(), &clothed.brush, frame, position);
        ctx.request_paint();
    }

    fn end_stroke(&self, state: &mut ScreenState, ctx: &mut EventCtx<'_>) {
        if let Some((figure, cloth_settings)) = state.stroke.take().and_then(Stroke::finish) {
            ctx.call(&self.on_gesture, (Gesture::Tailor(figure, cloth_settings),));
        }
    }

    fn blow(&self, state: &mut ScreenState, frame: Rect, position: Point, ctx: &mut EventCtx<'_>) {
        let at = self.transport.frame();
        state.grip.travel(&mut self.stage(), at, frame, position);
        ctx.request_paint();
    }

    fn release_gizmo(
        &self,
        state: &mut ScreenState,
        frame: Rect,
        position: Point,
        ctx: &mut EventCtx<'_>,
    ) {
        let released = self.with_aiming(|aiming| state.gizmo.release(aiming, frame, position));
        if let Some(gesture) = released {
            ctx.call(&self.on_gesture, (gesture,));
        }
    }

    fn cancel(&self, state: &mut ScreenState, frame: Rect, ctx: &mut EventCtx<'_>) {
        state.grab = None;
        ctx.release_pointer();
        ctx.keep_focus();
        ctx.request_paint();
        if state.stroke.take().is_some()
            || state.emitter.cancel()
            || state.light.cancel(&mut self.stage())
            || state.prop.cancel(&mut self.stage())
            || state
                .bones
                .cancel(&mut self.stage(), self.transport.frame())
            || state.boxing.take().is_some()
        {
            return;
        }
        if let Some(reverted) = state.speaker.cancel() {
            ctx.call(&self.on_gesture, (reverted,));
            return;
        }
        if let Aim::Emitter(id) = self.aim
            && state.gizmo.cancel(&mut self.stage(), id)
        {
            return;
        }
        if state.grip.cancel(&mut self.stage()) {
            return;
        }
        let Some(cancelled) = state.easy.cancel() else {
            return;
        };
        let Some(scene) = self.scene(frame) else {
            return;
        };
        match cancelled {
            CancelOutcome::Restore(posture) => {
                self.stage().preview(scene.id, scene.frame, *posture)
            }
            CancelOutcome::Release => self.stage().discard_pending_pose(scene.id, scene.frame),
            CancelOutcome::Express(expression, weight) => {
                ctx.call(&self.on_gesture, (Gesture::Express(expression, weight),));
            }
        }
    }
}

impl Widget for Screen {
    type State = ScreenState;

    fn paint(&self, state: &mut ScreenState, ctx: &mut PaintCtx<'_>) {
        let scale = ctx.scale();
        let frame = self.resolution.frame_in(ctx.bounds(), scale);
        state.frame = frame;
        if frame.is_empty() {
            return;
        }
        self.transport.time();
        let playing = self.transport.is_playing();

        let backdrop = if ctx.theme().is_dark() {
            Color::BLACK
        } else {
            Color::WHITE
        };
        ctx.draw_quad(Quad::new(frame).fill(backdrop));
        let width = (frame.width() * scale).round() as u32;
        let height = (frame.height() * scale).round() as u32;
        let picking = self.surface_aim();
        state
            .picker
            .poll(&mut self.stage(), picking.as_ref(), frame);
        let stage = self.stage();
        if let Some(due) = stage.next_draw(Instant::now(), PixelSize::new(width, height)) {
            ctx.wake_at(due);
        }
        stage.watchers().watch(ctx.handle());
        if let Some(texture) = self.viewport.drawn_at(frame, width, height) {
            ctx.draw_image(frame, (texture, Size::new(width as f32, height as f32)));
        }
        if let Some(tracing) = &self.tracing {
            tracing.paint(ctx, frame, PixelSize::new(width, height));
        }
        state.picker.paint_hint(ctx, frame, picking.as_ref());
        if picking.is_some() {
            return;
        }
        if let Some(marked) = self.marked
            && let Some(marks) = stage.emitter_marks()
        {
            state.emitter.paint(ctx, marks, marked, frame);
        }
        if let Some(lights) = self.lights_on(&stage, frame) {
            state.light.paint(ctx, &lights);
        }
        if let Aim::Prop(role) = self.aim
            && !playing
            && let Some(placed) = stage.prop_frame().filter(|placed| placed.role == role)
        {
            prop::paint(ctx, placed, frame, &state.prop);
        }
        let cameras = Cameras {
            marks: stage.camera_marks(),
            chosen: match self.aim {
                Aim::Prop(PropRole::Item(id)) => Some(id),
                _ => None,
            },
            aspect: self.resolution.width() as f32 / self.resolution.height().max(1) as f32,
            rect: frame,
            outlined: !playing,
            refused: state.refused,
        };
        cameras::paint(ctx, &cameras);
        state.chip.paint(ctx, &cameras);
        state.speaker.paint(ctx, &self.speakers_on(&stage, frame));
        if let Aim::Figure(figure_aim) = &self.aim
            && figure_aim.body.is_none()
            && !playing
            && let Some(projection) = stage
                .projection()
                .filter(|projection| projection.figure == figure_aim.id)
        {
            let chosen = self.timeline.chosen_bones(&figure_aim.skeleton);
            overlay::paint_bones(ctx, projection, &figure_aim.skeleton, frame, &chosen);
            if let Some(bones) = self.bones_with(&stage, figure_aim, state.space, || chosen) {
                state.bones.paint(ctx, &bones, frame);
            }
        }
        if let Aim::Cloth(clothed) = self.aim
            && let Some(paint_surface) = stage
                .paint_surface()
                .filter(|paint_surface| paint_surface.figure == clothed.id)
            && let Some(figure_cloth) = stage.figure_cloth_for(clothed.id)
        {
            let cloth_settings = match &state.stroke {
                Some(stroke) if stroke.figure() == clothed.id => stroke.working(),
                _ => figure_cloth.cloth_settings.as_ref(),
            };
            let shown = ClothOverlay {
                paint_surface,
                cloth_settings,
                analysis: figure_cloth.analysis.as_deref(),
                piece: clothed.piece,
                tool: clothed.brush.tool,
                brush: state
                    .pointer
                    .filter(|_| !playing)
                    .map(|at| (at, clothed.brush.radius)),
            };
            cloth::paint(ctx, &shown, frame);
            return;
        }
        drop(stage);
        if self.is_easy() {
            if let Some(scene) = self.scene_with(frame, state.easy.feels()) {
                easy::paint(ctx, &scene, &state.easy);
            }
            return;
        }
        self.with_aiming(|aiming| {
            if let Some(aiming) = aiming {
                fluid::paint(ctx, aiming, frame, &state.gizmo);
            }
        });
        if self.aim == Aim::Wind
            && let Some(vane) = self.stage().vane()
        {
            wind::paint(ctx, vane, frame, &state.grip);
        }
        let highlighted = match state.grab {
            Some(Grab::Handle(handle, _)) => Some(handle),
            _ => state.lit,
        };
        overlay::paint_handles(
            ctx,
            &Layout::new(frame),
            self.offer(),
            state.space,
            highlighted,
            &self.lettering,
        );
        if let Some(boxing) = state.boxing {
            overlay::paint_box(ctx, boxing.area(), frame);
        }
    }

    fn event(&self, state: &mut ScreenState, event: &Event, ctx: &mut EventCtx<'_>) {
        let frame = state.frame;
        match *event {
            Event::PointerPressed {
                position,
                button,
                modifiers,
            } => {
                if matches!(
                    state.grab,
                    Some(
                        Grab::Easy
                            | Grab::Gizmo
                            | Grab::Emitter
                            | Grab::Light
                            | Grab::Prop
                            | Grab::Speaker
                            | Grab::Vane
                            | Grab::Paint
                            | Grab::Bones
                            | Grab::Boxing
                    )
                ) {
                    self.cancel(state, frame, ctx);
                    return;
                }
                state.clicked = None;
                if self.surface_aim().is_some() {
                    state.picker.press(position, button);
                }
                let grab = match button {
                    PointerButton::Primary => self.press(state, frame, position, modifiers, ctx),
                    PointerButton::Secondary => Some(Grab::View(position, Hold::Turn)),
                    PointerButton::Middle => Some(Grab::View(position, Hold::Slide)),
                    _ => None,
                };
                ctx.request_paint();
                let Some(grab) = grab else {
                    ctx.keep_focus();
                    return;
                };
                match grab {
                    Grab::Handle(..) => ctx.lock_pointer(),
                    Grab::View(..)
                    | Grab::Easy
                    | Grab::Gizmo
                    | Grab::Emitter
                    | Grab::Light
                    | Grab::Prop
                    | Grab::Speaker
                    | Grab::Vane
                    | Grab::Paint
                    | Grab::Bones
                    | Grab::Boxing => {
                        ctx.capture_pointer();
                    }
                }
                state.grab = Some(grab);
            }
            Event::PointerMoved(position) => match state.grab {
                Some(Grab::View(before, hold)) => {
                    if state
                        .clicked
                        .is_some_and(|pressed| pressed.distance(position) >= DRAG_SLOP)
                    {
                        state.clicked = None;
                    }
                    state.picker.travel(position);
                    state.grab = Some(Grab::View(position, hold));
                    let (x, y) = (position.x - before.x, position.y - before.y);
                    let mut stage = self.stage();
                    state.refused = stage.shot_by_cut().is_some();
                    match (state.refused, hold) {
                        (true, _) => {}
                        (false, Hold::Turn) => stage.turn(x, y),
                        (false, Hold::Slide) => stage.pan(x, y, frame.height()),
                    }
                    drop(stage);
                    ctx.request_paint();
                }
                Some(Grab::Easy) => self.travel(state, frame, position, ctx),
                Some(Grab::Gizmo) => self.pour(state, frame, position, ctx),
                Some(Grab::Emitter) => self.place(state, frame, position, ctx),
                Some(Grab::Light) => {
                    let at = self.transport.frame();
                    state.light.travel(&mut self.stage(), at, position);
                    ctx.request_paint();
                }
                Some(Grab::Prop) => {
                    let at = self.transport.frame();
                    state.prop.travel(&mut self.stage(), at, position);
                    ctx.request_paint();
                }
                Some(Grab::Speaker) => {
                    if let Some(drafted) = state.speaker.travel(position) {
                        ctx.call(&self.on_gesture, (drafted,));
                    }
                    ctx.request_paint();
                }
                Some(Grab::Vane) => self.blow(state, frame, position, ctx),
                Some(Grab::Paint) => self.paint_cloth(state, frame, position, ctx),
                Some(Grab::Bones) => {
                    if let Aim::Figure(figure_aim) = &self.aim {
                        let at = self.transport.frame();
                        state
                            .bones
                            .travel(&mut self.stage(), &figure_aim.skeleton, at, position);
                    }
                    ctx.request_paint();
                }
                Some(Grab::Boxing) => {
                    if let Some(boxing) = &mut state.boxing {
                        boxing.to = position;
                    }
                    ctx.request_paint();
                }
                Some(Grab::Handle(..)) => {}
                None => self.light(state, frame, Some(position), ctx),
            },
            Event::PointerReleased { position, .. } => {
                if let Some(aim) = self.surface_aim() {
                    match state.picker.release() {
                        Some(PointerButton::Primary) => self.pick(aim, frame, position, ctx),
                        Some(PointerButton::Secondary) => {
                            ctx.call(&self.on_gesture, (Gesture::CancelSurface,));
                        }
                        _ => {}
                    }
                }
                if state.clicked.take().is_some() {
                    ctx.call(&self.on_gesture, (Gesture::Focus(None),));
                }
                match state.grab {
                    Some(Grab::Easy) => self.release_easy_drag(state, frame, ctx),
                    Some(Grab::Gizmo) => self.release_gizmo(state, frame, position, ctx),
                    Some(Grab::Emitter) => {
                        if let Some(gesture) = state.emitter.release() {
                            ctx.call(&self.on_gesture, (gesture,));
                        }
                    }
                    Some(Grab::Light) => {
                        if let Some(gesture) = state.light.release() {
                            ctx.call(&self.on_gesture, (gesture,));
                        }
                    }
                    Some(Grab::Prop) => {
                        if let Some(gesture) = state.prop.release() {
                            ctx.call(&self.on_gesture, (gesture,));
                        }
                    }
                    Some(Grab::Speaker) => {
                        if let Some(gesture) = state.speaker.release() {
                            ctx.call(&self.on_gesture, (gesture,));
                        }
                    }
                    Some(Grab::Vane) => {
                        if let Some(gesture) = state.grip.release() {
                            ctx.call(&self.on_gesture, (gesture,));
                        }
                    }
                    Some(Grab::Paint) => self.end_stroke(state, ctx),
                    Some(Grab::Bones) => state.bones.release(),
                    Some(Grab::Boxing) => {
                        if let Some(boxing) = state.boxing.take() {
                            self.box_bones(boxing, frame);
                        }
                    }
                    _ => {}
                }
                if state.grab.take().is_some() {
                    ctx.release_pointer();
                    ctx.request_paint();
                }
                state.refused = false;
                self.light(state, frame, Some(position), ctx);
            }
            Event::PointerTravelled(travel) => {
                if let Some(Grab::Handle(handle, modifiers)) = state.grab {
                    state.refused =
                        matches!(self.aim, Aim::Camera) && self.stage().shot_by_cut().is_some();
                    if !state.refused {
                        self.drag_handle(handle, travel, modifiers, state.space);
                    }
                    ctx.request_paint();
                }
            }
            Event::PointerExited => {
                state.refused = false;
                self.light(state, frame, None, ctx);
            }
            Event::KeyPressed {
                key: Key::Escape, ..
            } if state
                .grab
                .is_some_and(|grab| !matches!(grab, Grab::View(..))) =>
            {
                self.cancel(state, frame, ctx);
            }
            Event::KeyPressed {
                key: Key::Escape, ..
            } if self.surface_aim().is_some() => {
                ctx.call(&self.on_gesture, (Gesture::CancelSurface,));
            }
            Event::KeyPressed {
                key: Key::ShiftLeft | Key::ShiftRight,
                ..
            } => self.shift(state, true, ctx),
            Event::KeyReleased {
                key: Key::ShiftLeft | Key::ShiftRight,
                ..
            } => self.shift(state, false, ctx),
            Event::FocusLost => self.shift(state, false, ctx),
            Event::Scroll { delta, .. } => {
                let widened = state.grab == Some(Grab::Easy) && state.easy.widen(delta.up());
                if !widened {
                    let mut stage = self.stage();
                    state.refused = stage.shot_by_cut().is_some();
                    if !state.refused {
                        stage.dolly(delta.zoom());
                    }
                }
                ctx.request_paint();
            }
            _ => {}
        }
    }

    fn same(&self, other: &Self) -> bool {
        self.viewport.id() == other.viewport.id()
            && Arc::ptr_eq(&self.stage, &other.stage)
            && self.transport == other.transport
            && self.timeline == other.timeline
            && self.aim == other.aim
            && self.marked == other.marked
            && self.speakers == other.speakers
            && self.resolution == other.resolution
            && self.tracing == other.tracing
            && self.lettering.global == other.lettering.global
            && self.lettering.local == other.lettering.local
    }

    fn behavior(&self, _state: &ScreenState) -> Behavior {
        Behavior::TRACKS_PLACE
            | Behavior::TRACKS_HOVER
            | Behavior::FOCUSABLE
            | Behavior::NO_TAB_STOP
    }

    fn cursor(&self, _state: &ScreenState, _bounds: Rect, _point: Point) -> Option<CursorShape> {
        self.surface_aim().map(|_| CursorShape::Crosshair)
    }

    fn tooltip_at(
        &self,
        state: &ScreenState,
        _bounds: Rect,
        point: Point,
    ) -> Option<(Tooltip, Rect)> {
        let layout = Layout::new(state.frame);
        let handle = layout.hit(point, self.offer())?;
        Some((Tooltip::new(handle.name()), layout.rect(handle)))
    }

    fn debug_name(&self) -> &'static str {
        "Screen"
    }
}

impl std::fmt::Debug for Screen {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Screen")
            .field("viewport", &self.viewport)
            .field("aim", &self.aim)
            .finish_non_exhaustive()
    }
}

fn hold(button: PointerButton, modifiers: Modifiers) -> Hold {
    match button {
        PointerButton::Primary if modifiers.shift => Hold::Slide,
        PointerButton::Middle => Hold::Slide,
        _ => Hold::Turn,
    }
}
