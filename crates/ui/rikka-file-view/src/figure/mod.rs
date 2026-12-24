mod grip;
mod load;
mod orbit;
mod scene;

use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use rikka_dialog::{Chooser, ChooserResponse};
use rikka_model::rk3d::BODY;
use rikka_model::{Error, Member, Model, ModelFile};
use rikka_renderer_3d::ViewportConfig;
use rikka_sync::{Mutex, MutexGuard};
use rikka_types::{CancelToken, WindowIdentifier, saturating_seconds};
use rikka_ui::{
    Align, Element, Label, MaterialSymbol, Observers, Space, Styled, View, motion, palette, spawn,
    spawn_blocking, tr, window_identifier,
};
use rikka_viewport::{Viewport3d, viewport};
use rikka_widgets::{ControlSize, button, column, combo, container, row, spinner, status_page};

use crate::figure::grip::Grip;
use crate::figure::load::{Loaded, Purpose, Shown};
use crate::figure::scene::{Refusal, Scene};
use crate::player::{Player, Ticker};
use crate::readout::{readout, tool};
use crate::view::FileView;
use crate::wording;

const TICK: Duration = Duration::from_millis(120);
const PICKER_WIDTH: f32 = 170.0;

#[derive(Debug)]
pub(crate) struct Figure {
    file: ModelFile,
    motion: Motion,
    cast: Option<ModelFile>,
    request: u64,
    state: State,
    deck: Deck,
    viewport: Viewport3d,
    cancel: CancelToken,
    ticker: Ticker,
}

#[derive(Clone, Debug)]
struct Deck {
    scene: scene::Shared,
    seen: Arc<Observers>,
}

#[derive(Debug)]
enum Motion {
    None,
    Pending,
    Loaded(Arc<Model>),
}

impl Motion {
    fn awaited(motion: bool) -> Self {
        match motion {
            true => Self::Pending,
            false => Self::None,
        }
    }

    fn loaded(&self) -> Option<&Arc<Model>> {
        match self {
            Self::Loaded(motion) => Some(motion),
            Self::None | Self::Pending => None,
        }
    }
}

#[derive(Debug)]
enum State {
    Reading,
    Waiting(Label),
    Ready(ModelInfo),
    Failed(Label),
}

#[derive(Debug)]
struct ModelInfo {
    summary: Label,
    outfits: Vec<Outfit>,
    worn: Option<usize>,
    animations: Vec<Label>,
    chosen: Option<usize>,
    note: Option<Label>,
    trouble: Option<Label>,
}

#[derive(Debug)]
struct Outfit {
    member: Member,
    label: Label,
}

impl Outfit {
    fn new(member: Member) -> Self {
        Self {
            label: match member.name == BODY {
                true => tr!("file-view.figure.body_only"),
                false => Label::from(member.label.as_str()),
            },
            member,
        }
    }
}

impl Figure {
    pub(crate) fn open(path: &Path, motion: bool) -> Self {
        let scene: scene::Shared = Arc::new(Mutex::new(Scene::new()));
        let viewport = Viewport3d::with_config(ViewportConfig::default().identity(false));
        viewport.set_scene(scene::Drawn(Arc::clone(&scene)));

        Self {
            file: ModelFile::new(path),
            motion: Motion::awaited(motion),
            cast: None,
            request: 0,
            state: State::Reading,
            deck: Deck {
                scene,
                seen: Arc::new(Observers::new()),
            },
            viewport,
            cancel: CancelToken::new(),
            ticker: Ticker::new(TICK),
        }
    }

    pub(crate) fn start(&mut self) {
        self.read(self.file.clone(), Vec::new());
    }

    pub(crate) fn reload(&mut self, path: &Path, motion: bool) {
        self.file = ModelFile::from_parts(path, self.file.member().filter(|_| !motion));
        self.motion = Motion::awaited(motion);
        self.cast = self.cast.take().filter(|_| motion);
        if motion && self.cast.is_none() {
            self.state = State::Reading;
        }
        self.start();
    }

    pub(crate) fn player(&self) -> Option<Rc<dyn Player>> {
        self.is_animated()
            .then(|| Rc::new(self.deck.clone()) as Rc<dyn Player>)
    }

    fn is_animated(&self) -> bool {
        matches!(&self.state, State::Ready(info) if !info.animations.is_empty())
    }

