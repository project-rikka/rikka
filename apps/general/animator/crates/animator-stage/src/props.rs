use std::sync::Arc;

use animator_body::MorphWeights;
use animator_cast::{CameraView, Prop, PropId, PropRole, PropTrack, TakePlayback, frame_of};
use animator_look::Name;
use animator_prop::{Family, Holder, PropKind, PropLevels};
use rikka_model::glam::Mat4;
use rikka_model::mmd::FRAMES_PER_SECOND;
use rikka_model::{Bounds, Instance, MaterialId};
use rikka_model_gpu::{GpuModel, Prepared, UploadOptions};
use rikka_renderer::Renderer;
use rikka_renderer_3d::{DEFAULT_LIGHT_CHANNELS, Frame};

use crate::actor::{Actor, perform};
use crate::dressing::DressedProp;
use crate::picking::PickSubject;
use crate::render::Render;
use crate::scene::Scene;
use crate::unkeyed::Drafts;
use crate::{Stage, StageError};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PropFrame {
    pub role: PropRole,
    pub view_projection: Mat4,
    pub parent: Mat4,
    pub levels: PropLevels,
}

#[derive(Clone, Debug, PartialEq)]
pub struct CameraItem {
    pub id: PropId,
    pub name: String,
    pub view: CameraView,
}

#[derive(Clone, Debug, PartialEq)]
pub struct CameraMarks {
    pub view_projection: Mat4,
    pub items: Vec<CameraItem>,
    pub through: Option<PropId>,
}

impl Stage {
    pub fn set_props<'a>(&mut self, tracks: impl IntoIterator<Item = &'a PropTrack>) {
        let members: Vec<PropMember> = tracks.into_iter().map(PropMember::of).collect();
        let unchanged = members.len() == self.scene.props.len()
            && members
                .iter()
                .zip(&self.scene.props)
                .all(|(one, two)| one.same_as(two));
        if unchanged {
            return;
        }
        let remodelled: Vec<PropId> = members
            .iter()
            .filter(|member| {
                self.scene.props.iter().any(|before| {
                    before.id() == member.id()
                        && !Arc::ptr_eq(&before.prop.model, &member.prop.model)
                })
            })
            .map(PropMember::id)
            .collect();
        let alive = |id: &PropId| {
            members.iter().any(|member| member.id() == *id) && !remodelled.contains(id)
        };
        self.supplied.retain(alive);
        self.prop_prepared.retain(|id, _| alive(id));
        if self.scene.looking.is_some_and(|id| {
            !members
                .iter()
                .any(|member| member.id() == id && member.prop.kind == PropKind::Camera)
        }) {
            self.change_view().looking = None;
        }
        self.change().props = members;
    }

    pub fn supply_prop(&mut self, id: PropId, prepared: Prepared) {
        self.supplied.insert(id);
        self.prop_prepared.insert(id, prepared);
        self.change();
    }

    pub fn lacks_prop(&self, id: PropId) -> bool {
        !self.supplied.contains(&id)
    }

    pub fn highlight_prop(&mut self, prop: PropId, materials: &[u32]) {
        let wanted = (!materials.is_empty()).then(|| {
            let ids: Arc<[MaterialId]> = materials.iter().copied().map(MaterialId).collect();
            (prop, ids)
        });
        if self.scene.prop_highlight != wanted {
            self.change().prop_highlight = wanted;
        }
    }

    pub fn show_prop(&mut self, role: Option<PropRole>) {
        if self.scene.chosen_prop != role {
            self.change().chosen_prop = role;
            self.outputs.prop_frame = None;
        }
    }

    pub fn prop_frame(&self) -> Option<&PropFrame> {
        self.outputs.prop_frame.as_ref()
    }

    pub fn camera_marks(&self) -> Option<&CameraMarks> {
        self.outputs.camera_marks.as_deref()
    }

    pub fn look_through(&mut self, camera: Option<PropId>) {
        if self.scene.looking != camera {
            self.change_view().looking = camera;
        }
    }

    pub fn looking_through(&self) -> Option<PropId> {
        self.scene.looking
    }

    pub fn shot_by_cut(&self) -> Option<PropId> {
        if self.scene.looking.is_some() || !self.scene.follows_camera {
            return None;
        }
        self.camera_marks()?.through
    }

    pub(crate) fn leave_camera(&mut self) {
        let Some(id) = self.scene.looking else {
            return;
        };
        let seen = self
            .camera_marks()
            .and_then(|marks| marks.items.iter().find(|item| item.id == id))
            .map(|item| item.view);
        let scene = self.change_view();
        scene.looking = None;
        if let Some(view) = seen {
            scene.free = animator_cast::Shot::seen_through(&view);
            scene.free_follow = None;
        }
    }
}

