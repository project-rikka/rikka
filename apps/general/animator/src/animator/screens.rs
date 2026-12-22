use std::cell::Cell;
use std::sync::Arc;

use animator_body::Side;
use animator_cast::{Figure, FigureId, Prop, PropId, PropRole};
use animator_geometry::{Filter, PosedMesh, RestPose};
use animator_inspector::{ScreenChange, ScreenEditing, ScreenRow, SurfaceSuggestion};
use animator_look::screen::{BRIGHTNESS, CAMERA, FIT, IMAGE, LOOP, SOURCE, SPEED, START, VIDEO};
use animator_look::{
    Error as LookError, GraphRef, LookEdit, MIRROR_MATERIAL, Name, SCREEN_MATERIAL, ScreenNode,
    ScreenUse, SlotEdit, SocketKey, Target, fresh_name, mirror_material, screen_material,
    screen_nodes,
};
use animator_prop::{Anchor, Board, BuiltinModel, Holder, PropKind, PropLevels, PropSetting};
use animator_screen::{Display, Fit, Footage, Source, SourceKind, SurfaceRole, Timing};
use animator_stage::SurfaceHit;
use animator_ui::ScreenPick;
use rikka_app::prelude::*;
use rikka_dialog::{Chooser, Filter as FileFilter};
use rikka_model::glam::{Mat4, Quat, Vec3, Vec4};
use rikka_model::mmd::FRAMES_PER_SECOND;
use rikka_model::{HumanBone, MaterialId};
use rikka_shader_graph::SocketValue;

use super::Animator;
use super::picking::SurfacePick;
use crate::arrival::{Media, MediaKind, ReadError, Rejection, probe_media};
use crate::wording;

const SCREEN_HEIGHT: f32 = 0.9;
const WIDEST_SCREEN: f32 = 4.0;
const SCREEN_ASPECT: f32 = 16.0 / 9.0;
const SCREEN_DISTANCE: f32 = 3.0;
const MIRROR: Board = Board {
    width: 0.7,
    height: 1.7,
};
const MIRROR_DISTANCE: f32 = 2.5;
const LENS_FOV: f32 = 60.0;
const LENS_OFFSET: f32 = 0.001;
const PALM_SHARE: f32 = 0.5;
const PALM_REACH: f32 = 0.05;
const NEAREST: f32 = 1e-3;

pub(super) struct ItemScreen {
    pub(super) surface: String,
    pub(super) key: String,
    pub(super) shown: ScreenUse,
}

struct Hand {
    bone: HumanBone,
    fingers: HumanBone,
    elbow: HumanBone,
}

impl Hand {
    fn of(side: Side) -> Hand {
        match side {
            Side::Right => Hand {
                bone: HumanBone::RightHand,
                fingers: HumanBone::RightMiddleProximal,
                elbow: HumanBone::RightLowerArm,
            },
            Side::Left => Hand {
                bone: HumanBone::LeftHand,
                fingers: HumanBone::LeftMiddleProximal,
                elbow: HumanBone::LeftLowerArm,
            },
        }
    }
}

pub(super) fn mirror_display() -> Display {
    Display {
        source: Source::Mirror,
        fit: Fit::Stretch,
    }
}

pub(super) fn camera_display(name: String) -> Display {
    Display {
        source: Source::Camera(name),
        fit: Fit::Fill,
    }
}

fn blank_display() -> Display {
    Display {
        source: Source::Off,
        fit: Fit::Fill,
    }
}

fn board_for(aspect: f32) -> Board {
    let aspect = aspect.clamp(1.0 / WIDEST_SCREEN, WIDEST_SCREEN);
    let (width, height) = match aspect > 1.0 {
        true => (SCREEN_HEIGHT * aspect, SCREEN_HEIGHT),
        false => (SCREEN_HEIGHT, SCREEN_HEIGHT / aspect),
    };
    let sizes = Board::SIZES;
    Board {
        width: width.clamp(*sizes.start(), *sizes.end()),
        height: height.clamp(*sizes.start(), *sizes.end()),
    }
}