    fn scene(&self) -> MutexGuard<'_, Scene> {
        self.deck.scene.lock()
    }

    pub(crate) fn stage(&self) -> Element {
        match &self.state {
            State::Reading => motion::swap("reading", container(spinner()).center().grow(1.0)),
            State::Waiting(summary) => motion::swap("waiting", waiting(summary)),
            State::Ready(_) => motion::swap("ready", self.ready_stage()),
            State::Failed(reason) => motion::swap(
                "failed",
                status_page(MaterialSymbol::ERROR, reason.clone()).grow(1.0),
            ),
        }
    }

    pub(crate) fn detail(&self) -> Option<Element> {
        let palette = palette();
        let State::Ready(info) = &self.state else {
            return None;
        };

        let error = info.trouble.clone().or_else(|| info.note.clone());
        Some(
            row! {
                error.map(|error| motion::roll(error.to_string(), readout(error, palette.danger)));
                readout(info.summary.clone(), palette.text_muted);
                if info.outfits.len() > 1 {
                    motion::advance("outfits", wardrobe(info));
                }
                if info.animations.len() > 1 {
                    motion::advance("picker", picker(info));
                }
                tool(
                    MaterialSymbol::FIT_SCREEN,
                    |view: &mut FileView| {
                        view.on_figure(|figure| {
                            figure.scene().recenter();
                            false
                        });
                    },
                    true,
                );
            }
            .gap(Space::TIGHT)
            .align_items(Align::Center)
            .build(),
        )
    }

    fn ready_stage(&self) -> Element {
        column! {
            container(viewport(&self.viewport).fill())
                .background(palette().background)
                .grow(1.0);
            Element::new(Grip::new(&self.deck.scene))
                .position(0.0, 0.0)
                .fill();
        }
        .grow(1.0)
        .build()
    }

    fn read(&mut self, file: ModelFile, known: Vec<Member>) {
        self.cancel.cancel();
        self.cancel = CancelToken::new();
        self.request += 1;

        let request = self.request;
        let purpose = match &self.motion {
            Motion::Pending => Purpose::Motion,
            Motion::None => Purpose::Figure(None),
            Motion::Loaded(motion) => Purpose::Figure(Some(Arc::clone(motion))),
        };
        let cancel = self.cancel.clone();
        let scene = Arc::clone(&self.deck.scene);
        spawn_blocking(
            move || load::read(&file, known, purpose, &scene, cancel),
            move |view: &mut FileView, read: Result<Loaded, Error>| {
                view.on_figure(|figure| figure.loaded(request, read));
            },
        );
    }

    fn loaded(&mut self, request: u64, read: Result<Loaded, Error>) -> bool {
        if request != self.request {
            return false;
        }
        match read {
            Ok(Loaded::Motion(motion)) => {
                let summary = wording::motion(&motion);
                self.motion = Motion::Loaded(motion);
                match self.cast.clone() {
                    Some(model) => self.read(model, Vec::new()),
                    None => self.state = State::Waiting(summary),
                }
            }
            Ok(Loaded::Figure(shown)) => self.show(shown),
            Err(error) => {
                let reason =
                    wording::model_refusal(&error).unwrap_or_else(|| wording::unreadable(&error));
                match &mut self.state {
                    State::Ready(info) => info.note = Some(reason),
                    state => *state = State::Failed(reason),
                }
            }
        }
        true
    }

    fn show(&mut self, shown: Shown) {
        let Shown {
            prepared,
            members,
            member,
        } = shown;
        let model = prepared.model();
        let animations: Vec<Label> = model
            .animations
            .iter()
            .map(|animation| Label::from(animation.name.as_str()))
            .collect();
        let first = match self.motion.loaded().is_some() {
            true => animations.len().checked_sub(1),
            false => (!animations.is_empty()).then_some(0),
        };
        let kept = match &self.state {
            State::Ready(before) => Some(before.chosen.filter(|at| *at < animations.len())),
            State::Reading | State::Waiting(_) | State::Failed(_) => None,
        };
        let chosen = kept.flatten().or(first);
        let info = ModelInfo {
            summary: wording::figure(model),
            note: self.unmoved(model),
            outfits: members.into_iter().map(Outfit::new).collect(),
            worn: member,
            animations,
            chosen,
            trouble: None,
        };

        let mut scene = self.scene();
        let uploaded = match kept {
            Some(_) => scene.replace(prepared, chosen),
            None => {
                let uploaded = scene.show(prepared);
                if let Some(at) = chosen {
                    scene.play(at);
                }
                uploaded
            }
        };
        drop(scene);

        self.state = State::Ready(info);
        self.follow();
        let request = self.request;
        spawn(
            async move {
                let _ = uploaded.await;
            },
            move |view: &mut FileView, ()| {
                view.on_figure(|figure| figure.uploaded(request));
            },
        );
    }

    fn uploaded(&mut self, request: u64) -> bool {
        if request != self.request {
            return false;
        }
        self.deck.seen.changed();
        let failure = {
            let scene = self.scene();
            scene
                .error()
                .filter(|_| scene.is_empty())
                .map(|refusal| match refusal {
                    Refusal::NoThreeD => tr!("file-view.figure.no-3d"),
                    Refusal::Upload(error) => wording::unreadable(error),
                })
        };
        match failure {
            Some(reason) => {
                self.state = State::Failed(reason);
                true
            }
            None => self.note_trouble(),
        }
    }

    fn note_trouble(&mut self) -> bool {
        let trouble = self.scene().error().map(|refusal| match refusal {
            Refusal::NoThreeD => tr!("file-view.figure.no-3d"),
            Refusal::Upload(error) => Label::from(error.to_string()),
        });
        let State::Ready(info) = &mut self.state else {
            return false;
        };
        let changed = info.trouble != trouble;
        info.trouble = trouble;
        changed
    }

    fn unmoved(&self, model: &Model) -> Option<Label> {
        self.motion.loaded()?;
        let bound = model.animations.last()?;
        bound
            .channels
            .is_empty()
            .then(|| tr!("file-view.figure.unmoved"))
    }

    fn wear(&mut self, worn: usize) -> bool {
        let State::Ready(info) = &mut self.state else {
            return false;
        };
        let Some(outfit) = info.outfits.get(worn) else {
            return false;
        };
        info.worn = Some(worn);
        let shown = self.cast.as_mut().unwrap_or(&mut self.file);
        *shown = shown.clone().with_member(&outfit.member.name);
        let file = shown.clone();
        let members = info.outfits.iter().map(|outfit| outfit.member.clone());
        let members = members.collect();
        self.read(file, members);
        true
    }

    fn choose(&mut self, chosen: usize) -> bool {
        let State::Ready(info) = &mut self.state else {
            return false;
        };
        if chosen >= info.animations.len() {
            return false;
        }
        info.chosen = Some(chosen);
        self.scene().play(chosen);
        self.deck.seen.changed();
        self.follow();
        true
    }

    fn pick(&self) {
        let title = tr!("file-view.figure.chooser").to_string();
        let accept = tr!("file-view.figure.accept").to_string();
        let folder = self.file.path().parent().map(Path::to_path_buf);
        let parent = window_identifier();
        spawn_blocking(
            move || ask(title, accept, folder, parent),
            |view: &mut FileView, picked| {
                view.on_figure(|figure| figure.picked(picked));
            },
        );
    }

    fn picked(&mut self, picked: rikka_dialog::Result<Option<PathBuf>>) -> bool {
        match picked {
            Ok(Some(path)) => {
                self.state = State::Reading;
                let model = ModelFile::new(path);
                self.cast = Some(model.clone());
                self.read(model, Vec::new());
            }
            Ok(None) => return false,
            Err(error) => self.state = State::Failed(Label::from(error.to_string())),
        }
        true
    }

    pub(crate) fn follow(&mut self) {
        if self.deck.is_playing() {
            self.ticker.start();
        }
    }

    pub(crate) fn tick(&mut self) -> bool {
        if !self.deck.is_playing() {
            self.ticker.stop();
        }
        self.deck.seen.changed();
        self.note_trouble()
    }
}

