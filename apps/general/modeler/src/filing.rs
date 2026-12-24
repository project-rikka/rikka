use std::path::{Path, PathBuf};

use modeler_assistant::{ExportOrder, NewOrder, OpenOrder, Order, SaveOrder, Start};
use rikka_app::prelude::*;
use rikka_dialog::{Chooser, ChooserResponse, Filter};
use rikka_rk3d::{EXTENSION, ModelKind};
use rikka_ui::{DragAction, DragOffer};

use crate::modeler::{Modeler, Until, Wearing};

const EXPORTS: [&str; 6] = ["vrm", "glb", "fbx", "pmx", "stl", "unitypackage"];
const IMPORTS: [&str; 9] = [
    EXTENSION,
    "vrm",
    "glb",
    "gltf",
    "fbx",
    "pmx",
    "blend",
    "stl",
    "unitypackage",
];

/// What to do once the unsaved model is saved or let go.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Next {
    Open(PathBuf),
    New(Start),
    Close,
}

/// The question about unsaved changes that stands open.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Asking {
    pub(crate) next: Next,
    pub(crate) is_saving: bool,
}

fn patterns(filter: Filter, extensions: &[&str]) -> Filter {
    extensions.iter().fold(filter, |filter, extension| {
        filter.pattern(format!("*.{extension}"))
    })
}

fn is_own(path: &Path) -> bool {
    path.extension()
        .is_some_and(|extension| extension == EXTENSION)
}

impl Modeler {
    pub(crate) fn is_modified(&self) -> bool {
        self.shown.as_ref().is_some_and(|shown| shown.is_modified)
    }

    pub(crate) fn name(&self) -> String {
        self.document()
            .map(|document| document.info.name.clone())
            .unwrap_or_default()
    }

    fn ask(&self, chooser: Chooser, then: impl Fn(&mut Modeler, PathBuf) + Send + 'static) {
        let chooser = chooser.parent(window_identifier());
        let chooser = match &self.folder {
            Some(folder) => chooser.current_folder(folder),
            None => chooser,
        };
        spawn_blocking(
            move || chooser.run(),
            move |modeler: &mut Modeler, chosen: rikka_dialog::Result<ChooserResponse>| match chosen
            {
                Ok(ChooserResponse::Files(paths)) => {
                    if let Some(path) = paths.into_iter().next() {
                        modeler.folder = path.parent().map(PathBuf::from);
                        then(modeler, path);
                    }
                }
                Ok(ChooserResponse::Cancelled) => {
                    if let Some(asking) = &mut modeler.asking {
                        asking.is_saving = false;
                    }
                }
                Err(error) => {
                    let reason = error.to_string();
                    modeler.tell(tr!("modeler.refused", reason = reason.as_str()));
                }
            },
        );
    }

    /// Goes on to something that leaves the model, once its changes are safe.
    fn leave_for(&mut self, next: Next) {
        self.once(Until::Settled, move |modeler| match modeler.is_modified() {
            true => {
                modeler.asking = Some(Asking {
                    next,
                    is_saving: false,
                });
            }
            false => modeler.go_on(next),
        });
    }

    fn go_on(&mut self, next: Next) {
        self.asking = None;
        match next {
            Next::Open(path) => self.open(path),
            Next::New(body) => self.choose_new(body),
            Next::Close => request_window(WindowRequest::Close),
        }
    }

    pub(crate) fn answer(&mut self, answer: Unsaved) {
        let Some(asking) = &mut self.asking else {
            return;
        };
        let next = asking.next.clone();
        match answer {
            Unsaved::Cancel => self.asking = None,
            Unsaved::Discard => self.go_on(next),
            Unsaved::Save => {
                asking.is_saving = true;
                self.save_then(move |modeler| modeler.go_on(next.clone()));
            }
        }
    }

    pub(crate) fn ask_to_close(&mut self) {
        self.leave_for(Next::Close);
    }

