use std::cell::{Cell, Ref, RefCell, RefMut};
use std::collections::HashMap;
use std::rc::Rc;

use browser_pages::Cause;
use browser_preferences::Preferences;
use browser_store::{Store, Timestamp};
use rikka_app::Sender;
use rikka_web::{Runtime, Session, SessionSettings, WindowKey};

use crate::engines::Engines;
use crate::model::Model;
use crate::page::{Activation, Live, Page};
use crate::scheme::SessionScheme;
use crate::services::Services;
use crate::shell::Shell;
use browser_model::{Loaded, ProfileId, ProfileKey, Reopening, TabId, WindowId};

#[derive(Debug)]
pub(crate) struct Browser {
    model: RefCell<Model>,
    engines: RefCell<Engines>,
    preferences: Preferences,
    senders: RefCell<HashMap<WindowId, Sender<Shell>>>,
    reopening: RefCell<Option<Vec<Reopening>>>,
    focused: Cell<Option<WindowId>>,
    session: Keeping,
    services: Services,
    scheme: SessionScheme,
}

#[derive(Debug, Default)]
struct Keeping {
    dirty: Cell<bool>,
    frozen: Cell<bool>,
}

impl Browser {
    pub(crate) fn new(preferences: Preferences, store: Store, loaded: &Loaded) -> Rc<Browser> {
        let oldest = preferences
            .history_kept()
            .span()
            .map(|retention| Timestamp::now().saturating_sub(retention));
        store.fail_interrupted_downloads();
        for profile in &loaded.profiles {
            if let Some(oldest) = oldest {
                store.prune_history(profile.id, oldest);
            }
            store.decay_frecency_if_due(profile.id);
        }
        let services = Services::default();
        services
            .engine_settings
            .load(&store, loaded.profiles.iter().map(|profile| profile.id));
        Rc::new(Browser {
            model: RefCell::new(Model::load(store, loaded, crate::model::NAMES)),
            engines: RefCell::new(Engines::default()),
            preferences,
            senders: RefCell::new(HashMap::new()),
            reopening: RefCell::new(Some(loaded.reopening())),
            focused: Cell::new(None),
            session: Keeping::default(),
            services,
            scheme: SessionScheme::new(),
        })
    }

    pub(crate) fn scheme(&self) -> &SessionScheme {
        &self.scheme
    }