impl Player for Deck {
    fn volume(&self) -> Option<f32> {
        None
    }

    fn set_volume(&self, _volume: f32) {}

    fn is_playing(&self) -> bool {
        self.seen.read();
        self.scene.lock().is_playing()
    }

    fn position(&self) -> Duration {
        self.seen.read();
        saturating_seconds(self.scene.lock().time())
    }

    fn duration(&self) -> Option<Duration> {
        self.seen.read();
        self.scene.lock().duration().map(saturating_seconds)
    }

    fn is_dead(&self) -> bool {
        self.duration().is_none()
    }

    fn play_pause(&self) {
        let mut scene = self.scene.lock();
        let playing = !scene.is_playing();
        scene.set_playing(playing);
        drop(scene);
        self.seen.changed();
    }

    fn seek(&self, position: Duration) {
        self.scene.lock().seek(position.as_secs_f32());
        self.seen.changed();
    }
}

impl Drop for Figure {
    fn drop(&mut self) {
        self.cancel.cancel();
    }
}

fn waiting(summary: &Label) -> impl View {
    status_page(MaterialSymbol::ANIMATION, summary.clone())
        .action(
            button(tr!("file-view.figure.choose")).on_press(|view: &mut FileView| {
                view.on_figure(|figure| {
                    figure.pick();
                    false
                });
            }),
        )
        .grow(1.0)
}

fn wardrobe(info: &ModelInfo) -> impl View {
    combo(info.worn)
        .options(info.outfits.iter().map(|outfit| outfit.label.clone()))
        .placeholder(tr!("file-view.figure.outfit"))
        .on_select(|view: &mut FileView, worn| {
            view.on_figure(|figure| figure.wear(worn));
        })
        .control_size(ControlSize::Small)
        .width(PICKER_WIDTH)
}

fn picker(info: &ModelInfo) -> impl View {
    combo(info.chosen)
        .options(info.animations.iter().cloned())
        .placeholder(tr!("file-view.figure.animation"))
        .on_select(|view: &mut FileView, chosen| {
            view.on_figure(|figure| figure.choose(chosen));
        })
        .control_size(ControlSize::Small)
        .width(PICKER_WIDTH)
}

fn ask(
    title: String,
    accept: String,
    folder: Option<PathBuf>,
    parent: Option<WindowIdentifier>,
) -> rikka_dialog::Result<Option<PathBuf>> {
    let mut chooser = Chooser::open(title).accept_label(accept).parent(parent);
    if let Some(folder) = folder {
        chooser = chooser.current_folder(folder);
    }
    match chooser.run()? {
        ChooserResponse::Files(picked) => Ok(picked.into_iter().next()),
        ChooserResponse::Cancelled => Ok(None),
    }
}