impl Render {
    pub(crate) fn sync_props(&mut self, scene: &Scene) {
        let alive = |id: PropId| scene.props.iter().any(|member| member.id() == id);
        self.props.retain(|actor| alive(actor.id()));
        let gone: Vec<PropId> = self
            .prop_gpus
            .keys()
            .copied()
            .filter(|id| !alive(*id))
            .collect();
        for id in gone {
            self.forget_prop_model(id);
        }
        self.prop_prepared.retain(|id, _| alive(*id));
        self.unloadable_props.retain(|id| alive(*id));
        for member in &scene.props {
            let id = member.id();
            match self.props.iter_mut().find(|actor| actor.id() == id) {
                Some(actor) if Arc::ptr_eq(&actor.member.prop.model, &member.prop.model) => {
                    actor.recast(member);
                }
                Some(actor) => {
                    let previous = std::mem::replace(actor, PropActor::cast(member.clone()));
                    if let (Some(gpu), Some(instance)) =
                        (self.prop_gpus.remove(&id), previous.instance)
                    {
                        self.settling.hold_over(id, gpu, instance);
                    }
                    self.forget_prop_model(id);
                    self.prop_prepared.remove(&id);
                    self.unloadable_props.remove(&id);
                }
                None => self.props.push(PropActor::cast(member.clone())),
            }
        }
        self.props.sort_by_key(|actor| {
            scene
                .props
                .iter()
                .position(|member| member.id() == actor.id())
        });
    }

    fn forget_prop_model(&mut self, id: PropId) {
        self.prop_gpus.remove(&id);
        self.dressing.forget_prop(id);
    }

    pub(crate) fn prepare_props(&mut self, scene: &Scene) {
        for member in scene.props.iter().filter(|member| member.is_drawn()) {
            let id = member.id();
            if !self.prop_gpus.contains_key(&id) && !self.prop_prepared.contains_key(&id) {
                let model = Arc::clone(&member.prop.model);
                self.prop_prepared
                    .insert(id, Prepared::new(model, &UploadOptions::default()));
            }
        }
    }

    pub(crate) fn upload_props(&mut self, renderer: &mut Renderer, scene: &Scene) {
        let gpus = &self.prop_gpus;
        self.prop_prepared.retain(|id, _| !gpus.contains_key(id));
        for member in scene.props.iter().filter(|member| member.is_drawn()) {
            let id = member.id();
            if self.prop_gpus.contains_key(&id) || self.unloadable_props.contains(&id) {
                continue;
            }
            let Some(prepared) = self.prop_prepared.remove(&id) else {
                continue;
            };
            match GpuModel::upload_prepared(renderer, prepared) {
                Ok(gpu) => {
                    if let Some(actor) = self.props.iter_mut().find(|actor| actor.id() == id) {
                        actor.dress(gpu.instance());
                    }
                    self.prop_gpus.insert(id, gpu);
                    self.dirty = true;
                }
                Err(error) => {
                    self.unloadable_props.insert(id);
                    self.fail(StageError::Upload(error));
                }
            }
        }
    }

    pub(crate) fn place_props(&mut self, scene: &Scene, time: f32) {
        let frame = time * FRAMES_PER_SECOND;
        let items: Vec<usize> = (0..self.props.len())
            .filter(|at| self.props[*at].member.prop.kind.attaches())
            .collect();
        let order: Vec<usize> = {
            let family = Family::new(items.iter().map(|at| {
                let prop = &self.props[*at].member.prop;
                (prop.name.as_str(), &prop.motion)
            }));
            let stage = (0..self.props.len()).filter(|at| !items.contains(at));
            stage
                .chain(
                    family
                        .order_at(frame)
                        .into_iter()
                        .map(|member| items[member]),
                )
                .collect()
        };
        let mut placed = vec![false; self.props.len()];
        for at in order {
            let prop = &self.props[at].member.prop;
            let parent = prop
                .kind
                .attaches()
                .then(|| prop.motion.anchor_at(frame))
                .flatten()
                .and_then(|holder| holder_world(&self.actors, &self.props, holder, &placed));
            self.props[at].place(&scene.drafts, parent.unwrap_or(Mat4::IDENTITY), time);
            placed[at] = true;
        }
    }

