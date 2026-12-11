use std::sync::Arc;

use animator_body::{Body, Faces};
use animator_cast::{Figure, PropTrack, Skeleton, TakePlayback};
use animator_fluid::Emitter;
use animator_look::Look;
use animator_motion::{CameraMotion, Take};
use animator_prop::{PropKind, PropMotion};
use animator_wind::WindMotion;
use rikka_model::glam::Vec3;
use rikka_model::humanoid::Anatomy;
use rikka_model::mmd::Pmx;
use rikka_model::{Model, NodeId};
use rikka_model_gpu::HeadRest;

use crate::format::PieceKind;

#[derive(Clone, Debug)]
pub struct FigureSource {
    pub name: String,
    pub model: Arc<Model>,
    pub anatomy: Arc<Anatomy>,
    pub skeleton: Arc<Skeleton>,
    pub body: Option<Arc<Body>>,
    pub faces: Arc<Faces>,
    pub head: Option<HeadRest>,
    pub take: Arc<Take>,
    pub playback: Option<Arc<TakePlayback>>,
}

impl FigureSource {
    #[must_use]
    pub fn of(figure: &Figure) -> Self {
        Self {
            name: figure.name.clone(),
            model: Arc::clone(&figure.model),
            anatomy: Arc::clone(&figure.anatomy),
            skeleton: Arc::clone(&figure.skeleton),
            body: figure.body.clone(),
            faces: Arc::clone(&figure.faces),
            head: figure.head,
            take: Arc::clone(&figure.take),
            playback: figure.playback.clone(),
        }
    }

    pub(crate) fn bone(&self, name: &str) -> Option<NodeId> {
        Some(self.skeleton.named(name)?.node)
    }
}

#[derive(Clone, Debug)]
pub struct PropSource {
    pub name: String,
    pub kind: PropKind,
    pub model: Arc<Model>,
    pub faces: Arc<Faces>,
    pub motion: PropMotion,
    pub take: Arc<Take>,
    pub playback: Option<Arc<TakePlayback>>,
}

impl PropSource {
    #[must_use]
    pub fn of(track: &PropTrack) -> Self {
        let prop = &track.prop;
        Self {
            name: prop.name.clone(),
            kind: prop.kind,
            model: Arc::clone(&prop.model),
            faces: Arc::clone(&prop.faces),
            motion: prop.motion.clone(),
            take: Arc::clone(&prop.take),
            playback: track.playback.clone(),
        }
    }

    pub(crate) fn last_frame(&self) -> u32 {
        self.motion.last_frame().max(self.take.last_frame())
    }
}

#[derive(Clone, Debug)]
pub struct LookSource {
    pub look: Arc<Look>,
    pub camera: Option<Arc<CameraMotion>>,
    pub eye: Vec3,
    pub focus: Option<String>,
}

#[derive(Clone, Debug)]
pub struct EmitterSource {
    pub emitter: Arc<Emitter>,
    pub gravity: Vec3,
}

#[derive(Clone, Debug)]
pub struct SceneSource {
    pub name: String,
    pub figures: Vec<FigureSource>,
    pub camera: Option<Arc<CameraMotion>>,
    pub props: Vec<PropSource>,
    pub look: LookSource,
    pub emitters: Vec<EmitterSource>,
    pub wind: Arc<WindMotion>,
    pub last_frame: u32,
}

#[derive(Clone, Debug)]
pub enum Piece {
    Figure {
        figure: Box<FigureSource>,
        figures: Vec<FigureSource>,
    },
    Camera {
        camera: Arc<CameraMotion>,
        figures: Vec<FigureSource>,
    },
    Prop {
        prop: Box<PropSource>,
        figures: Vec<FigureSource>,
        items: Vec<PropSource>,
    },
    Look {
        look: Box<LookSource>,
        figures: Vec<FigureSource>,
    },
    Emitter {
        emitter: EmitterSource,
        figures: Vec<FigureSource>,
    },
    Wind(Arc<WindMotion>),
    Scene(Box<SceneSource>),
}

impl Piece {
    #[must_use]
    pub fn kind(&self) -> PieceKind {
        match self {
            Self::Figure { figure, .. } => PieceKind::Figure {
                humanoid: figure.body.is_some(),
                pmx: figure.model.extensions.contains::<Pmx>(),
            },
            Self::Prop { prop, .. } => PieceKind::Prop {
                humanoid: is_humanoid(&prop.model),
                pmx: prop.model.extensions.contains::<Pmx>(),
            },
            Self::Camera { .. } => PieceKind::Camera,
            Self::Look { .. } => PieceKind::Look,
            Self::Emitter { .. } => PieceKind::Emitter,
            Self::Wind(_) => PieceKind::Wind,
            Self::Scene(_) => PieceKind::Scene,
        }
    }
}

#[must_use]
pub fn is_humanoid(model: &Model) -> bool {
    Anatomy::recognize(model)
        .humanoid()
        .missing()
        .next()
        .is_none()
}
