use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::Arc;

use glam::Vec2;
use modeler_session::{Ground, Modal, Operation, Reach, Session};
use modeler_view::{Mode, Staged, Subject};
use modeler_workshop::{Author, Base, Line, Made, Shown, VersionId, Workshop};
use rikka_app::Sender;
use rikka_app::prelude::*;
use rikka_assist::{Documents, ToolRegistration};
use rikka_renderer_3d::ViewportConfig;
use rikka_rk3d::{Document, Key as Name, ModelId, PartRef};
use rikka_sync::Mutex;
use rikka_viewport::Viewport3d;

use crate::assistant;
use crate::filing::Asking;
use crate::painting::{PaintDesk, Painting};
use crate::panel::Panel;
use crate::scene::{Drawn, Scene, SharedScene};
use crate::tool::Tool;
use crate::uv::UvDesk;
use crate::workspace::Workspace;

const HISTORY: &str = "modeler/history";
const STAGING: &str = "modeler.staging";

/// What the person wants to see worn.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) enum Wearing {
    #[default]
    Usual,
    Body,
    Outfit(Name),
}

pub(crate) const MODES: [Mode; 5] = [
    Mode::Shaded,
    Mode::Clay,
    Mode::Wire,
    Mode::Parts,
    Mode::Checker,
];

/// A movement under way. One begun with a press ends with its release, one begun with a key
/// with the next press.
#[derive(Clone, Debug)]
pub(crate) struct Moving {
    pub(crate) modal: Modal,
    pub(crate) is_held: bool,
    /// The operation is running on the session already.
    pub(crate) has_run: bool,
    /// The pointer moved on since the operation ran.
    pub(crate) is_due: bool,
}

/// An operation that takes a while. Whoever finishes it finds the mesh by its mark.
#[derive(Clone, Debug)]
pub(crate) struct Running {
    pub(crate) name: Label,
    pub(crate) mark: Arc<()>,
}

/// The mesh of a part under the person's hands.
#[derive(Clone, Debug)]
pub(crate) struct Editing {
    pub(crate) session: Session,
    /// The versions the mesh comes from and goes into.
    pub(crate) line: Line,
    /// The version before the last operation, and the one that operation made.
    pub(crate) last: Option<(Arc<Document>, Option<VersionId>)>,
    pub(crate) moving: Option<Moving>,
    /// Where the pointer is or was last.
    pub(crate) ground: Ground,
    pub(crate) marquee: Option<(Vec2, Vec2)>,
    pub(crate) pointer: Vec2,
    pub(crate) size: Vec2,
    /// Other values for the last operation, given before the answer to it came.
    pub(crate) wanted: Option<Operation>,
    /// An operation that runs beside the window.
    pub(crate) running: Option<Running>,
}

/// What has to be over before something else may begin.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Until {
    /// The model holds every stroke.
    Painted,
    /// The model holds every stroke and every other change.
    Settled,
}

type Then = Box<dyn FnOnce(&mut Modeler)>;

/// How the person likes movements to go.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Habits {
    pub(crate) is_through: bool,
    pub(crate) is_mirrored: bool,
    pub(crate) reach: Option<Reach>,
    /// A press on the UV map picks a whole island.
    pub(crate) takes_islands: bool,
}

#[derive(State)]
pub(crate) struct Modeler {
    seat: Option<ToolRegistration>,
    pub(crate) workshop: Option<Workshop>,
    pub(crate) sender: Sender<Modeler>,
    pub(crate) shown: Option<Shown>,
    pub(crate) refused: Option<String>,
    pub(crate) notice: Option<Label>,
    pub(crate) mode: usize,
    pub(crate) wearing: Wearing,
    pub(crate) pose: Option<Name>,
    pub(crate) scene: SharedScene,
    pub(crate) viewport: Viewport3d,
    pub(crate) chosen: Option<PartRef>,
    pub(crate) editing: Option<Editing>,
    pub(crate) habits: Habits,
    pub(crate) workspace: Workspace,
    pub(crate) uv: UvDesk,
    pub(crate) paint: PaintDesk,
    pub(crate) tool: Tool,
    pub(crate) panel: Panel,
    pub(crate) asking: Option<Asking>,
    pub(crate) folder: Option<PathBuf>,
    framed: Option<ModelId>,
    /// Changes handed in that no answer came for yet.
    unanswered: u32,
    /// What waits for strokes and changes to be over, in the order it came.
    later: VecDeque<(Until, Then)>,
}