fn number(value: f32) -> SocketValue {
    SocketValue::from(value)
}

fn path_value(path: &std::path::Path) -> SocketValue {
    SocketValue::Asset(path.to_string_lossy().into_owned())
}

fn lens_placement(point: Vec3, normal: Vec3) -> Mat4 {
    let forward = normal.normalize_or(Vec3::Z);
    let upright = Vec3::Y - forward * Vec3::Y.dot(forward);
    let up = match upright.length_squared() > NEAREST {
        true => upright.normalize(),
        false => {
            let level = if forward.y > 0.0 {
                Vec3::Z
            } else {
                Vec3::NEG_Z
            };
            (level - forward * level.dot(forward)).normalize_or(Vec3::Z)
        }
    };
    let back = -forward;
    let right = up.cross(back);
    let at = point + forward * LENS_OFFSET;
    Mat4::from_cols(
        right.extend(0.0),
        up.extend(0.0),
        back.extend(0.0),
        at.extend(1.0),
    )
}

fn material_centre(model: &rikka_model::Model, material: u32) -> Option<(Vec3, Vec3)> {
    let posed = PosedMesh::new(&RestPose::new(model), Filter::Only(MaterialId(material)));
    let (mut area, mut centre, mut facing) = (0.0, Vec3::ZERO, Vec3::ZERO);
    for triangle in posed.triangles() {
        let [a, b, c] = posed.corners(triangle);
        let cross = (b - a).cross(c - a);
        let size = cross.length() * 0.5;
        area += size;
        centre += (a + b + c) / 3.0 * size;
        facing += cross;
    }
    (area > 0.0).then(|| (centre / area, facing.normalize_or(Vec3::Z)))
}

impl Animator {
    pub(crate) fn add_mirror(&mut self) {
        let levels = self.facing_view(MIRROR_DISTANCE);
        self.in_undo_group(|animator| {
            let name = animator.arrive_builtin(
                BuiltinModel::Board(MIRROR),
                &wording::mirror_name(),
                levels,
            );
            animator.dress_surfaces(Name::new(&name), &[0], &mirror_display());
        });
    }

    pub(crate) fn add_screen(&mut self, pick: ScreenPick) {
        self.picked(pick, |animator, display, media| {
            animator.land_screen(display, media);
        });
    }

    pub(crate) fn land_media(&mut self, media: Media) {
        let display = self.media_display(&media);
        self.land_screen(display, Some(media));
    }

    pub(crate) fn show_on_surface(&mut self, figure: Name, materials: Vec<u32>, pick: ScreenPick) {
        self.picked(pick, move |animator, display, media| {
            animator.in_undo_group(|animator| {
                animator.dress_surfaces(figure, &materials, &display);
                animator.add_media_sound(media.as_ref());
            });
        });
    }

    pub(crate) fn camera_names(&self) -> Vec<String> {
        self.cast
            .items_of(PropKind::Camera)
            .map(|track| track.prop.name.clone())
            .collect()
    }

    pub(super) fn screen_picked(
        &mut self,
        item: PropId,
        hit: &SurfaceHit,
        pick: Option<ScreenPick>,
    ) {
        let Some(material) = hit.material else {
            self.notice = Some(wording::no_material());
            return;
        };
        let Some(name) = self.cast.item(item).map(|track| track.prop.name.clone()) else {
            return;
        };
        let figure = Name::new(&name);
        match pick.or_else(|| self.held_camera_of(item).map(ScreenPick::Camera)) {
            Some(pick) => self.show_on_surface(figure, vec![material], pick),
            None => self.in_undo_group(|animator| {
                animator.dress_surfaces(figure, &[material], &blank_display());
            }),
        }
    }

    pub(super) fn lens_picked(&mut self, item: PropId, hit: &SurfaceHit) {
        self.add_lens(item, lens_placement(hit.local.point, hit.local.normal));
    }

