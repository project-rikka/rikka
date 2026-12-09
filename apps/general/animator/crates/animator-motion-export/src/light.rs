use std::collections::HashMap;
use std::f32::consts::{FRAC_PI_2, PI};

use animator_cast::Shot;
use animator_look::world::{Backdrop, LightLook, PanoramaLook};
use animator_look::{Plans, shared_library};
use rikka_model::glam::{Mat3, Quat, Vec3};
use rikka_model::{
    Animation, Curve, Light, LightId, LightKind, Model, Node, NodeId, PropertyTrack, Transform,
    Warning,
};
use rikka_renderer_3d::{
    LUX_PER_UNIT, Light as Lamp, LightKind as LampKind, Panorama, PanoramaSun,
};

use crate::channels::{
    ANIMATION, changes, color_channel, number_channel, time_of, transform_channels,
    visibility_channel,
};
use crate::company::Company;
use crate::error::Result;
use crate::figure::Baked;
use crate::format::MotionFormat;
use crate::source::LookSource;
use crate::vmd::LeadingLight;

const STAGE_LIGHT: &str = "Stage Light";
const SUN: &str = "Sun";
const MOON: &str = "Moon";
const PANORAMA_SUN: &str = "Panorama Sun";
const SAME_DIRECTION: f32 = 0.999;
const MMD_LIGHT_LEVEL: f32 = 154.0 / 255.0;
pub(crate) const LOOK: &str = "Look";

#[derive(Clone, Copy, Debug)]
struct Shine {
    lamp: Lamp,
    on: bool,
}

struct Track {
    key: String,
    name: String,
    frames: Vec<Option<Shine>>,
}

pub(crate) struct Lit {
    tracks: Vec<Track>,
    leading: Vec<Option<LeadingLight>>,
    pub(crate) warnings: Vec<Warning>,
}

pub(crate) fn frames(look: &LookSource, figures: &[crate::source::FigureSource]) -> usize {
    let camera = look.camera.as_ref().map_or(0, |camera| camera.last_frame());
    let figure = figures
        .iter()
        .map(|figure| figure.take.last_frame())
        .max()
        .unwrap_or(0);
    look.look.last_frame().max(camera).max(figure) as usize + 1
}

impl Lit {
    pub(crate) fn of(look: &LookSource, company: &Company<'_>, frames: usize) -> Result<Self> {
        let mut lit = Self {
            tracks: Vec::new(),
            leading: Vec::with_capacity(frames),
            warnings: Vec::new(),
        };
        let mut plans = Plans::default();
        let mut suns = Suns::default();
        let mut noted = Noted::default();
        for frame in 0..frames {
            let time = time_of(frame as u32);
            let evaluated = plans.evaluate(&look.look, shared_library(), frame as f32, time)?;
            let world = &evaluated.world;
            let eye = look
                .camera
                .as_ref()
                .filter(|camera| !camera.is_empty())
                .and_then(|camera| {
                    let shot = Shot::from(camera.pose_at(time)?);
                    let mount = camera
                        .follow_at(time)
                        .and_then(|anchor| company.frame_of(&anchor.figure, &anchor.bone, frame));
                    Some(shot.eye(mount))
                })
                .unwrap_or(look.eye);
            let focus = company.focus(frame).unwrap_or(Vec3::ZERO);
            let mut shining: Vec<(String, String, Shine)> = Vec::new();
            if let Some(Backdrop::Sky(sky)) = &world.backdrop {
                let to_sun = sky.to_sun();
                for lamp in sky.lights() {
                    let name = match direction_of(&lamp).dot(-to_sun) > SAME_DIRECTION {
                        true => SUN,
                        false => MOON,
                    };
                    shining.push((name.to_owned(), name.to_owned(), Shine { lamp, on: true }));
                }
                noted.environment = true;
            }
            if let Some(sun) = world.sunlight() {
                let strength = sun.color.max_element().max(f32::MIN_POSITIVE);
                let lamp = Lamp::directional(sun.toward)
                    .color(sun.color / strength)
                    .intensity(strength);
                shining.push((
                    STAGE_LIGHT.to_owned(),
                    STAGE_LIGHT.to_owned(),
                    Shine { lamp, on: true },
                ));
            }
            if let Some(Backdrop::Panorama(panorama)) = &world.backdrop {
                noted.environment = true;
                if let Some(lamp) = suns.light(panorama, &mut lit.warnings) {
                    shining.push((
                        PANORAMA_SUN.to_owned(),
                        PANORAMA_SUN.to_owned(),
                        Shine { lamp, on: true },
                    ));
                }
            }
            if world.ambient() != Vec3::ZERO {
                noted.ambient = true;
            }
            for (index, light) in world.lights.iter().enumerate() {
                noted.note(light);
                match light.light(focus, eye) {
                    Ok(lamp) => shining.push((
                        format!("light:{:?}", light.node),
                        format!("Light {}", index + 1),
                        Shine {
                            lamp,
                            on: light.shines(),
                        },
                    )),
                    Err(error) => noted.failures.push(error.to_string()),
                }
            }
            lit.leading.push(leading(world, &shining));
            lit.lay(frame, frames, shining);
        }
        lit.tracks
            .retain(|track| track.frames.iter().flatten().any(|shine| shine.on));
        noted.warn(&mut lit.warnings);
        Ok(lit)
    }