impl std::fmt::Debug for Modeler {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Modeler")
            .field("shown", &self.shown.is_some())
            .field("editing", &self.editing.is_some())
            .finish_non_exhaustive()
    }
}

fn workshop(sender: Sender<Modeler>) -> Result<Workshop, String> {
    let paths = rikka_dirs::Paths::resolve().map_err(|error| error.to_string())?;
    let watch = move |shown| {
        let _ = sender.send(move |modeler: &mut Modeler| modeler.show(shown));
    };
    Workshop::open(paths.data_dir().join(HISTORY), watch).map_err(|error| error.to_string())
}

impl Modeler {
    pub(crate) fn new(sender: Sender<Modeler>, path: Option<PathBuf>) -> Modeler {
        let scene: SharedScene = Arc::new(Mutex::new(Scene::default()));
        let viewport = Viewport3d::with_config(ViewportConfig::default().identity(false));
        viewport.set_scene(Drawn::new(Arc::clone(&scene)));
        let (workshop, refused) = match workshop(sender.clone()) {
            Ok(workshop) => (Some(workshop), None),
            Err(reason) => (None, Some(reason)),
        };
        let seat = workshop
            .clone()
            .and_then(|workshop| assistant::seat(sender.clone(), workshop));
        let mut modeler = Modeler {
            seat,
            workshop,
            sender,
            shown: None,
            refused,
            notice: None,
            mode: 0,
            wearing: Wearing::default(),
            pose: None,
            scene,
            viewport,
            chosen: None,
            editing: None,
            habits: Habits::default(),
            workspace: Workspace::default(),
            uv: UvDesk::default(),
            paint: PaintDesk::default(),
            tool: Tool::default(),
            panel: Panel::default(),
            asking: None,
            folder: None,
            framed: None,
            unanswered: 0,
            later: VecDeque::new(),
        };
        if let Some(path) = path {
            modeler.open(path);
        }
        modeler
    }

    fn is_reached(&self, until: Until) -> bool {
        let painting = self.paint.painting.as_ref();
        painting.is_none_or(Painting::is_settled)
            && (until == Until::Painted || self.unanswered == 0)
    }

    /// Does something as soon as strokes and changes under way are over.
    pub(crate) fn once(&mut self, until: Until, then: impl FnOnce(&mut Modeler) + 'static) {
        self.later.push_back((until, Box::new(then)));
        self.resume();
    }

    /// Does what waited for something that may be over now.
    pub(crate) fn resume(&mut self) {
        while let Some((until, _)) = self.later.front()
            && self.is_reached(*until)
            && let Some((_, then)) = self.later.pop_front()
        {
            then(self);
        }
    }

    pub(crate) fn focused(&mut self) {
        if let Some(seat) = &self.seat {
            seat.mark_active();
        }
        skip_view();
    }

    pub(crate) fn documents(&self) -> Documents {
        Documents::of(
            self.shown
                .iter()
                .map(|shown| (shown.path.clone(), shown.is_modified)),
        )
    }

    pub(crate) fn document(&self) -> Option<&Arc<Document>> {
        self.shown.as_ref().map(|shown| &shown.document)
    }

    pub(crate) fn tell(&mut self, notice: Label) {
        self.notice = Some(notice);
    }

    pub(crate) fn dismiss_notice(&mut self) {
        self.notice = None;
    }

    /// Hands a change to the workshop. `done` hears what it made.
    pub(crate) fn change(
        &mut self,
        name: &Label,
        base: impl Into<Base>,
        amends: Option<VersionId>,
        make: impl FnOnce(&Document) -> Result<Document, String> + Send + 'static,
        done: impl FnOnce(&mut Modeler, Result<Made, String>) + Send + 'static,
    ) {
        let sender = self.sender.clone();
        let answer = move |answer| {
            let _ = sender.send(move |modeler: &mut Modeler| {
                modeler.unanswered -= 1;
                done(modeler, answer);
                modeler.resume();
            });
        };
        if let Some(workshop) = &self.workshop {
            self.unanswered += 1;
            workshop.change(name.to_string(), base, amends, make, answer);
        }
    }

    /// Runs one step the agent has too, as the person, on the document as it is shown now.
    pub(crate) fn step(&mut self, name: &Label, step: &'static str, fields: serde_json::Value) {
        self.step_then(name, step, fields, |_, _| {});
    }