    fn add_lens(&mut self, item: PropId, placement: Mat4) {
        let Some(item_name) = self.cast.item(item).map(|track| track.prop.name.clone()) else {
            return;
        };
        let camera_name = self
            .cast
            .unique_item_name(&wording::device_camera_name(&item_name));
        let mut camera = Prop::camera(camera_name.clone());
        camera.motion.levels = PropLevels {
            fov: LENS_FOV,
            ..PropLevels::default()
        }
        .placed_at(placement);
        camera.motion.anchor = Some(Holder::item(item_name, None));
        let blank: Vec<(String, ScreenNode)> = self
            .item_screens(PropRole::Item(item))
            .into_iter()
            .filter(|screen| screen.shown.display.source.kind() == SourceKind::Off)
            .map(|screen| (screen.key, screen.shown.node))
            .collect();
        self.in_undo_group(|animator| {
            animator.arrive_item(camera);
            for (key, node) in &blank {
                animator.set_screen(
                    key,
                    node,
                    vec![
                        (SOURCE, number(SourceKind::Camera.option() as f32)),
                        (CAMERA, SocketValue::Asset(camera_name.clone())),
                    ],
                );
            }
        });
    }

    fn held_camera_of(&self, item: PropId) -> Option<String> {
        let holder = &self.cast.item(item)?.prop.name;
        let frame = self.transport.frame() as f32;
        self.cast
            .items_of(PropKind::Camera)
            .find(|track| {
                matches!(track.prop.motion.anchor_at(frame), Some(Holder::Item(anchor)) if anchor.item == *holder)
            })
            .map(|track| track.prop.name.clone())
    }

    fn land_screen(&mut self, display: Display, media: Option<Media>) {
        let aspect = media.as_ref().map_or(SCREEN_ASPECT, |media| media.aspect);
        let levels = self.facing_view(SCREEN_DISTANCE);
        self.in_undo_group(|animator| {
            let name = animator.arrive_builtin(
                BuiltinModel::Board(board_for(aspect)),
                &wording::screen_name(),
                levels,
            );
            animator.dress_surfaces(Name::new(&name), &[0], &display);
            animator.add_media_sound(media.as_ref());
        });
    }

    pub(super) fn media_display(&self, media: &Media) -> Display {
        let source = match media.kind {
            MediaKind::Video { .. } => Source::Video(Footage {
                path: media.path.clone(),
                timing: Timing {
                    start: self.transport.time(),
                    ..Timing::default()
                },
            }),
            MediaKind::Picture => Source::Image(media.path.clone()),
        };
        Display {
            source,
            fit: Fit::Fit,
        }
    }

    fn add_media_sound(&mut self, media: Option<&Media>) {
        if let Some(Media {
            path,
            kind: MediaKind::Video {
                sound: Some(length),
            },
            ..
        }) = media
        {
            self.add_sound_clip(path.clone(), *length, None);
        }
    }

    fn picked(
        &mut self,
        pick: ScreenPick,
        then: impl FnOnce(&mut Animator, Display, Option<Media>) + Send + 'static,
    ) {
        match pick {
            ScreenPick::Camera(name) => then(self, camera_display(name), None),
            ScreenPick::Mirror => then(self, mirror_display(), None),
            ScreenPick::Video | ScreenPick::Image => {
                self.choose_media(pick == ScreenPick::Video, move |animator, media| {
                    let display = animator.media_display(&media);
                    then(animator, display, Some(media));
                });
            }
        }
    }

    fn choose_media(&self, video: bool, then: impl FnOnce(&mut Animator, Media) + Send + 'static) {
        let (title, files, mime) = match video {
            true => (
                tr!("animator.screen_media.video_title"),
                tr!("animator.screen_media.videos"),
                super::VIDEO_MIME,
            ),
            false => (
                tr!("animator.screen_media.picture_title"),
                tr!("animator.screen_media.pictures"),
                super::IMAGE_MIME,
            ),
        };
        let chooser = Chooser::open(title.to_string())
            .parent(window_identifier())
            .accept_label(tr!("animator.add.accept").to_string())
            .filter(FileFilter::named(files.to_string()).mime_type(mime));
        let then = Cell::new(Some(then));
        self.run_chooser(chooser, move |_, paths| {
            let (Some(path), Some(then)) = (paths.into_iter().next(), then.take()) else {
                return;
            };
            let then = Cell::new(Some(then));
            spawn_blocking(
                move || probe_media(&path).map_err(|error| (path, error)),
                move |animator: &mut Animator,
                      probed: Result<Media, (std::path::PathBuf, ReadError)>| {
                    let Some(then) = then.take() else {
                        return;
                    };
                    match probed {
                        Ok(media) => then(animator, media),
                        Err((path, error)) => {
                            animator.notice = Some(wording::rejection(
                                &rikka_format::display_file_name(&path),
                                &Rejection::Unreadable(error),
                            ));
                        }
                    }
                },
            );
        });
    }

