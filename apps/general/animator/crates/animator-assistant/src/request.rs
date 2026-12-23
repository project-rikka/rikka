use std::path::PathBuf;

use crate::look::{GraphEdits, LookKeys, LookQuery, LookReset, MaterialEdits, NodesQuery};
use crate::sound::SoundEdits;
use animator_body::{Dof, Expression, HandPreset, HumanBone, Limb, Side};
use animator_cloth::{Knob, PhysicsMode};
use animator_fluid::{Aim, EmitterSetting, Preset as LiquidPreset};
use animator_library::Shelf;
use animator_look::Target;
use animator_motion::{GazeMode, Part, Tag};
use animator_prop::PropSetting;
use animator_refine::Recipe;
use animator_screen::Fit;
use animator_sheet::Lane;
use animator_solve::EyeDirection;
use animator_wind::WindSetting;
use rikka_mmd::VmdCurve;
use rikka_model_core::PartSlot;
use rikka_model_core::glam::Vec3;
use rikka_physics_tailor::Preset;

#[derive(Clone, Debug, PartialEq)]
pub enum ToolRequest {
    Scene,
    Inspect(InspectRequest),
    Look(LookQuery),
    Nodes(NodesQuery),
    Library(LibraryQuery),
    Render(RenderRequest),
    Edit(EditRequest),
    Timeline(TimelineRequest),
    History(HistoryRequest),
    Import(Vec<ImportFile>),
    RemoveFigure { figure: String },
    New { discard: bool },
    Open { path: PathBuf, discard: bool },
    Save { path: Option<PathBuf> },
    Export(ExportRequest),
}