    /// The same, and `done` hears whether it worked out.
    pub(crate) fn step_then(
        &mut self,
        name: &Label,
        step: &'static str,
        fields: serde_json::Value,
        done: impl FnOnce(&mut Modeler, bool) + Send + 'static,
    ) {
        let Some(base) = self.document().cloned() else {
            return;
        };
        let make = move |document: &Document| {
            let serde_json::Value::Object(fields) = fields else {
                return Err("a step needs fields".to_owned());
            };
            let steps = [modeler_edit::Step::read(step, fields)?];
            modeler_edit::apply(document, &steps, &modeler_edit::Supplies::default())
                .map(|applied| applied.document)
                .map_err(|refusal| refusal.reason)
        };
        self.change(name, base, None, make, |modeler, made| {
            if let Err(reason) = &made {
                modeler.tell(tr!("modeler.refused", reason = reason.as_str()));
            }
            done(modeler, made.is_ok());
        });
    }

    /// Hands an order in as the person, once the model holds every stroke. Only refusals are told.
    pub(crate) fn order(
        &mut self,
        order: modeler_assistant::Order,
        done: impl FnOnce(&mut Modeler, bool) + Send + 'static,
    ) {
        self.once(Until::Painted, move |modeler| {
            let Some(workshop) = &modeler.workshop else {
                return;
            };
            let sender = modeler.sender.clone();
            workshop.order(Author::Person, order, move |reply| {
                let _ = sender.send(move |modeler: &mut Modeler| {
                    if let Err(reason) = &reply {
                        modeler.tell(tr!("modeler.refused", reason = reason.as_str()));
                    }
                    done(modeler, reply.is_ok());
                });
            });
        });
    }

    fn show(&mut self, shown: Shown) {
        let document = &shown.document;
        if let Wearing::Outfit(key) = &self.wearing
            && !document.outfits.contains_key(key)
        {
            self.wearing = Wearing::Usual;
        }
        let is_gone = |key: &Name| !document.poses.contains_key(key);
        if self.pose.as_ref().is_some_and(is_gone) {
            self.pose = None;
        }
        if self
            .chosen
            .as_ref()
            .is_some_and(|place| document.part(place).is_none())
        {
            self.chosen = None;
        }
        if let Some(seat) = &self.seat {
            seat.set_title(document.info.name.as_str());
        }
        let is_same = self
            .document()
            .is_some_and(|before| Arc::ptr_eq(before, document));
        self.shown = Some(shown);
        if !is_same {
            self.follow_document();
            self.dress();
            self.follow_painting();
            if !self.awaits_strokes() {
                self.stage();
            }
        }
        self.resume();
    }

    pub(crate) fn stage(&mut self) {
        let Some(shown) = &self.shown else {
            return;
        };
        let mut subject = Subject::new(Arc::clone(&shown.document));
        match &self.wearing {
            Wearing::Usual => {}
            Wearing::Body => subject.outfit = None,
            Wearing::Outfit(key) => subject.outfit = Some(key.clone()),
        }
        match (&self.editing, &self.paint.painting) {
            (Some(editing), _) => {
                subject.without.insert(editing.session.place().clone());
            }
            (None, Some(painting)) if painting.surface.is_some() => {
                let painted = shown.document.parts_showing(&painting.material);
                subject.without.extend(painted.map(|(place, _)| place));
            }
            _ => subject.pose.clone_from(&self.pose),
        }
        subject.mode = MODES[self.mode].clone();
        spawn_blocking_keyed(
            STAGING,
            move || (subject.document.info.id, Staged::new(&subject)),
            |modeler: &mut Modeler, (id, staged)| modeler.staged(id, staged),
        );
    }

    fn staged(&mut self, id: ModelId, staged: Result<Staged, String>) {
        match staged {
            Ok(staged) => {
                let is_new = self.framed.replace(id) != Some(id);
                self.refused = None;
                self.scene.lock().want(staged, is_new);
            }
            Err(reason) => self.refused = Some(reason),
        }
    }

    pub(crate) fn choose_mode(&mut self, mode: usize) {
        self.mode = mode.min(MODES.len() - 1);
        self.stage();
    }

    pub(crate) fn wear(&mut self, wearing: Wearing) {
        self.wearing = wearing;
        self.stage();
    }

    pub(crate) fn strike(&mut self, pose: Option<Name>) {
        self.pose = pose;
        self.stage();
    }

    pub(crate) fn recenter(&mut self) {
        match self.ground() {
            Ground::Model => self.scene.lock().recenter(),
            Ground::Layout => self.uv.sheet.lock().recenter(),
        }
        request_frame();
    }
}