    pub(crate) fn camera_items(&self) -> Vec<CameraItem> {
        self.props
            .iter()
            .filter_map(|actor| {
                Some(CameraItem {
                    id: actor.id(),
                    name: actor.member.prop.name.clone(),
                    view: actor.camera_view()?,
                })
            })
            .collect()
    }

    fn camera_named(&self, name: &str) -> Option<&PropActor> {
        self.props.iter().find(|actor| {
            actor.member.prop.kind == PropKind::Camera && actor.member.prop.name == name
        })
    }

    pub(crate) fn cut_camera(&self, scene: &Scene, time: f32) -> Option<(PropId, CameraView)> {
        let name = scene.camera.as_ref()?.cut_at(time).item()?;
        let actor = self.camera_named(name)?;
        Some((actor.id(), actor.camera_view()?))
    }

    pub(crate) fn through_camera(&self, scene: &Scene, time: f32) -> Option<(PropId, CameraView)> {
        let looked = scene.looking.and_then(|id| {
            let actor = self.props.iter().find(|actor| actor.id() == id)?;
            Some((id, actor.camera_view()?))
        });
        looked.or_else(|| {
            scene
                .follows_camera
                .then(|| self.cut_camera(scene, time))
                .flatten()
        })
    }

    pub(crate) fn mark_cameras(
        &self,
        view_projection: Mat4,
        through: Option<PropId>,
    ) -> Option<Arc<CameraMarks>> {
        let items = self.camera_items();
        (!items.is_empty()).then(|| {
            Arc::new(CameraMarks {
                view_projection,
                items,
                through,
            })
        })
    }

    pub(crate) fn project_prop(&self, scene: &Scene, view_projection: Mat4) -> Option<PropFrame> {
        let role = scene.chosen_prop?;
        let actor = self
            .props
            .iter()
            .find(|actor| actor.member.prop.role() == role)?;
        Some(PropFrame {
            role,
            view_projection,
            parent: actor.parent,
            levels: actor.levels,
        })
    }

    pub(crate) fn prop_bounds(&self) -> Vec<Bounds> {
        self.props
            .iter()
            .filter(|actor| actor.visible)
            .filter_map(|actor| Some(actor.instance.as_ref()?.bounds()))
            .collect()
    }

    pub(crate) fn draw_props(
        &self,
        renderer: &mut Renderer,
        frame: &mut Frame,
        scene: &Scene,
    ) -> Option<StageError> {
        let mut failure = None;
        for actor in self
            .props
            .iter()
            .filter(|actor| actor.visible && !self.settling.hides(actor.id()))
        {
            let (Some(gpu), Some(instance)) = (self.prop_gpus.get(&actor.id()), &actor.instance)
            else {
                continue;
            };
            if let Err(error) = gpu.refresh_materials(renderer, instance) {
                failure = Some(StageError::Upload(error));
            }
            let drawing = gpu
                .drawing(instance)
                .light_channels(DEFAULT_LIGHT_CHANNELS)
                .hidden(&actor.hidden);
            let drawing = self
                .settling
                .drapes(frame, actor.id())
                .into_iter()
                .fold(drawing, |drawing, (node, drape)| drawing.drape(node, drape));
            match scene.highlighted(PickSubject::Prop(actor.id())) {
                Some(materials) => drawing.selected(materials).draw_into(frame),
                None => drawing.draw_into(frame),
            }
        }
        for (id, gpu, instance) in self.settling.held() {
            if self.prop_gpus.contains_key(&id) {
                continue;
            }
            let drawing = gpu.drawing(instance).light_channels(DEFAULT_LIGHT_CHANNELS);
            self.settling
                .drapes(frame, id)
                .into_iter()
                .fold(drawing, |drawing, (node, drape)| drawing.drape(node, drape))
                .draw_into(frame);
        }
        failure
    }
}

pub(crate) fn dressed_props(props: &[PropActor]) -> Vec<DressedProp<'_>> {
    props
        .iter()
        .filter(|actor| actor.visible)
        .filter_map(|actor| {
            Some(DressedProp {
                id: actor.id(),
                look_name: actor.look_name,
                instance: actor.instance.as_ref()?,
            })
        })
        .collect()
}