    fn lay(&mut self, frame: usize, frames: usize, shining: Vec<(String, String, Shine)>) {
        for (key, name, shine) in shining {
            let at = match self.tracks.iter().position(|track| track.key == key) {
                Some(at) => at,
                None => {
                    self.tracks.push(Track {
                        key,
                        name,
                        frames: vec![None; frames],
                    });
                    self.tracks.len() - 1
                }
            };
            self.tracks[at].frames[frame] = Some(shine);
        }
    }

    pub(crate) fn leading(&self) -> Vec<LeadingLight> {
        let mut held = None;
        self.leading
            .iter()
            .map(|light| {
                held = light.or(held);
                held.unwrap_or(LeadingLight {
                    color: Vec3::ZERO,
                    direction: Vec3::NEG_Y,
                })
            })
            .collect()
    }

    pub(crate) fn is_dark(&self) -> bool {
        self.tracks.is_empty()
    }

    pub(crate) fn model(&self, format: MotionFormat) -> Baked {
        let mut model = Model::default();
        model.animations.push(Animation::new(LOOK));
        let mut warnings = self.warnings.clone();
        let mut kinds_changed = false;
        for track in &self.tracks {
            kinds_changed |= self.lay_light(&mut model, track, format);
        }
        if kinds_changed {
            warnings.push(Warning::Unsupported(
                "a light that changes its kind keeps its first kind".to_owned(),
            ));
        }
        if self
            .tracks
            .iter()
            .any(|track| is_area(first(track).lamp.kind))
        {
            warnings.push(Warning::Unsupported(
                "area lights are written as point or spot lights of the same on-axis intensity"
                    .to_owned(),
            ));
        }
        Baked { model, warnings }
    }

    fn lay_light(&self, model: &mut Model, track: &Track, format: MotionFormat) -> bool {
        let first = first(track);
        let kind = first.lamp.kind;
        let held = held_frames(track);
        let light = LightId(model.lights.len() as u32);
        model.lights.push(
            Light::new(track.name.clone(), described_kind(&first.lamp))
                .color(first.lamp.color)
                .intensity(strength(&first.lamp, format)),
        );
        let node = NodeId(model.nodes.len() as u32);
        let placements: Vec<Transform> = held.iter().map(|shine| placement(&shine.lamp)).collect();
        let rest = placements[0];
        let shown: Vec<bool> = track
            .frames
            .iter()
            .map(|shine| shine.is_some_and(|shine| shine.on))
            .collect();
        model.nodes.push(
            Node::new(track.name.clone())
                .transform(rest)
                .light(light)
                .hidden(!shown[0] && !changes(&shown)),
        );
        model.roots.push(node);
        model.animations[ANIMATION.index()]
            .channels
            .extend(transform_channels(node, &placements, rest));
        model
            .property_channels
            .extend(visibility_channel(node, &shown));
        let colors: Vec<Vec3> = held.iter().map(|shine| shine.lamp.color).collect();
        model.property_channels.extend(color_channel(node, &colors));
        let strengths: Vec<f32> = held
            .iter()
            .map(|shine| strength(&shine.lamp, format))
            .collect();
        let mut scalars: Vec<(Vec<f32>, Animated)> =
            vec![(strengths, PropertyTrack::LightIntensity)];
        if let Some(ranges) = held.iter().map(|shine| range_of(&shine.lamp)).collect() {
            scalars.push((ranges, PropertyTrack::LightRange));
        }
        let cones: Option<Vec<(f32, f32)>> =
            held.iter().map(|shine| cone_of(&shine.lamp)).collect();
        if let Some(cones) = cones {
            let (inner, outer) = cones.into_iter().unzip();
            scalars.push((inner, PropertyTrack::SpotInnerAngle));
            scalars.push((outer, PropertyTrack::SpotOuterAngle));
        }
        for (samples, track) in scalars {
            model
                .property_channels
                .extend(number_channel(node, &samples, track));
        }
        held.iter()
            .any(|shine| std::mem::discriminant(&shine.lamp.kind) != std::mem::discriminant(&kind))
    }
}