    pub(super) fn dress_surfaces(&mut self, figure: Name, materials: &[u32], display: &Display) {
        let changed = self.change_look(None, |look, library| {
            let (base, graph) = match display.source {
                Source::Mirror => (MIRROR_MATERIAL, mirror_material(library)?),
                _ => (SCREEN_MATERIAL, screen_material(library, display)?),
            };
            let key = fresh_name(base, |taken| look.materials.contains_key(taken));
            let assign = materials
                .iter()
                .map(|material| {
                    let mut slot = look
                        .slots
                        .slot(figure, *material)
                        .cloned()
                        .unwrap_or_default();
                    let screened = slot
                        .material
                        .as_ref()
                        .and_then(|key| look.materials.get(key))
                        .is_some_and(|graph| !screen_nodes(graph).is_empty());
                    if !screened {
                        slot.under = slot.material.take();
                    }
                    slot.material = Some(key.clone());
                    SlotEdit::Replace {
                        figure,
                        material: *material,
                        slot: Some(slot),
                    }
                })
                .collect();
            look.apply(
                library,
                LookEdit::InsertMaterial {
                    key,
                    graph: Arc::new(graph),
                },
            )?;
            look.apply(library, LookEdit::Slots(SlotEdit::Batch(assign)))?;
            Ok::<_, LookError>(())
        });
        if let Err(error) = changed {
            self.look_failed(error);
        }
    }

    pub(super) fn stop_screen(&mut self, role: PropRole, key: &str) {
        let Some(name) = self
            .cast
            .prop(role.subject())
            .map(|track| track.prop.name.clone())
        else {
            return;
        };
        let figure = Name::new(&name);
        let changed = self.change_look(None, |look, library| {
            let restore: Vec<SlotEdit> = look
                .slots
                .figure(figure)
                .filter(|(_, slot)| slot.material.as_deref() == Some(key))
                .map(|(material, slot)| {
                    let mut slot = slot.clone();
                    slot.material = slot.under.take();
                    SlotEdit::Replace {
                        figure,
                        material,
                        slot: Some(slot),
                    }
                })
                .collect();
            look.apply(library, LookEdit::Slots(SlotEdit::Batch(restore)))?;
            if look.slots.using(key).next().is_none() {
                look.apply(
                    library,
                    LookEdit::RemoveMaterial {
                        key: key.to_owned(),
                    },
                )?;
            }
            Ok::<_, LookError>(())
        });
        if let Err(error) = changed {
            self.look_failed(error);
        }
    }

    pub(super) fn arrive_builtin(
        &mut self,
        builtin: BuiltinModel,
        name: &str,
        levels: PropLevels,
    ) -> String {
        let uploads = self.stage.lock().uploads();
        let name = self.cast.unique_item_name(name);
        let animator_cast::LoadedProp { mut prop, prepared } =
            Prop::builtin(name.clone(), builtin, uploads.as_ref());
        prop.motion.levels = levels;
        self.stage.lock().supply_prop(prop.id, prepared);
        self.arrive_item(prop);
        name
    }

