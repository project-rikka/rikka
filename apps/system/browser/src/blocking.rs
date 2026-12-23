use std::cell::{OnceCell, RefCell};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use browser_filters::{FilterStore, Lists, Subscription, subscriptions};
use rikka_app::prelude::*;
use rikka_net::Client;
use rikka_web::{Blocking, FilterList, Runtime};

use crate::browser::Browser;
use crate::shell::Shell;
use browser_model::{ProfileId, ProfileKey, TabId};

const FOLDER: &str = "browser/filters";
const REFRESH: &str = "rikka-browser-filters";
const EVERY: Duration = Duration::from_secs(60 * 60);
const TIMEOUT: Duration = Duration::from_secs(60);

#[derive(Debug, Default)]
pub(crate) struct Filters {
    client: OnceCell<Option<Client>>,
    refreshing: Arc<AtomicBool>,
    unblocked_privately: RefCell<Vec<String>>,
}

struct Refreshing(Arc<AtomicBool>);

impl Refreshing {
    fn begin(running: &Arc<AtomicBool>) -> Option<Refreshing> {
        (!running.swap(true, Ordering::AcqRel)).then(|| Refreshing(Arc::clone(running)))
    }
}

impl Drop for Refreshing {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}

impl Filters {
    fn client(&self) -> Option<Client> {
        self.client
            .get_or_init(|| {
                Client::builder()
                    .cookies(false)
                    .timeout(TIMEOUT)
                    .build()
                    .inspect_err(|error| tracing::warn!(%error, "cannot create filter client"))
                    .ok()
            })
            .clone()
    }
}

fn folder() -> Option<PathBuf> {
    rikka_dirs::Paths::resolve()
        .inspect_err(|error| tracing::warn!(%error, "no folder for filter lists"))
        .ok()
        .map(|paths| paths.cache_dir().join(FOLDER))
}

fn hand_over(runtime: &Runtime, store: &FilterStore, wanted: &[Subscription]) {
    let Lists { lists, resources } = match store.read(wanted) {
        Ok(lists) => lists,
        Err(error) => {
            tracing::warn!(%error, "failed to read filter lists");
            return;
        }
    };
    let lists: Vec<FilterList> = lists
        .iter()
        .map(|(text, trusted)| FilterList {
            text,
            trusted: *trusted,
        })
        .collect();
    if let Err(error) = runtime.set_filter_lists(&lists, &resources) {
        tracing::warn!(%error, "failed to hand over filter lists");
    }
}

impl Browser {
    pub(crate) fn blocking(&self, profile: ProfileId) -> Blocking {
        let settings = self.profile_settings(profile);
        Blocking {
            enabled: settings.block_ads,
            allowed_sites: settings.unblocked_sites,
            allowed_private_sites: self.services().filters.unblocked_privately.borrow().clone(),
        }
    }

    pub(crate) fn blocks_on(&self, key: ProfileKey, site: &String) -> bool {
        let private = key == ProfileKey::Private;
        let filters = &self.services().filters;
        !self.engine_settings(key).unblocked_sites.contains(site)
            && !(private && filters.unblocked_privately.borrow().contains(site))
    }

    fn block_on(&self, key: ProfileKey, site: String, blocks: bool) {
        let keep = |sites: &mut Vec<String>| {
            sites.retain(|other| *other != site);
            if !blocks {
                sites.push(site.clone());
            }
        };
        match key {
            ProfileKey::Persistent(profile) => {
                self.change_engine_settings(profile, |settings| {
                    keep(&mut settings.unblocked_sites)
                });
            }
            ProfileKey::Private => {
                keep(&mut self.services().filters.unblocked_privately.borrow_mut());
                let profile = self.settings_profile(key);
                if let Some(runtime) = self.running_engine(key) {
                    runtime.configure_blocking(&self.blocking(profile));
                }
            }
        }
    }

    fn filter_subscriptions(&self, profile: ProfileId) -> Vec<Subscription> {
        subscriptions(&self.languages(profile))
    }

    pub(crate) fn hand_over_filters(&self, profile: ProfileId, runtime: &Runtime) {
        runtime.configure_blocking(&self.blocking(profile));
        let Some(folder) = folder() else {
            return;
        };
        let (runtime, wanted) = (runtime.clone(), self.filter_subscriptions(profile));
        let spawned = std::thread::Builder::new()
            .name(REFRESH.into())
            .spawn(move || hand_over(&runtime, &FilterStore::new(folder), &wanted));
        if let Err(error) = spawned {
            tracing::warn!(%error, "failed to hand over filter lists");
        }
    }
}

impl Shell {
    pub(crate) fn watch_filters(&mut self) {
        self.refresh_filters();
        every_keyed(REFRESH, EVERY, |shell: &mut Shell| {
            skip_view();
            shell.refresh_filters();
        });
    }

    pub(crate) fn refresh_filters(&self) {
        let browser = self.browser();
        let filters = &browser.services().filters;
        let blocks = |profile: &ProfileId| browser.blocking(*profile).enabled;
        let profiles: Vec<ProfileId> = browser
            .model()
            .profiles
            .list()
            .iter()
            .map(|profile| profile.id)
            .filter(blocks)
            .collect();
        if profiles.is_empty() {
            return;
        }
        let (Some(client), Some(folder)) = (filters.client(), folder()) else {
            return;
        };
        let Some(refreshing) = Refreshing::begin(&filters.refreshing) else {
            return;
        };
        let mut wanted: Vec<Subscription> = profiles
            .iter()
            .flat_map(|profile| browser.filter_subscriptions(*profile))
            .collect();
        wanted.sort_unstable_by_key(|subscription| subscription.name);
        wanted.dedup();
        spawn(
            async move {
                let _running = refreshing;
                FilterStore::new(folder).refresh(client, wanted).await
            },
            |shell: &mut Shell, changed: bool| {
                let browser = shell.browser();
                if changed {
                    for (profile, runtime) in browser.live_engines() {
                        browser.hand_over_filters(profile, &runtime);
                    }
                }
            },
        );
    }

    pub(crate) fn block_on_site(&mut self, tab: TabId, blocks: bool) {
        let Some((key, site)) = self.model().tab(tab).and_then(|tab_entry| {
            let site = browser_pages::registrable_site(&tab_entry.meta.url)?;
            Some((tab_entry.profile, site))
        }) else {
            return;
        };
        self.browser().block_on(key, site, blocks);
        if let Some(view) = self.view_of(tab) {
            view.reload();
        }
    }
}