pub(crate) fn holder_world(
    actors: &[Actor],
    props: &[PropActor],
    holder: &Holder,
    placed: &[bool],
) -> Option<Mat4> {
    match holder {
        Holder::Figure(anchor) => actors
            .iter()
            .find(|figure| figure.name == anchor.figure)?
            .bone_world(&anchor.bone),
        Holder::Item(anchor) => {
            let (at, holder) = props.iter().enumerate().find(|(_, holder)| {
                holder.member.prop.kind.attaches() && holder.member.prop.name == anchor.item
            })?;
            if !placed[at] {
                return None;
            }
            Some(
                anchor
                    .bone
                    .as_deref()
                    .and_then(|bone| holder.bone_world(bone))
                    .unwrap_or_else(|| holder.world()),
            )
        }
    }
}

#[derive(Clone, Debug)]
pub(crate) struct PropMember {
    pub(crate) prop: Arc<Prop>,
    pub(crate) playback: Option<Arc<TakePlayback>>,
}

impl PropMember {
    pub(crate) fn of(track: &PropTrack) -> Self {
        Self {
            prop: Arc::clone(&track.prop),
            playback: track.playback.clone(),
        }
    }

    pub(crate) fn id(&self) -> PropId {
        self.prop.id
    }

    fn is_drawn(&self) -> bool {
        self.prop.kind.is_drawn()
    }

    pub(crate) fn same_as(&self, other: &PropMember) -> bool {
        Arc::ptr_eq(&self.prop, &other.prop)
            && match (&self.playback, &other.playback) {
                (Some(one), Some(two)) => Arc::ptr_eq(one, two),
                (one, two) => one.is_none() && two.is_none(),
            }
    }

    pub(crate) fn levels_at(&self, drafts: &Drafts, time: f32) -> PropLevels {
        let mut levels = self.prop.motion.levels_at(time * FRAMES_PER_SECOND);
        if let Some(held) = drafts.props.at(self.prop.role(), frame_of(time)) {
            held.apply(|setting, value| levels.set(setting, value));
        }
        levels
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Placed {
    world: Mat4,
    time: Option<f32>,
}

pub(crate) struct PropActor {
    pub(crate) member: PropMember,
    pub(crate) look_name: Name,
    pub(crate) instance: Option<Instance>,
    pub(crate) visible: bool,
    hidden: Vec<MaterialId>,
    parent: Mat4,
    levels: PropLevels,
    placed: Option<Placed>,
}

impl PropActor {
    pub(crate) fn cast(member: PropMember) -> Self {
        Self {
            look_name: Name::new(&member.prop.name),
            member,
            instance: None,
            visible: true,
            hidden: Vec::new(),
            parent: Mat4::IDENTITY,
            levels: PropLevels::default(),
            placed: None,
        }
    }

    pub(crate) fn id(&self) -> PropId {
        self.member.id()
    }

    pub(crate) fn hidden(&self) -> &[MaterialId] {
        &self.hidden
    }

    fn dress(&mut self, instance: Instance) {
        self.instance = Some(instance);
        self.placed = None;
    }

    pub(crate) fn world(&self) -> Mat4 {
        self.parent * self.levels.transform()
    }

    pub(crate) fn parent(&self) -> Mat4 {
        self.parent
    }

    fn bone_world(&self, bone: &str) -> Option<Mat4> {
        let instance = self.instance.as_ref()?;
        let node = instance.model().find_node(bone)?;
        Some(instance.transform() * instance.world(node))
    }

    fn camera_view(&self) -> Option<CameraView> {
        (self.member.prop.kind == PropKind::Camera)
            .then(|| CameraView::new(self.parent * self.levels.placement(), self.levels.fov))
    }

    pub(crate) fn recast(&mut self, member: &PropMember) {
        if !self.member.same_as(member) {
            self.look_name = Name::new(&member.prop.name);
            self.member = member.clone();
            self.placed = None;
        }
    }

    fn place(&mut self, drafts: &Drafts, parent: Mat4, time: f32) {
        let levels = self.member.levels_at(drafts, time);
        self.parent = parent;
        self.levels = levels;
        self.visible = levels.visible;
        let prop = &self.member.prop;
        prop.wardrobe.hidden_at(
            &prop.take.outfit,
            time * FRAMES_PER_SECOND,
            &mut self.hidden,
        );
        let world = parent * levels.transform();
        let Some(instance) = self.instance.as_mut() else {
            return;
        };
        let placed = Placed {
            world,
            time: self.member.playback.as_ref().map(|_| time),
        };
        if self.placed == Some(placed) {
            return;
        }
        if self.placed.is_none() || placed.time.is_some() {
            perform(
                self.member.playback.as_deref(),
                None,
                &MorphWeights::default(),
                instance,
                time,
            );
        }
        instance.set_transform(world);
        instance.refresh();
        self.placed = Some(placed);
    }
}