type Animated = fn(Curve<f32>) -> PropertyTrack;

fn first(track: &Track) -> Shine {
    track
        .frames
        .iter()
        .flatten()
        .copied()
        .find(|shine| shine.on)
        .or_else(|| track.frames.iter().flatten().copied().next())
        .expect("a kept light shines at least once")
}

fn held_frames(track: &Track) -> Vec<Shine> {
    let mut held = first(track);
    track
        .frames
        .iter()
        .map(|shine| {
            if let Some(shine) = shine {
                held = *shine;
            }
            held
        })
        .collect()
}

fn leading(
    world: &animator_look::world::World,
    shining: &[(String, String, Shine)],
) -> Option<LeadingLight> {
    let lamp = shining
        .iter()
        .find(|(_, _, shine)| shine.on && matches!(shine.lamp.kind, LampKind::Directional { .. }))
        .map(|(_, _, shine)| shine.lamp)?;
    let color = match world.stage_light {
        Some(stage) if world.sunlight().is_some() => stage.color,
        _ => lamp.color * MMD_LIGHT_LEVEL,
    };
    Some(LeadingLight {
        color: color.clamp(Vec3::ZERO, Vec3::ONE),
        direction: direction_of(&lamp),
    })
}

fn direction_of(lamp: &Lamp) -> Vec3 {
    match lamp.kind {
        LampKind::Directional { direction }
        | LampKind::Spot { direction, .. }
        | LampKind::Rect { direction, .. }
        | LampKind::Disc { direction, .. } => direction,
        LampKind::Point { .. } | LampKind::Sphere { .. } | LampKind::Tube { .. } => Vec3::NEG_Y,
    }
}

fn position_of(lamp: &Lamp) -> Vec3 {
    match lamp.kind {
        LampKind::Directional { .. } => Vec3::ZERO,
        LampKind::Point { position, .. }
        | LampKind::Spot { position, .. }
        | LampKind::Rect { position, .. }
        | LampKind::Disc { position, .. }
        | LampKind::Sphere { position, .. }
        | LampKind::Tube { position, .. } => position,
    }
}

fn is_area(kind: LampKind) -> bool {
    matches!(
        kind,
        LampKind::Rect { .. }
            | LampKind::Disc { .. }
            | LampKind::Sphere { .. }
            | LampKind::Tube { .. }
    )
}

pub(crate) fn facing(direction: Vec3) -> Quat {
    let forward = direction.normalize_or(Vec3::NEG_Z);
    let up = match forward.dot(Vec3::Y).abs() > SAME_DIRECTION {
        true => Vec3::Z,
        false => Vec3::Y,
    };
    let right = forward.cross(up).normalize_or(Vec3::X);
    let up = right.cross(forward);
    Quat::from_mat3(&Mat3::from_cols(right, up, -forward))
}

fn placement(lamp: &Lamp) -> Transform {
    let rotation = match lamp.kind {
        LampKind::Point { .. } | LampKind::Sphere { .. } | LampKind::Tube { .. } => Quat::IDENTITY,
        _ => facing(direction_of(lamp)),
    };
    Transform {
        translation: position_of(lamp),
        rotation,
        scale: Vec3::ONE,
    }
}

fn range_of(lamp: &Lamp) -> Option<f32> {
    match lamp.kind {
        LampKind::Directional { .. } => None,
        LampKind::Point { range, .. }
        | LampKind::Spot { range, .. }
        | LampKind::Rect { range, .. }
        | LampKind::Disc { range, .. }
        | LampKind::Sphere { range, .. }
        | LampKind::Tube { range, .. } => Some(range),
    }
}

