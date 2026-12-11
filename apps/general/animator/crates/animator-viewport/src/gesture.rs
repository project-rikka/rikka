use std::sync::Arc;

use animator_body::Expression;
use animator_cast::{FigureId, PropRole, SurfacePurpose};
use animator_fluid::{Anchor, EmitterId, EmitterSetting, EmitterValue};
use animator_hold::{Hold, HoldId};
use animator_look::world::LightPlacement;
use animator_motion::PoseSample;
use animator_prop::PropSetting;
use animator_sound::{SoundSetting, TrackId};
use animator_stage::SurfaceHit;
use rikka_model::glam::Vec3;
use rikka_physics_tailor::ClothSettings;
use rikka_shader_graph::NodeId;

use crate::Marker;

#[derive(Clone, Debug, PartialEq)]
pub enum Gesture {
    Focus(Option<Marker>),
    Pose(Box<PoseSample>),
    Express(Expression, f32),
    Grasp(Box<Hold>),
    Hold(FigureId, Box<Hold>),
    ReleaseHold(FigureId, HoldId),
    Pour(EmitterId, EmitterSetting, EmitterValue),
    Attach {
        setting: EmitterSetting,
        anchor: Anchor,
        offset: Vec3,
    },
    Wind(animator_wind::WindSetting, f32),
    Tailor(FigureId, Arc<ClothSettings>),
    Place(NodeId, Vec3),
    PlaceLight {
        node: NodeId,
        from: LightPlacement,
        to: LightPlacement,
    },
    ChooseLight(NodeId),
    Arrange {
        role: PropRole,
        settings: Vec<(PropSetting, f32)>,
    },
    DraftSound {
        track: TrackId,
        levels: Vec<(SoundSetting, f32)>,
    },
    Sound {
        track: TrackId,
        levels: Vec<(SoundSetting, f32)>,
    },
    RevertSound {
        track: TrackId,
        levels: Vec<(SoundSetting, f32)>,
    },
    ChooseTrack(TrackId),
    Surface(SurfacePurpose, Option<SurfaceHit>),
    CancelSurface,
}