    pub(super) fn facing_view(&self, distance: f32) -> PropLevels {
        let view = self.stage.lock().view_placement();
        let eye = view.eye();
        let ahead = view.ahead();
        let flat = Vec3::new(ahead.x, 0.0, ahead.z).normalize_or(Vec3::NEG_Z);
        let at = eye + flat * distance;
        let at = Vec3::new(at.x, 0.0, at.z);
        let toward = eye - at;
        PropLevels {
            x: at.x,
            y: at.y,
            z: at.z,
            yaw: toward.x.atan2(toward.z).to_degrees(),
            ..PropLevels::default()
        }
    }

    fn hand_hold(
        &self,
        figure: &Figure,
        side: Side,
        centre: Vec3,
        frame: u32,
    ) -> Option<(Holder, Mat4)> {
        let bone = |human: HumanBone| {
            let node = figure.anatomy.node(human)?;
            Some(figure.model.nodes.get(node.index())?.name.clone())
        };
        let hand = Hand::of(side);
        let hand_bone = bone(hand.bone)?;
        let mut locator = self.stage.lock().locator();
        let mut place = |human: HumanBone| {
            let name = bone(human)?;
            Some(
                locator
                    .locate(&figure.name, &name, frame)?
                    .w_axis
                    .truncate(),
            )
        };
        let fingers = place(hand.fingers);
        let elbow = place(hand.elbow);
        let head = place(HumanBone::Head);
        let hand_world = locator.locate(&figure.name, &hand_bone, frame)?;
        let wrist = hand_world.w_axis.truncate();
        let along = fingers
            .map(|fingers| fingers - wrist)
            .filter(|along| along.length() > NEAREST)
            .or_else(|| elbow.map(|elbow| wrist - elbow))
            .filter(|along| along.length() > NEAREST)?;
        let palm = match fingers {
            Some(fingers) if fingers.distance(wrist) > NEAREST => wrist.lerp(fingers, PALM_SHARE),
            _ => wrist + along.normalize() * PALM_REACH,
        };
        let along = along.normalize();
        let toward = head
            .map(|head| head - palm)
            .filter(|toward| toward.length() > NEAREST)
            .map_or(Vec3::Z, Vec3::normalize);
        let up = (along - toward * along.dot(toward)).normalize_or(Vec3::Y);
        let right = up.cross(toward);
        let turn = Quat::from_mat4(&Mat4::from_cols(
            right.extend(0.0),
            up.extend(0.0),
            toward.extend(0.0),
            Vec4::W,
        ));
        let world = Mat4::from_rotation_translation(turn, palm - turn * centre);
        Some((
            Holder::Figure(Anchor {
                figure: figure.name.clone(),
                bone: hand_bone,
            }),
            hand_world.inverse() * world,
        ))
    }

    pub(super) fn hand_placement(
        &self,
        item: PropId,
        figure: FigureId,
        side: Side,
        frame: u32,
    ) -> Option<(Holder, [(PropSetting, f32); 6])> {
        let prop = &self.cast.item(item)?.prop;
        let levels = prop.motion.levels_at(frame as f32);
        let centre = prop.model.bounds().center() * levels.scale;
        let (anchor, local) = self.hand_hold(self.cast.figure(figure)?, side, centre, frame)?;
        let placed = levels.placed_at(local);
        Some((
            anchor,
            [
                (PropSetting::X, placed.x),
                (PropSetting::Y, placed.y),
                (PropSetting::Z, placed.z),
                (PropSetting::Pitch, placed.pitch),
                (PropSetting::Yaw, placed.yaw),
                (PropSetting::Roll, placed.roll),
            ],
        ))
    }

    pub(super) fn item_screens(&self, role: PropRole) -> Vec<ItemScreen> {
        let Some(track) = self.cast.prop(role.subject()) else {
            return Vec::new();
        };
        let prop = &track.prop;
        let look = self.look();
        let library = self.workbench.library();
        let frame = self.transport.frame() as f32;
        let mut found = Vec::new();
        for (index, slot) in look.slots.figure(Name::new(&prop.name)) {
            let Some(key) = &slot.material else {
                continue;
            };
            let Some(graph) = look.materials.get(key) else {
                continue;
            };
            let surface = prop
                .model
                .materials
                .get(index as usize)
                .map_or_else(|| (index + 1).to_string(), |material| material.name.clone());
            for node in screen_nodes(graph) {
                let at = node.clone();
                let read = |port: &str| {
                    let target = Target::Socket(SocketKey::new(
                        GraphRef::Material(key.clone()),
                        at.socket(port),
                    ));
                    let value = look.value_at(library, &target, frame)?;
                    look.value_to_socket(&target, &value)
                };
                found.push(ItemScreen {
                    surface: surface.clone(),
                    key: key.clone(),
                    shown: ScreenUse::read(node, &read),
                });
            }
        }
        found
    }