    pub(crate) fn model(&self) -> Ref<'_, Model> {
        self.model.borrow()
    }

    pub(crate) fn edit(&self) -> RefMut<'_, Model> {
        self.model.borrow_mut()
    }

    pub(crate) fn store(&self) -> Store {
        self.model().store().clone()
    }

    pub(crate) fn preferences(&self) -> &Preferences {
        &self.preferences
    }

    pub(crate) fn services(&self) -> &Services {
        &self.services
    }

    pub(crate) fn engine(&self, key: ProfileKey) -> rikka_web::Result<Runtime> {
        if let Some(runtime) = self.running_engine(key) {
            return Ok(runtime);
        }
        let profile = self.settings_profile(key);
        let runtime = self
            .engines
            .borrow_mut()
            .start(profile, |builder| self.prepare_engine(profile, builder))?;
        self.services
            .page_services
            .attach_runtime(profile, &runtime);
        self.hand_over_filters(profile, &runtime);
        Ok(runtime)
    }

    pub(crate) fn live_engines(&self) -> Vec<(ProfileId, Runtime)> {
        self.engines.borrow().alive()
    }

    pub(crate) fn running_engine(&self, key: ProfileKey) -> Option<Runtime> {
        self.engines.borrow().running(self.settings_profile(key))
    }

    pub(crate) fn forget_engine(&self, profile: ProfileId) {
        self.engines.borrow_mut().forget(profile);
        self.services.extensions.forget(profile);
        self.services.page_services.forget_profile(profile);
    }

    pub(crate) fn take_reopening(&self) -> Option<Vec<Reopening>> {
        self.reopening.borrow_mut().take()
    }

    pub(crate) fn join(&self, window: WindowId, sender: Sender<Shell>) {
        self.senders.borrow_mut().insert(window, sender);
        if self.model().writes(window) {
            self.session.frozen.set(false);
            self.session.dirty.set(true);
        }
    }

    pub(crate) fn focus(&self, window: WindowId, focused: bool) {
        match focused {
            true => self.focused.set(Some(window)),
            false if self.focused.get() == Some(window) => self.focused.set(None),
            false => {}
        }
    }

    pub(crate) fn focused(&self) -> Option<WindowId> {
        self.focused.get()
    }

    pub(crate) fn leave(&self, window: WindowId) {
        if rikka_app::is_interrupted() && !self.session.frozen.get() {
            self.freeze_session();
        }
        self.senders.borrow_mut().remove(&window);
        self.focus(window, false);
        let last = {
            let model = self.model();
            model.writes(window)
                && !model
                    .windows
                    .iter()
                    .any(|layout| layout.id != window && model.writes(layout.id))
        };
        if last {
            self.save_session();
            self.session.frozen.set(true);
        }
        self.save_others(window);
        let mut model = self.edit();
        model.remove_window(window);
        self.session.dirty.set(true);
        if !model.windows.iter().any(|layout| layout.private) {
            self.services.page_services.forget(ProfileKey::Private);
        }
    }

    pub(crate) fn sender(&self, window: WindowId) -> Option<Sender<Shell>> {
        self.senders.borrow().get(&window).cloned()
    }

    pub(crate) fn windows(&self) -> Vec<WindowId> {
        self.senders.borrow().keys().copied().collect()
    }

    pub(crate) fn save_others(&self, except: WindowId) {
        let senders: Vec<Sender<Shell>> = self
            .senders
            .borrow()
            .iter()
            .filter(|(window, _)| **window != except)
            .map(|(_, sender)| sender.clone())
            .collect();
        for sender in senders {
            let _ = sender.send(Shell::sync_tabs);
        }
    }

    pub(crate) fn mark_session_dirty(&self) {
        self.session.dirty.set(true);
    }

    pub(crate) fn save_session(&self) {
        if self.session.frozen.get() || !self.session.dirty.replace(false) {
            return;
        }
        let model = self.model();
        model.store().save_session(model.session());
    }

    pub(crate) fn freeze_session(&self) {
        self.session.dirty.set(true);
        self.save_session();
        self.session.frozen.set(true);
    }

    pub(crate) fn finish(&self) {
        if let Err(error) = self.model().store().flush() {
            tracing::error!(%error, "failed to save browsing data");
        }
    }

    pub(crate) fn activate(&self, tab: TabId) -> rikka_web::Result<Option<(Session, Activation)>> {
        let (key, activation) = {
            let mut model = self.edit();
            let Some(tab_entry) = model.tab_mut(tab) else {
                return Ok(None);
            };
            if tab_entry.internal.is_some() {
                return Ok(None);
            }
            let address = (*tab_entry.meta.url).clone();
            let activation = match tab_entry.page() {
                Page::Live(_) => return Ok(None),
                Page::Discarded(session) => Activation::Restore {
                    session: session.clone(),
                    address,
                },
                Page::Unloaded if address.is_empty() => return Ok(None),
                Page::Unloaded => Activation::Load(address),
            };
            match activation {
                Activation::Restore { .. } => tab_entry.visit_tracker.set_cause(Cause::Restored),
                Activation::Load(_) => tab_entry.visit_tracker.set_cause_if_unset(Cause::Generated),
            }
            (tab_entry.profile, activation)
        };
        let live = self.open_live(tab, key)?;
        let view = live.view.clone();
        if let Some(tab_entry) = self.edit().tab_mut(tab) {
            tab_entry.set_page(Page::Live(live));
        }
        Ok(Some((view, activation)))
    }
    pub(crate) fn tab_showing(&self, session: &Session) -> Option<TabId> {
        let model = self.model();
        model.windows.iter().find_map(|layout| {
            layout.tabs().into_iter().find(|tab| {
                model
                    .tab(*tab)
                    .is_some_and(|tab_entry| tab_entry.page().view() == Some(session))
            })
        })
    }

    pub(crate) fn open_live(&self, tab: TabId, key: ProfileKey) -> rikka_web::Result<Live> {
        let settings = {
            let model = self.model();
            let settings = SessionSettings::new()
                .private(key.is_private())
                .background(true);
            match model.windows.window_of(tab) {
                Some(window) => settings.window(engine_window(window)),
                None => settings,
            }
        };
        let live = Live::adopt(self.engine(key)?.session(settings)?);
        self.dress(key, &live.view);
        Ok(live)
    }
}

pub(crate) fn engine_window(window: WindowId) -> WindowKey {
    WindowKey::new(u32::try_from(window.0).expect("windows stay far below the limit"))
}
