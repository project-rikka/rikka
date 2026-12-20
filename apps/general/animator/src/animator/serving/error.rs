use animator_stage::StageError;

#[derive(Debug, thiserror::Error)]
pub(crate) enum ServeError {
    #[error("there are no figures in the scene")]
    NoFigures,
    #[error("there is no figure \"{name}\"; the figures are {figures}")]
    UnknownFigure { name: String, figures: String },
    #[error("\"{name}\" was removed from the scene")]
    FigureRemoved { name: String },
    #[error("\"{name}\" has no humanoid skeleton, so it cannot be posed by parts")]
    NotHumanoid { name: String },
    #[error(
        "\"{name}\" is keyed bone by bone while the person edits in detail mode; ask them to switch to easy editing to pose it by parts"
    )]
    KeyedByBones { name: String },
    #[error("frame {frame}: \"{figure}\" has no morph \"{morph}\"; its morphs are {morphs}")]
    UnknownMorph {
        frame: u32,
        figure: String,
        morph: String,
        morphs: String,
    },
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
    #[error("\"{figure}\" has no piece \"{piece}\"; its pieces are {pieces}")]
    UnknownPiece {
        figure: String,
        piece: String,
        pieces: String,
    },
    #[error("cannot analyze the cloth")]
    Cloth(#[source] std::sync::Arc<rikka_physics_tailor::Error>),
    #[error("cannot render the frames")]
    Capture(#[source] StageError),
    #[error("the stage closed before it drew")]
    StageClosed,
    #[error("the stage did not draw in time; the window may be hidden or minimised")]
    RenderTimeout,
    #[error("cannot assemble the contact sheet")]
    ContactSheet(#[source] rikka_contact_sheet::Error),
    #[error("cannot assemble the contact sheet")]
    ContactSheetTask(#[source] tokio::task::JoinError),
    #[error("the scene is busy loading; try again when it settles")]
    Busy,
    #[error("the scene is untitled; give a path to save it to")]
    Untitled,
    #[error("the scene has unsaved changes; save it first, or pass `discard` to lose them")]
    Unsaved,
    #[error("cannot use the file")]
    Document(#[from] animator_document::Error),
    #[error("cannot make the look's files relative")]
    Look(#[from] animator_look::Error),
    #[error(transparent)]
    MotionExport(#[from] animator_motion_export::Error),
    #[error("the subject has no motion to export")]
    NothingToExport,
    #[error("there is no subject \"{name}\" with motion; the subjects are {subjects}")]
    UnknownSubject { name: String, subjects: String },
    #[error("\"{subject}\" cannot be exported as {format}: {reason}")]
    UnsupportedFormat {
        format: String,
        subject: String,
        reason: animator_motion_export::Reason,
    },
    #[error("the whole scene is written as glb, gltf or fbx; SaveScene keeps it as a scene file")]
    SceneAsMotion,
    #[error("there is no export format \"{format}\"")]
    UnknownFormat { format: String },
    #[error(transparent)]
    Sound(#[from] animator_sound::Error),
    #[error("there is no sound track {track}; the tracks are {tracks}")]
    UnknownTrack { track: String, tracks: String },
    #[error("there is no sound clip {clip}; read the arrangement for clip ids")]
    UnknownClip { clip: u32 },
    #[error("cannot read the sound {file}: {reason}")]
    UnreadableSound { file: String, reason: String },
}
