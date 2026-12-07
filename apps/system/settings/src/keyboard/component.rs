use rikka_app::prelude::*;
use rikka_ime::{DEFAULT_LAYOUT, Engine, Fcitx, InputSource};
use rikka_input::Layouts;
use rikka_nix::input::Addon;
use rikka_settings::seam::Announcement;
use rikka_settings::session::ime;

use crate::domain::{Domain, DomainPage};
use crate::keyboard::addons::{self, Install, Installed};
use crate::keyboard::catalogue::Offer;
use crate::keyboard::pane::Pane;
use crate::keyboard::shortcuts::{MediaKeySteps, Shortcuts};
use crate::keyboard::startup;
use crate::page::Page;
use crate::pending::Pending;
use crate::session::Session;
use crate::settings::Settings;
use crate::spot_reveal::SpotReveal;

#[derive(Clone, Debug)]
pub(crate) enum SourceEdit {
    Choose(Offer),
    Remove(InputSource),
    Shift {
        source: InputSource,
        step: isize,
    },
    Variant {
        source: InputSource,
        variant: Option<String>,
    },
    Install(InputSource),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Availability {
    Ready,
    Installing,
    Loading,
    Missing(Option<&'static Addon>),
}

#[derive(State)]
pub(crate) struct Keyboard {
    pane: Pane,
    domain: Domain,
    layouts: Layouts,
    unreadable: Option<String>,
    engines: Vec<Engine>,
    ime_unavailable: Option<String>,
    error: Option<String>,
    following: bool,
    adding: Option<TextDocument>,
    shortcuts: Shortcuts,
    steps: MediaKeySteps,
    reveal: SpotReveal<()>,
}

impl Page for Keyboard {
    fn opened(&mut self, _: &Pending, session: &Session) {
        self.domain.open::<Self>(session);
        self.shortcuts.watch(session);
        self.steps.watch(session);
        if !self.following
            && let Ok(changes) = Fcitx::changes()
        {
            self.following = true;
            stream(changes, |(): ()| read_engines());
        }
        read_engines();
        follow_startup_later();
        if self.layouts.all().is_empty() && self.unreadable.is_none() {
            spawn_blocking(
                || Layouts::load().map_err(|error| error.to_string()),
                |keyboard: &mut Keyboard, loaded: Result<Layouts, String>| match loaded {
                    Ok(layouts) => keyboard.layouts = layouts,
                    Err(reason) => keyboard.unreadable = Some(reason),
                },
            );
        }
    }

    fn closed(&mut self) {
        self.reveal.clear();
    }
}

impl DomainPage for Keyboard {
    fn domain(&self) -> &Domain {
        &self.domain
    }

    fn domain_mut(&mut self) -> &mut Domain {
        &mut self.domain
    }

    fn announced(&mut self, announcement: Announcement) {
        if !self.domain.follow(announcement) {
            return skip_view();
        }
        follow_startup_later();
    }
}

impl Keyboard {
    pub(crate) fn new() -> Self {
        Self {
            pane: Pane::default(),
            domain: Domain::new(ime::DOMAIN),
            layouts: Layouts::default(),
            unreadable: None,
            engines: Vec::new(),
            ime_unavailable: None,
            error: None,
            following: false,
            adding: None,
            shortcuts: Shortcuts::new(),
            steps: MediaKeySteps::new(),
            reveal: SpotReveal::new(),
        }
    }

    pub(crate) fn reveal_sources(&mut self) {
        self.pane = Pane::Input;
        self.adding = None;
        self.reveal.request(());
        self.reveal.settle();
    }

    pub(crate) fn sources_section(&self, section: Container) -> Element {
        self.reveal.section((), section)
    }

    pub(crate) fn pane(&self) -> Pane {
        self.pane
    }

    pub(crate) fn shortcuts(&self) -> &Shortcuts {
        &self.shortcuts
    }

    pub(crate) fn steps(&self) -> &MediaKeySteps {
        &self.steps
    }

    pub(crate) fn sources(&self) -> Vec<InputSource> {
        self.wanted()
            .unwrap_or_else(|| vec![InputSource::layout(DEFAULT_LAYOUT)])
    }

    fn wanted(&self) -> Option<Vec<InputSource>> {
        self.domain
            .get::<Vec<InputSource>>(ime::SOURCES)
            .filter(|sources| !sources.is_empty())
    }

    pub(crate) fn layouts(&self) -> &Layouts {
        &self.layouts
    }

    pub(crate) fn adding(&self) -> Option<&TextDocument> {
        self.adding.as_ref()
    }

    pub(crate) fn query(&self) -> String {
        self.adding
            .as_ref()
            .map(TextDocument::text)
            .unwrap_or_default()
    }

    pub(crate) fn engines(&self) -> &[Engine] {
        &self.engines
    }

    pub(crate) fn engine(&self, id: &str) -> Option<&Engine> {
        self.engines.iter().find(|engine| engine.id == id)
    }

    pub(crate) fn availability(&self, source: &InputSource, installed: &Installed) -> Availability {
        if self.ime_unavailable.is_some() || source.is_available(&self.engines) {
            return Availability::Ready;
        }
        let addon = Addon::providing(&source.engine).filter(|_| installed.is_managed());
        let Some(addon) = addon else {
            return Availability::Missing(None);
        };
        match installed.install(addon) {
            Install::Saved => Availability::Loading,
            Install::Staged => Availability::Installing,
            Install::Absent => Availability::Missing(Some(addon)),
        }
    }

    pub(crate) fn describe(&self, source: &InputSource) -> String {
        let layout = self
            .layouts
            .describe(&source.layout, &source.variant)
            .unwrap_or_else(|| source.layout.clone());
        if source.is_plain() {
            return layout;
        }
        let method = self
            .engine(&source.engine)
            .map(|engine| engine.name.as_str())
            .or_else(|| {
                Addon::providing(&source.engine)
                    .and_then(|addon| addon.method.as_ref())
                    .map(|method| method.name)
            })
            .unwrap_or(source.engine.as_str());
        format!("{method} — {layout}")
    }

    pub(crate) fn is_configurable(&self, source: &InputSource) -> bool {
        self.engine(&source.engine)
            .is_some_and(|engine| engine.configurable)
    }

    pub(crate) fn unreadable(&self) -> Option<&str> {
        self.unreadable.as_deref()
    }

    pub(crate) fn ime_unavailable(&self) -> Option<&str> {
        self.ime_unavailable.as_deref()
    }

    pub(crate) fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    pub(crate) fn show(&mut self, pane: Pane) {
        self.pane = pane;
    }

    pub(crate) fn open_adding(&mut self) {
        motion::reshape();
        self.adding = Some(TextDocument::default());
    }

    pub(crate) fn close_adding(&mut self) {
        motion::reshape();
        self.adding = None;
    }

    pub(crate) fn edit(&mut self, edit: SourceEdit, pending: &mut Pending) {
        motion::reshape();
        let Some(mut sources) = self.wanted() else {
            return;
        };
        let at = |sources: &[InputSource], source: &InputSource| {
            sources.iter().position(|listed| listed == source)
        };
        match edit {
            SourceEdit::Choose(offer) => {
                let added = match offer {
                    Offer::Layout(name) => InputSource::layout(name),
                    Offer::Engine(id) => composing(&sources, id),
                    Offer::Addon(addon) => {
                        let Some(method) = &addon.method else {
                            return;
                        };
                        addons::include(pending, addon);
                        composing(&sources, method.id.to_owned())
                    }
                    Offer::Collection(addon) => {
                        match Installed::read(pending).install(addon) {
                            Install::Staged => addons::exclude(pending, addon),
                            Install::Absent | Install::Saved => addons::include(pending, addon),
                        }
                        return;
                    }
                    Offer::Heading(_) => return,
                };
                self.adding = None;
                if sources.contains(&added) {
                    return;
                }
                sources.push(added);
            }
            SourceEdit::Remove(source) => {
                let Some(index) = at(&sources, &source).filter(|_| sources.len() > 1) else {
                    return;
                };
                let removed = sources.remove(index);
                addons::release(pending, &removed, &sources);
            }
            SourceEdit::Shift { source, step } => {
                let Some((index, to)) = at(&sources, &source).and_then(|index| {
                    index
                        .checked_add_signed(step)
                        .filter(|to| *to < sources.len())
                        .map(|to| (index, to))
                }) else {
                    return;
                };
                sources.swap(index, to);
            }
            SourceEdit::Variant { source, variant } => {
                let Some(index) = at(&sources, &source) else {
                    return;
                };
                sources[index].variant = variant.unwrap_or_default();
            }
            SourceEdit::Install(source) => {
                let installed = Installed::read(pending);
                if let Availability::Missing(Some(addon)) = self.availability(&source, &installed) {
                    addons::include(pending, addon);
                }
                return;
            }
        }
        self.domain.set(ime::SOURCES, &sources);
        if self.domain.error().is_none() {
            startup::follow(&sources, pending);
        }
    }

    pub(crate) fn follow_startup(&self, pending: &mut Pending) {
        if let Some(sources) = self.wanted() {
            startup::follow(&sources, pending);
        }
    }

    fn engines_read(&mut self, engines: Result<Vec<Engine>, String>) {
        motion::reshape();
        match engines {
            Ok(engines) => {
                self.ime_unavailable = None;
                self.engines = engines;
            }
            Err(reason) => {
                self.ime_unavailable = Some(reason);
                self.engines.clear();
            }
        }
    }
}

impl std::fmt::Debug for Keyboard {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Keyboard")
            .field("pane", &self.pane)
            .field("sources", &self.sources().len())
            .field("layouts", &self.layouts.all().len())
            .field("engines", &self.engines.len())
            .finish_non_exhaustive()
    }
}

pub(crate) fn configure(engine: String) {
    spawn_blocking(
        move || {
            Fcitx::connect()
                .and_then(|fcitx| fcitx.configure(&engine))
                .err()
                .map(|error| error.to_string())
        },
        |keyboard: &mut Keyboard, error: Option<String>| {
            motion::reshape();
            keyboard.error = error;
        },
    );
}

fn composing(sources: &[InputSource], engine: String) -> InputSource {
    let first = sources
        .first()
        .cloned()
        .unwrap_or_else(|| InputSource::layout(DEFAULT_LAYOUT));
    InputSource::layout(first.layout)
        .variant(first.variant)
        .engine(engine)
}

fn follow_startup_later() {
    spawn(std::future::ready(()), |settings: &mut Settings, ()| {
        settings.follow_startup();
    });
}

fn read_engines() {
    spawn_blocking(
        || {
            Fcitx::connect()
                .and_then(|fcitx| fcitx.engines())
                .map_err(|error| error.to_string())
        },
        |keyboard: &mut Keyboard, engines: Result<Vec<Engine>, String>| {
            keyboard.engines_read(engines);
        },
    );
}
