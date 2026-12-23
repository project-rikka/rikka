use std::cell::{Ref, RefCell, RefMut};
use std::collections::HashMap;

use rikka_web::{Runtime, RuntimeEvent};

use crate::alerts::Alerts;
use crate::browser::Browser;
use crate::internal::Sources;
use crate::relay::WindowFeed;
use crate::requests::Requests;
use browser_model::Downloads;
use browser_model::{ProfileId, ProfileKey, WindowId};

#[derive(Debug, Default)]
pub(crate) struct PageServices {
    requests: RefCell<Requests>,
    downloads: RefCell<Downloads>,
    alerts: RefCell<Alerts>,
    sources: RefCell<Sources>,
    feeds: RefCell<Feeds>,
}

#[derive(Debug, Default)]
struct Feeds {
    runtimes: HashMap<ProfileId, WindowFeed<RuntimeEvent>>,
    alerts: Option<WindowFeed<rikka_notify::Event>>,
}

impl Browser {
    pub(crate) fn page_services(&self) -> &PageServices {
        &self.services().page_services
    }
}

impl PageServices {
    pub(crate) fn attach_runtime(&self, profile: ProfileId, runtime: &Runtime) {
        if let Some(events) = runtime.events() {
            self.feeds
                .borrow_mut()
                .runtimes
                .insert(profile, WindowFeed::new(events));
        }
    }

    pub(crate) fn forget_profile(&self, profile: ProfileId) {
        self.feeds.borrow_mut().runtimes.remove(&profile);
        self.forget(ProfileKey::Persistent(profile));
    }

    pub(crate) fn forget(&self, key: ProfileKey) {
        self.downloads.borrow_mut().forget(key);
        self.sources.borrow_mut().forget(key);
    }

    pub(crate) fn requests(&self) -> Ref<'_, Requests> {
        self.requests.borrow()
    }

    pub(crate) fn requests_mut(&self) -> RefMut<'_, Requests> {
        self.requests.borrow_mut()
    }

    pub(crate) fn downloads(&self) -> Ref<'_, Downloads> {
        self.downloads.borrow()
    }

    pub(crate) fn downloads_mut(&self) -> RefMut<'_, Downloads> {
        self.downloads.borrow_mut()
    }

    pub(crate) fn alerts_mut(&self) -> RefMut<'_, Alerts> {
        self.alerts.borrow_mut()
    }

    pub(crate) fn sources(&self) -> Ref<'_, Sources> {
        self.sources.borrow()
    }

    pub(crate) fn sources_mut(&self) -> RefMut<'_, Sources> {
        self.sources.borrow_mut()
    }

    pub(crate) fn subscribe_runtimes(
        &self,
        window: WindowId,
        alive: &[WindowId],
    ) -> Vec<(
        ProfileId,
        impl futures_util::Stream<Item = RuntimeEvent> + Send + 'static + use<>,
    )> {
        self.feeds
            .borrow_mut()
            .runtimes
            .iter_mut()
            .filter_map(|(profile, feed)| Some((*profile, feed.subscribe(window, alive)?)))
            .collect()
    }

    pub(crate) fn subscribe_alerts(
        &self,
        window: WindowId,
        alive: &[WindowId],
    ) -> Option<impl futures_util::Stream<Item = rikka_notify::Event> + Send + 'static + use<>>
    {
        let mut feeds = self.feeds.borrow_mut();
        let alerts = self.alerts.borrow();
        let feed = feeds
            .alerts
            .get_or_insert_with(|| WindowFeed::new(alerts.notifications().events()));
        feed.subscribe(window, alive)
    }
}