#[derive(Clone, Debug, PartialEq)]
pub struct EditRequest {
    pub name: String,
    pub steps: Vec<Step>,
    pub view: Option<RenderRequest>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Step {
    pub op: &'static str,
    pub change: Change,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Change {
    Pose {
        figure: String,
        keys: Vec<PoseKey>,
    },
    Cloth {
        figure: String,
        physics: Option<PhysicsMode>,
        gravity: Option<f32>,
        feel: Vec<(Knob, f32)>,
        pieces: Vec<PieceRequest>,
    },
    Outfit(OutfitChange),
    TakeOff(TakeOffChange),
    Parent(ParentChange),
    Hold(HoldChange),
    Release {
        figure: String,
        hand: Side,
        frame: Option<u32>,
    },
    Bones(BoneChange),
    Refine(RefineChange),
    Clear {
        subject: String,
    },
    Camera(Vec<CameraKey>),
    Follow {
        bone: Option<BoneRef>,
        frame: Option<u32>,
    },
    Cut {
        camera: Option<String>,
        frame: Option<u32>,
    },
    Keys(KeysRequest),
    CopyKeys(KeysCopy),
    Graph(GraphEdits),
    Materials(MaterialEdits),
    LookKeys(LookKeys),
    ResetLook(LookReset),
    Wind(WindEdit),
    Sound(SoundEdits),
    Item(ItemStep),
    Liquid(LiquidStep),
    Output {
        width: u32,
        height: u32,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BoneRef {
    pub figure: String,
    pub bone: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Aspect {
    Pose,
    Bones,
    Cloth,
    Outfit,
    Holds,
    Keys,
}

#[derive(Clone, Debug, PartialEq)]
pub struct InspectRequest {
    pub subject: String,
    pub aspects: Vec<Aspect>,
    pub frame: Option<u32>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct LibraryQuery {
    pub shelf: Option<Shelf>,
    pub search: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TimelineRequest {
    pub frame: Option<u32>,
    pub play: Option<bool>,
    pub subject: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HistoryRequest {
    List,
    Undo(u32),
    Redo(u32),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ImportRole {
    Figure,
    Stage,
    Accessory,
    Motion,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ImportFile {
    pub path: PathBuf,
    pub role: Option<ImportRole>,
    pub onto: Option<String>,
    pub member: Option<String>,
    pub clip: Option<usize>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum ExportRequest {
    Motion(MotionExport),
    Video(VideoExport),
    Sound {
        path: PathBuf,
        span: ExportSpan,
    },
    Picture {
        path: PathBuf,
        frame: Option<u32>,
        view: RenderView,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub struct MotionExport {
    pub subject: String,
    pub format: String,
    pub path: PathBuf,
    pub meshes: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ExportSpan {
    pub from: Option<u32>,
    pub to: Option<u32>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct VideoExport {
    pub path: PathBuf,
    pub span: ExportSpan,
    pub fps: Option<String>,
    pub quality: Option<u8>,
    pub projection: Option<String>,
    pub sound: Option<bool>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct OutfitChange {
    pub wearer: String,
    pub parts: Vec<PartSlot>,
    pub materials: Vec<String>,
    pub shown: bool,
    pub frame: Option<u32>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Resting {
    Hang { on: String },
    Lay { on: Option<String> },
    Drop,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TakeOffChange {
    pub figure: String,
    pub parts: Vec<PartSlot>,
    pub materials: Vec<String>,
    pub how: Resting,
    pub copy: bool,
    pub name: Option<String>,
    pub frame: Option<u32>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ParentTo {
    Own,
    Ground,
    Bone(BoneRef),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParentChange {
    pub figure: String,
    pub bone: Option<String>,
    pub to: ParentTo,
    pub frame: Option<u32>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct RefineChange {
    pub figure: String,
    pub recipe: Recipe,
}

#[derive(Clone, Debug, PartialEq)]
pub struct HoldChange {
    pub figure: String,
    pub hand: Side,
    pub garment: String,
    pub worn_by: Option<String>,
    pub at: Vec3,
    pub reach: Option<f32>,
    pub from: Option<u32>,
    pub until: Option<u32>,
    pub ease: Option<u32>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct BoneKey {
    pub frame: u32,
    pub bone: String,
    pub offset: Option<Vec3>,
    pub turn: Option<Vec3>,
    pub curve: Option<VmdCurve>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct BoneChange {
    pub subject: String,
    pub keys: Vec<BoneKey>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum LaneRef {
    Named(String),
    Look(Target),
}

impl LaneRef {
    #[must_use]
    pub fn covers(&self, lane: &Lane) -> bool {
        match (self, lane) {
            (Self::Look(target), Lane::Look(held)) => target == held,
            (Self::Look(_), _) | (Self::Named(_), Lane::Look(_)) => false,
            (Self::Named(name), Lane::Camera) => name == "camera",
            (Self::Named(name), lane) => lane.name() == name,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct KeysCopy {
    pub subject: KeysSubject,
    pub onto: Option<KeysSubject>,
    pub span: KeySpan,
    pub at: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HolderRef {
    World,
    Bone(BoneRef),
    Hand { figure: String, side: Side },
    Item { item: String, bone: Option<String> },
}

#[derive(Clone, Debug, PartialEq)]
pub enum ScreenShown {
    Off,
    Mirror,
    Camera(String),
    Video(PathBuf),
    Picture(PathBuf),
}

#[derive(Clone, Debug, PartialEq)]
pub struct ScreenChange {
    pub surface: Option<String>,
    pub shown: Option<ScreenShown>,
    pub start: Option<u32>,
    pub speed: Option<f32>,
    pub looping: Option<bool>,
    pub fit: Option<Fit>,
    pub brightness: Option<f32>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum ItemStep {
    AddCamera {
        name: String,
        levels: Vec<(PropSetting, f32)>,
    },
    AddBoard {
        name: String,
        width: Option<f32>,
        height: Option<f32>,
        levels: Vec<(PropSetting, f32)>,
    },
    Set {
        item: String,
        name: Option<String>,
        width: Option<f32>,
        height: Option<f32>,
        levels: Vec<(PropSetting, f32)>,
        frame: Option<u32>,
        curve: Option<VmdCurve>,
    },
    Attach {
        item: String,
        to: HolderRef,
        frame: Option<u32>,
    },
    Screen {
        item: String,
        change: ScreenChange,
    },
    Remove {
        item: String,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub struct SpotChange {
    pub at: Option<[f32; 3]>,
    pub on: Option<Option<BoneRef>>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum LiquidShape {
    Stream,
    Shower,
    Drip,
    Blob,
    Surface { figure: String },
}

#[derive(Clone, Debug, PartialEq)]
pub struct LiquidChange {
    pub shape: Option<LiquidShape>,
    pub aim: Option<Aim>,
    pub preset: Option<LiquidPreset>,
    pub launch: SpotChange,
    pub target: SpotChange,
    pub size: Option<f32>,
    pub start: Option<u32>,
    pub length: Option<u32>,
    pub levels: Vec<(EmitterSetting, f32)>,
    pub frame: Option<u32>,
    pub curve: Option<VmdCurve>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum LiquidStep {
    Add {
        name: String,
        change: Box<LiquidChange>,
    },
    Set {
        liquid: String,
        change: Box<LiquidChange>,
    },
    Remove {
        liquid: String,
    },
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct PieceRequest {
    pub piece: String,
    pub preset: Option<Preset>,
    pub enabled: Option<bool>,
    pub feel: Vec<(Knob, f32)>,
    pub reset: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct WindEdit {
    pub resting: Vec<(WindSetting, f32)>,
    pub keys: Vec<WindKeyRequest>,
    pub clear: Vec<WindSetting>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct WindKeyRequest {
    pub frame: u32,
    pub values: Vec<(WindSetting, f32)>,
    pub curve: Option<VmdCurve>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct PoseKey {
    pub frame: u32,
    pub tag: Option<Tag>,
    pub rest: Vec<Part>,
    pub joints: Vec<JointRotation>,
    pub hips: Option<Hips>,
    pub hands: Vec<(Side, HandPreset)>,
    pub expressions: Vec<(Expression, f32)>,
    pub morphs: Vec<(String, f32)>,
    pub gaze: Option<GazeRequest>,
    pub reach: Vec<(Extremity, Vec3)>,
    pub pins: Vec<(Limb, bool)>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct JointRotation {
    pub bone: HumanBone,
    pub dof: Dof,
    pub degrees: f32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Hips {
    pub position: Option<Vec3>,
    pub yaw: Option<f32>,
    pub pitch: Option<f32>,
    pub roll: Option<f32>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct GazeRequest {
    pub mode: Option<GazeMode>,
    pub target: Option<Vec3>,
    pub weight: Option<f32>,
    pub head_follow: Option<f32>,
    pub left_eye: Option<EyeDirection>,
    pub right_eye: Option<EyeDirection>,
}

impl GazeRequest {
    #[must_use]
    pub fn eye(&self, side: Side) -> Option<EyeDirection> {
        match side {
            Side::Left => self.left_eye,
            Side::Right => self.right_eye,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Extremity {
    Hand(Side),
    Foot(Side),
}

impl Extremity {
    #[must_use]
    pub fn limb(self) -> Limb {
        match self {
            Self::Hand(Side::Left) => Limb::LeftArm,
            Self::Hand(Side::Right) => Limb::RightArm,
            Self::Foot(side) => side.leg(),
        }
    }

    #[must_use]
    pub fn name(self) -> &'static str {
        self.limb().chain()[2].name()
    }

    pub(crate) const ALL: [Self; 4] = [
        Self::Hand(Side::Left),
        Self::Hand(Side::Right),
        Self::Foot(Side::Left),
        Self::Foot(Side::Right),
    ];
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CameraKey {
    pub frame: u32,
    pub placement: Placement,
    pub curve: Option<VmdCurve>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placement {
    pub target: Vec3,
    pub stand: CameraPosition,
    pub roll: f32,
    pub fov: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum CameraPosition {
    Eye(Vec3),
    Orbit {
        yaw: f32,
        elevation: f32,
        distance: f32,
    },
}

impl Placement {
    #[must_use]
    pub fn orbit(&self) -> (f32, f32, f32) {
        match self.stand {
            CameraPosition::Orbit {
                yaw,
                elevation,
                distance,
            } => (yaw, elevation, distance),
            CameraPosition::Eye(eye) => {
                let away = eye - self.target;
                let distance = away.length();
                if distance <= f32::EPSILON {
                    return (0.0, 0.0, 0.0);
                }
                let along = away / distance;
                (
                    along.x.atan2(along.z).to_degrees(),
                    along.y.clamp(-1.0, 1.0).asin().to_degrees(),
                    distance,
                )
            }
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum KeysSubject {
    Camera,
    Look,
    Named(String),
}

#[derive(Clone, Debug, PartialEq)]
pub struct KeysRequest {
    pub subject: KeysSubject,
    pub action: KeysAction,
    pub span: KeySpan,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct KeySpan {
    pub lanes: Vec<LaneRef>,
    pub from: Option<u32>,
    pub to: Option<u32>,
}

impl KeySpan {
    #[must_use]
    pub fn covers(&self, lane: &Lane, frame: u32) -> bool {
        self.from.is_none_or(|from| frame >= from)
            && self.to.is_none_or(|to| frame <= to)
            && (self.lanes.is_empty() || self.lanes.iter().any(|held| held.covers(lane)))
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum KeysAction {
    Delete,
    Shift(i64),
    Curve(VmdCurve),
    Tag(Tag),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum RenderView {
    Film,
    View,
    Placed(Placement),
}

#[derive(Clone, Debug, PartialEq)]
pub struct RenderRequest {
    pub frames: Vec<u32>,
    pub view: RenderView,
    pub width: u32,
}