fn cone_of(lamp: &Lamp) -> Option<(f32, f32)> {
    match described_kind(lamp) {
        LightKind::Spot {
            inner_angle,
            outer_angle,
            ..
        } => Some((inner_angle, outer_angle)),
        LightKind::Directional | LightKind::Point { .. } => None,
    }
}

fn described_kind(lamp: &Lamp) -> LightKind {
    match lamp.kind {
        LampKind::Directional { .. } => LightKind::Directional,
        LampKind::Point { range, .. }
        | LampKind::Sphere { range, .. }
        | LampKind::Tube { range, .. } => LightKind::Point { range },
        LampKind::Spot {
            range,
            inner_angle,
            outer_angle,
            ..
        } => LightKind::Spot {
            range,
            inner_angle,
            outer_angle,
        },
        LampKind::Rect { range, .. } | LampKind::Disc { range, .. } => match lamp.two_sided {
            true => LightKind::Point { range },
            false => LightKind::Spot {
                range,
                inner_angle: 0.0,
                outer_angle: FRAC_PI_2,
            },
        },
    }
}

fn strength(lamp: &Lamp, format: MotionFormat) -> f32 {
    let projected = match lamp.kind {
        LampKind::Rect { width, height, .. } => width * height,
        LampKind::Disc { radius, .. } | LampKind::Sphere { radius, .. } => PI * radius * radius,
        LampKind::Tube { length, radius, .. } => 2.0 * radius * length + PI * radius * radius,
        _ => 1.0,
    };
    let relative = lamp.intensity * projected;
    match format.is_gltf() {
        true => relative * LUX_PER_UNIT,
        false => relative,
    }
}

#[derive(Default)]
struct Suns {
    known: HashMap<(String, u32), Option<PanoramaSun>>,
}

impl Suns {
    fn light(&mut self, panorama: &PanoramaLook, warnings: &mut Vec<Warning>) -> Option<Lamp> {
        let threshold = panorama.sun_clamp()?;
        let path = panorama.image.as_ref()?.as_str().to_owned();
        let sun = self
            .known
            .entry((path.clone(), threshold.to_bits()))
            .or_insert_with(|| match sun_of(&path, threshold) {
                Ok(sun) => sun,
                Err(reason) => {
                    warnings.push(Warning::Unsupported(format!(
                        "the panorama's sun is left out: {reason}"
                    )));
                    None
                }
            });
        let sun = (*sun)?;
        Some(sun.turned_light(panorama.rotation, panorama.tint * panorama.intensity))
    }
}

fn sun_of(path: &str, threshold: f32) -> std::result::Result<Option<PanoramaSun>, String> {
    let bytes = std::fs::read(path).map_err(|error| format!("cannot read {path}: {error}"))?;
    let image = rikka_image::Image::from_bytes(&bytes)
        .map_err(|error| format!("cannot decode {path}: {error}"))?;
    let (width, height) = image.dimensions();
    let pixels = image.into_rgba32f();
    let panorama = Panorama::new(width, height, &pixels).map_err(|error| error.to_string())?;
    Ok(panorama.sun(threshold))
}

#[derive(Default)]
struct Noted {
    environment: bool,
    ambient: bool,
    profiles: bool,
    linked: bool,
    failures: Vec<String>,
}

impl Noted {
    fn note(&mut self, light: &LightLook) {
        self.profiles |= light.profile.is_some();
        self.linked |= !light.figures.is_empty();
    }

    fn warn(mut self, warnings: &mut Vec<Warning>) {
        let notes = [
            (
                self.environment,
                "the sky or panorama lighting is written only as its sun",
            ),
            (self.ambient, "the stage's ambient light is not written"),
            (self.profiles, "IES light profiles are not written"),
            (
                self.linked,
                "lights that reach only some figures are written for every figure",
            ),
        ];
        warnings.extend(
            notes
                .into_iter()
                .filter(|(noted, _)| *noted)
                .map(|(_, note)| Warning::Unsupported(note.to_owned())),
        );
        self.failures.dedup();
        warnings.extend(self.failures.into_iter().map(Warning::Unsupported));
    }
}
