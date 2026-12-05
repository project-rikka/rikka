mod handlers;
mod job;
mod view;

use std::path::PathBuf;
use std::sync::Arc;

use rikka_app::prelude::*;
use windows_library::{Candidate, Kind};
use windows_pe::InstallerKind;
use windows_prefix::PrefixId;

use crate::load::Load;
use crate::protonfixes::Picker;

pub(crate) use view::view;

const KINDS: [Kind; 2] = [Kind::Game, Kind::Application];
const MODES: [Mode; 2] = [Mode::Install, Mode::Add];

#[derive(Clone, Debug, PartialEq)]
struct Picture {
    width: u32,
    height: u32,
    pixels: Arc<[u8]>,
}

impl Picture {
    fn source(&self) -> ImageSource {
        ImageSource::Rgba {
            width: self.width,
            height: self.height,
            pixels: Arc::clone(&self.pixels),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
struct Inspection {
    installer: InstallerKind,
    product: Option<String>,
    icon: Option<Picture>,
    inside: Option<(PrefixId, String)>,
    shortcut: Option<(PrefixId, Candidate)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Mode {
    Install,
    Add,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Destination {
    NewPrefix,
    Existing(PrefixId),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Step {
    CreatingPrefix,
    Preparing,
    Installing,
    Detecting,
    Saving,
}

#[derive(Debug, PartialEq)]
struct Choice {
    candidate: Candidate,
    chosen: bool,
    icon: Option<Picture>,
}

#[derive(Debug)]
enum Stage {
    Editing,
    Working {
        step: Step,
        cancel: CancelToken,
    },
    Choosing {
        prefix: PrefixId,
        choices: Vec<Choice>,
        exit: Option<i32>,
    },
}

#[derive(Debug)]
pub(crate) struct Adding {
    path: PathBuf,
    inspection: Load<Inspection>,
    name: TextDocument,
    kind: Kind,
    mode: Mode,
    destination: Destination,
    silent: bool,
    pub(crate) protonfixes: Picker,
    pub(crate) protonfixes_id: Option<String>,
    suggested: bool,
    stage: Stage,
    error: Option<String>,
}

struct Installed {
    prefix: PrefixId,
    choices: Vec<Choice>,
    exit: Option<i32>,
}

impl Adding {
    fn is_working(&self) -> bool {
        matches!(self.stage, Stage::Working { .. })
    }

    fn file_name(&self) -> String {
        self.path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default()
    }
}