    pub(crate) fn begin_new(&mut self, body: Start) {
        self.leave_for(Next::New(body));
    }

    fn choose_new(&mut self, body: Start) {
        let named = format!("{}.{EXTENSION}", tr!("modeler.new.name"));
        let chooser = Chooser::save(tr!("modeler.new.title").to_string()).current_name(named);
        self.ask(chooser, move |modeler, path| {
            let path = path.with_extension(EXTENSION);
            let name = path.file_stem().unwrap_or_default().to_string_lossy();
            let order = NewOrder {
                name: name.into_owned(),
                path: path.clone(),
                body,
                kind: match body {
                    Start::None => Some(ModelKind::Prop),
                    Start::Female | Start::Male => None,
                },
            };
            modeler.order(Order::New(order), |_, _| {});
        });
    }

    pub(crate) fn choose_file(&mut self) {
        let models = Filter::named(tr!("modeler.open.models").to_string());
        let chooser =
            Chooser::open(tr!("modeler.open.title").to_string()).filter(patterns(models, &IMPORTS));
        self.ask(chooser, |modeler, path| modeler.leave_for(Next::Open(path)));
    }

    pub(crate) fn open(&mut self, path: PathBuf) {
        let order = OpenOrder {
            path,
            outfit: None,
            discard: true,
        };
        self.order(Order::Open(order), |_, _| {});
    }

    pub(crate) fn dropped(offer: DragOffer, _: DragAction) {
        spawn_blocking(
            move || {
                let mut uris = offer.uris().into_iter();
                uris.find_map(|uri| rikka_open::uri_to_path(&uri))
            },
            |modeler: &mut Modeler, path: Option<PathBuf>| {
                if let Some(path) = path {
                    modeler.leave_for(Next::Open(path));
                }
            },
        );
    }

    fn write(&mut self, path: Option<PathBuf>, then: impl Fn(&mut Modeler) + Send + 'static) {
        let order = SaveOrder {
            path,
            anyway: false,
        };
        self.order(Order::Save(order), move |modeler, is_saved| {
            if is_saved {
                return then(modeler);
            }
            if let Some(asking) = &mut modeler.asking {
                asking.is_saving = false;
            }
        });
    }

    fn save_then(&mut self, then: impl Fn(&mut Modeler) + Send + Sync + Clone + 'static) {
        let path = self.shown.as_ref().and_then(|shown| shown.path.clone());
        match path.filter(|path| is_own(path)) {
            Some(_) => self.write(None, then),
            None => self.choose_save(then),
        }
    }

    fn choose_save(&mut self, then: impl Fn(&mut Modeler) + Send + Sync + Clone + 'static) {
        let named = format!("{}.{EXTENSION}", self.name());
        let chooser = Chooser::save(tr!("modeler.save.title").to_string()).current_name(named);
        self.ask(chooser, move |modeler, path| {
            modeler.write(Some(path.with_extension(EXTENSION)), then.clone());
        });
    }

    pub(crate) fn save(&mut self) {
        self.save_then(|_| {});
    }

    pub(crate) fn save_as(&mut self) {
        self.choose_save(|_| {});
    }

    pub(crate) fn export(&mut self) {
        let named = format!("{}.{}", self.name(), EXPORTS[0]);
        let models = Filter::named(tr!("modeler.open.models").to_string());
        let chooser = Chooser::save(tr!("modeler.export.title").to_string())
            .current_name(named)
            .filter(patterns(models, &EXPORTS));
        self.ask(chooser, |modeler, path| {
            let outfit = match &modeler.wearing {
                Wearing::Outfit(key) => Some(key.clone()),
                Wearing::Usual | Wearing::Body => None,
            };
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            let told = tr!("modeler.export.done", name = &*name);
            let order = ExportOrder { path, outfit };
            modeler.order(Order::Export(order), move |modeler, is_written| {
                if is_written {
                    modeler.tell(told);
                }
            });
        });
    }
}
