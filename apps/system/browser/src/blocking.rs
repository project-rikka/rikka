use std::cell::{Cell, OnceCell};
use std::path::PathBuf;
use std::time::Duration;

use browser_filters::{FilterStore, Lists, Subscription, subscriptions};
use rikka_app::prelude::*;
use rikka_net::Client;
use rikka_web::{Blocking, FilterList, Runtime};

use crate::browser::Browser;
use crate::shell::Shell;
use browser_model::{ProfileId, TabId};

const FOLDER: &str = "browser/filters";
const REFRESH: &str = "rikka-browser-filters";
const EVERY: Duration = Duration::from_secs(60 * 60);
const TIMEOUT: Duration = Duration::from_secs(60);

#[derive(Debug, Default)]
pub(crate) struct Filters {
    client: OnceCell<Option<Client>>,
    refreshing: Cell<bool>,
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

    pub(crate) fn refresh_filters(&mut self) {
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
        if profiles.is_empty() || filters.refreshing.get() {
            return;
        }
        let (Some(client), Some(folder)) = (filters.client(), folder()) else {
            return;
        };
        filters.refreshing.set(true);
        let mut wanted: Vec<Subscription> = profiles
            .iter()
            .flat_map(|profile| browser.filter_subscriptions(*profile))
            .collect();
        wanted.sort_unstable_by_key(|subscription| subscription.name);
        wanted.dedup();
        spawn(
            FilterStore::new(folder).refresh(client, wanted),
            |shell: &mut Shell, changed: bool| {
                let browser = shell.browser();
                browser.services().filters.refreshing.set(false);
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
        let profile = self.browser().settings_profile(key);
        self.browser().change_engine_settings(profile, |settings| {
            settings.unblocked_sites.retain(|other| *other != site);
            if !blocks {
                settings.unblocked_sites.push(site);
            }
        });
        if let Some(view) = self.view_of(tab) {
            view.reload();
        }
    }
}