    pub(super) fn set_screen(
        &mut self,
        key: &str,
        node: &ScreenNode,
        sockets: Vec<(&'static str, SocketValue)>,
    ) {
        let (frame, curve) = self.frame_curve();
        let graph = GraphRef::Material(key.to_owned());
        let changed = self.change_look(None, |look, library| {
            for (port, value) in sockets {
                let target = Target::Socket(SocketKey::new(graph.clone(), node.socket(port)));
                let value = look
                    .value_from_socket(library, &target, &value)
                    .ok_or_else(|| LookError::Key {
                        target: target.to_string(),
                        reason: "the value does not fit".into(),
                    })?;
                look.set_value(library, &target, Some(value), frame, curve)?;
            }
            Ok::<_, LookError>(())
        });
        if let Err(error) = changed {
            self.look_failed(error);
        }
    }

    fn choose_screen_file(&mut self, key: String, node: ScreenNode, kind: SourceKind) {
        let video = kind == SourceKind::Video;
        self.choose_media(video, move |animator, media| {
            let file = match video {
                true => VIDEO,
                false => IMAGE,
            };
            animator.in_undo_group(|animator| {
                animator.set_screen(
                    &key,
                    &node,
                    vec![
                        (SOURCE, number(kind.option() as f32)),
                        (file, path_value(&media.path)),
                    ],
                );
                animator.add_media_sound(Some(&media));
            });
        });
    }

    fn screen_file(&self, key: &str, node: &ScreenNode, kind: SourceKind) -> bool {
        let port = match kind {
            SourceKind::Video => VIDEO,
            _ => IMAGE,
        };
        let target = Target::Socket(SocketKey::new(
            GraphRef::Material(key.to_owned()),
            node.socket(port),
        ));
        let look = self.look();
        look.value_at(
            self.workbench.library(),
            &target,
            self.transport.frame() as f32,
        )
        .and_then(|value| look.value_to_socket(&target, &value))
        .and_then(|value| value.asset().map(|asset| !asset.trim().is_empty()))
        .unwrap_or(false)
    }
}

impl ScreenEditing for Animator {
    fn screens_of(&self, role: PropRole) -> Vec<ScreenRow> {
        self.item_screens(role)
            .into_iter()
            .map(|screen| ScreenRow {
                surface: screen.surface,
                display: screen.shown.display,
                brightness: screen.shown.brightness,
            })
            .collect()
    }

    fn camera_names(&self) -> Vec<String> {
        Animator::camera_names(self)
    }

    fn held_camera(&self, role: PropRole) -> Option<String> {
        let PropRole::Item(item) = role else {
            return None;
        };
        self.held_camera_of(item)
    }

