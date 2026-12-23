use animator_stage::StageError;

use rikka_assist::Refusal;

use crate::arrival::ReadError;

#[derive(Debug, thiserror::Error)]
pub(crate) enum ServeError {
    #[error("{news}\n{source}")]
    After {
        news: String,
        #[source]
        source: Box<ServeError>,
    },
    #[error("nothing was changed; {0}")]
    LeftAll(#[source] Box<ServeError>),
    #[error("step {} ({op}): {source}", index + 1)]
    AtStep {
        index: usize,
        op: &'static str,
        #[source]
        source: Box<ServeError>,
    },
    #[error("{0}")]
    Refused(String),
    #[error("there are no figures in the scene")]
    NoFigures,
    #[error("\"{name}\" was removed from the scene")]
    SubjectRemoved { name: String },
    #[error("\"{name}\" is taken; choose another name")]
    NameTaken { name: String },
    #[error("\"{subject}\" has no bone \"{bone}\"; Inspect its `bones`")]
    UnknownBone { subject: String, bone: String },
    #[error("\"{name}\" has no humanoid skeleton, so it cannot be posed by parts; use `bones.key`")]
    NotHumanoid { name: String },
    #[error(
        "\"{name}\" is keyed bone by bone while the person edits in detail mode; ask them to switch to easy editing to pose it by parts"
    )]
    KeyedByBones { name: String },
    #[error("\"{bone}\" of \"{name}\" is keyed by parts; use `figure.pose`")]
    KeyedByParts { name: String, bone: String },
    #[error("frame {frame}: {reason}")]
    UnknownMorph { frame: u32, reason: String },
    #[error(
        "frame {frame}: \"{figure}\" has no morphs for the expression \"{expression}\"; use `morphs`"
    )]
    MissingExpression {
        frame: u32,
        figure: String,
        expression: &'static str,
    },
    #[error(transparent)]
    Value(#[from] animator_assistant::ArgumentError),
    #[error("\"{figure}\" has no cloth or hair pieces")]
    NoPieces { figure: String },
    #[error("cannot analyze the cloth")]
    Cloth(#[source] std::sync::Arc<rikka_physics_tailor::Error>),
    #[error("\"{subject}\" wears nothing on its {part}; Inspect its `outfit`")]
    NothingWorn { subject: String, part: &'static str },
    #[error("\"{subject}\" has no materials to show or hide")]
    NoWardrobe { subject: String },
    #[error("\"{name}\" has no body motion to refine")]
    NoBodyMotion { name: String },
    #[error(
        "the motion of \"{name}\" changed while it was refined, by an earlier step of this call or by the person; refine it in a call of its own"
    )]
    MotionChanged { name: String },
    #[error("there was no garment to take off")]
    NothingToExtract,
    #[error("\"{figure}\" has no model file, so its garments cannot come off")]
    NoModelFile { figure: String },
    #[error("\"{figure}\" cannot ride its own bone")]
    OwnBone { figure: String },
    #[error("\"{garment}\" has no surface to hold")]
    NothingToHold { garment: String },
    #[error("the {hand} hand of \"{figure}\" holds nothing at frame {frame}")]
    NotHolding {
        figure: String,
        hand: &'static str,
        frame: u32,
    },
    #[error("a hand only grips `mesh` cloth; set the `physics` of \"{figure}\" to `mesh` first")]
    NoMesh { figure: String },
    #[error("cloth is off; ask the person to turn physics on")]
    PhysicsOff,
    #[error("\"{subject}\" holds no such keys: {kinds}")]
    ForeignKeys { subject: String, kinds: String },
    #[error("\"{item}\" has no `{setting}`")]
    NoSetting { item: String, setting: &'static str },
    #[error("\"{item}\" is no board; only boards have a width and height")]
    NotBoard { item: String },
    #[error("the stage keeps its name")]
    StageName,
    #[error("the stage stands on its own; only items attach")]
    StageAttached,
    #[error("\"{name}\" is no camera item")]
    NotCamera { name: String },
    #[error("cannot attach it")]
    Holder(#[from] animator_prop::Error),
    #[error("\"{figure}\" has no hand to hold it")]
    NoHand { figure: String },
    #[error("\"{item}\" has several surfaces; give the `surface`: {surfaces}")]
    WhichSurface { item: String, surfaces: String },
    #[error(
        "{surface} of \"{item}\" shows nothing yet; give a `camera`, `video`, `picture` or `mirror`"
    )]
    NoScreen { item: String, surface: String },
    #[error("\"{figure}\" has no skin material to weep from")]
    NoSkin { figure: String },
    #[error("only a `blob` has a `size`")]
    NoBlob,
    #[error("a `{shape}` takes no `{setting}`")]
    IdleSetting {
        shape: &'static str,
        setting: &'static str,
    },
    #[error("`{setting}` {value} is out of range; it takes {range}")]
    LiquidRange {
        setting: &'static str,
        value: f32,
        range: String,
    },
    #[error("a liquid pours for at least one frame and starts within the longest scene")]
    BadPour,
    #[error("{width}×{height} is no picture size; both sides are even, from 16 to 8192")]
    BadSize { width: u32, height: u32 },
    #[error("cannot render the frames")]
    Capture(#[source] StageError),
    #[error("the stage closed before it drew")]
    StageClosed,
    #[error("the stage did not draw in time; the window may be hidden or minimised")]
    RenderTimeout,
    #[error("cannot assemble the contact sheet")]
    ContactSheet(#[source] rikka_contact_sheet::Error),
    #[error("cannot write the picture")]
    Picture(#[from] rikka_image::Error),
    #[error("cannot write the picture")]
    PictureFile(#[from] std::io::Error),
    #[error("the drawing task stopped")]
    DrawingTask(#[source] tokio::task::JoinError),
    #[error("the scene is busy loading or exporting; try again when it settles")]
    Busy,
    #[error("there is nothing to undo")]
    NothingToUndo,
    #[error("there is nothing to redo")]
    NothingToRedo,
    #[error("the scene is untitled; give a `path` to save it to")]
    Untitled,
    #[error("the scene has unsaved changes; save it first, or pass `discard` to lose them")]
    Unsaved,
    #[error("cannot use the file")]
    Document(#[from] animator_document::Error),
    #[error(transparent)]
    Read(#[from] ReadError),
    #[error("nothing arrived; {0}")]
    NothingArrived(String),
    #[error("cannot make the look's files relative")]
    Look(#[from] animator_look::Error),
    #[error(transparent)]
    MotionExport(#[from] animator_motion_export::Error),
    #[error("\"{subject}\" has no motion to export")]
    NothingToExport { subject: String },
    #[error("\"{subject}\" cannot be exported as {format}: {reason}")]
    UnsupportedFormat {
        format: String,
        subject: String,
        reason: animator_motion_export::Reason,
    },
    #[error("the whole scene is written as glb, gltf or fbx; Save keeps it as a scene file")]
    SceneAsMotion,
    #[error("there are no figures to film")]
    NothingToFilm,
    #[error("there is no sound to export")]
    NoSound,
    #[error("a scene ending at frame {last} has no frames from {from}")]
    PastEnd { from: u32, last: u32 },
    #[error("{extension} cannot hold VR video; use .mp4 or .mkv")]
    NoSpherical { extension: &'static str },
    #[error(
        "the output is {width}×{height}; a video needs even sides, set them with `output.size`"
    )]
    OddSize { width: u32, height: u32 },
    #[error("cannot export")]
    Export(#[from] animator_export::ExportError),
    #[error("the export failed: {0}")]
    ExportFailed(String),
    #[error("the export was cancelled")]
    Cancelled,
    #[error(transparent)]
    Sound(#[from] animator_sound::Error),
    #[error("there is no sound track {track}; the tracks are {tracks}")]
    UnknownTrack { track: String, tracks: String },
    #[error("there is no sound clip {clip}; Inspect `sound` for clip ids")]
    UnknownClip { clip: u32 },
    #[error("{file} was not read")]
    Unread { file: String },
}

impl Refusal for ServeError {
    fn after(self, news: String) -> ServeError {
        ServeError::After {
            news,
            source: Box::new(self),
        }
    }
}

impl ServeError {
    pub(super) fn at_step(self, index: usize, op: &'static str) -> ServeError {
        ServeError::AtStep {
            index,
            op,
            source: Box::new(self),
        }
    }

    pub(super) fn leaving_all(self) -> ServeError {
        ServeError::LeftAll(Box::new(self))
    }
}