    fn change_screen(&mut self, role: PropRole, screen: usize, change: ScreenChange) {
        let Some(ItemScreen { key, shown, .. }) = self.item_screens(role).into_iter().nth(screen)
        else {
            return;
        };
        let node = shown.node;
        let sockets = match change {
            ScreenChange::Stop => return self.stop_screen(role, &key),
            ScreenChange::Source(kind @ (SourceKind::Video | SourceKind::Image)) => {
                let holds = self.screen_file(&key, &node, kind);
                if !holds {
                    return self.choose_screen_file(key, node, kind);
                }
                vec![(SOURCE, number(kind.option() as f32))]
            }
            ScreenChange::Source(kind) => vec![(SOURCE, number(kind.option() as f32))],
            ScreenChange::Camera(name) => vec![
                (SOURCE, number(SourceKind::Camera.option() as f32)),
                (CAMERA, SocketValue::Asset(name)),
            ],
            ScreenChange::ChooseFile => {
                let kind = shown.display.source.kind();
                return self.choose_screen_file(key, node, kind);
            }
            ScreenChange::StartHere => {
                let frame = self.transport.time() * FRAMES_PER_SECOND;
                vec![(START, number(frame.round()))]
            }
            ScreenChange::Speed(speed) => vec![(SPEED, number(speed))],
            ScreenChange::Looping(looping) => vec![(LOOP, number(f32::from(u8::from(looping))))],
            ScreenChange::Fit(fit) => vec![(FIT, number(fit.option() as f32))],
            ScreenChange::Brightness(brightness) => vec![(BRIGHTNESS, number(brightness))],
        };
        self.set_screen(&key, &node, sockets);
    }

    fn surface_suggestions(&self, role: PropRole) -> Vec<SurfaceSuggestion> {
        let PropRole::Item(item) = role else {
            return Vec::new();
        };
        let Some(track) = self.cast.item(item) else {
            return Vec::new();
        };
        let look = self.look();
        let name = Name::new(&track.prop.name);
        let holds_camera = self.held_camera_of(item).is_some();
        track
            .prop
            .model
            .materials
            .iter()
            .enumerate()
            .filter_map(|(index, material)| {
                let role = SurfaceRole::guess(&material.name)?;
                let index = index as u32;
                let screened = look
                    .slots
                    .slot(name, index)
                    .and_then(|slot| look.materials.get(slot.material.as_deref()?))
                    .is_some_and(|graph| !screen_nodes(graph).is_empty());
                let offered = match role {
                    SurfaceRole::Screen => !screened,
                    SurfaceRole::Lens => !holds_camera,
                };
                offered.then(|| SurfaceSuggestion {
                    material: index,
                    name: material.name.clone(),
                    role,
                })
            })
            .collect()
    }

    fn use_suggestion(&mut self, role: PropRole, suggestion: &SurfaceSuggestion) {
        let PropRole::Item(item) = role else {
            return;
        };
        let Some(track) = self.cast.item(item) else {
            return;
        };
        match suggestion.role {
            SurfaceRole::Screen => {
                let figure = Name::new(&track.prop.name);
                match self.held_camera_of(item) {
                    Some(camera) => self.show_on_surface(
                        figure,
                        vec![suggestion.material],
                        ScreenPick::Camera(camera),
                    ),
                    None => self.in_undo_group(|animator| {
                        animator.dress_surfaces(figure, &[suggestion.material], &blank_display());
                    }),
                }
            }
            SurfaceRole::Lens => {
                let Some((point, normal)) = material_centre(&track.prop.model, suggestion.material)
                else {
                    self.notice = Some(wording::no_material());
                    return;
                };
                self.add_lens(item, lens_placement(point, normal));
            }
        }
    }

    fn choose_screen_surface(&mut self, role: PropRole, pick: ScreenPick) {
        let PropRole::Item(item) = role else {
            return;
        };
        let Some(track) = self.cast.item(item) else {
            return;
        };
        if let [_] = track.prop.model.materials.as_slice() {
            let figure = Name::new(&track.prop.name);
            return self.show_on_surface(figure, vec![0], pick);
        }
        self.start_surface_pick(SurfacePick {
            purpose: animator_cast::SurfacePurpose::Screen(item),
            screen: Some(pick),
        });
    }

    fn hold_in_hand(&mut self, role: PropRole, figure: FigureId, side: Side) {
        let PropRole::Item(item) = role else {
            return;
        };
        let Some(holder) = self.cast.figure(figure) else {
            return;
        };
        let frame = self.transport.frame();
        let Some((anchor, settings)) = self.hand_placement(item, figure, side, frame) else {
            self.notice = Some(wording::no_hand(&holder.name));
            return;
        };
        self.in_undo_group(|animator| {
            animator.anchor_prop(role, Some(anchor), None);
            animator.arrange(role, &settings);
        });
    }
}
