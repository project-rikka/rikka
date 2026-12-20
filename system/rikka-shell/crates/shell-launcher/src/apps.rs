use std::sync::Arc;

use futures_util::StreamExt;
use rikka_fuzzy::{Haystack, Score, ranked};
use rikka_switcheroo::{GpuPreference, State as Gpus, Switcheroo};
use rikka_ui::{MaterialSymbol, tr};
use rikka_xdg::Catalog;
use shell_apps::{AppIcons, Apps, DesktopEntry, searchable};
use shell_kit::launch::Spawn;

use crate::arrivals::Arrivals;
use crate::provider::{Activation, Alternative, ChangeStream, Hit, Provider, ProviderInfo, Query};

pub(crate) const ID: &str = "apps";

#[derive(Debug)]
pub(super) struct AppsProvider {
    apps: Apps,
    arrivals: Arrivals,
    switcheroo: Switcheroo,
    keyed: Option<Keyed>,
}

impl AppsProvider {
    #[must_use]
    pub(crate) fn new(apps: Apps, arrivals: Arrivals, switcheroo: Switcheroo) -> AppsProvider {
        AppsProvider {
            apps,
            arrivals,
            switcheroo,
            keyed: None,
        }
    }

    fn launch(
        &self,
        id: &str,
        preference: impl FnOnce(&DesktopEntry) -> GpuPreference,
    ) -> Activation {
        self.apps.installed().with(|catalogue| {
            let Some(entry) = catalogue.listable().find(|entry| entry.id == id) else {
                return Activation::Dismiss;
            };
            let Some(argv) = entry.command() else {
                tracing::warn!("{}: no program in `Exec={}`", entry.id, entry.exec);
                return Activation::Dismiss;
            };

            let mut spawn = Spawn::new(argv);
            spawn.cwd = entry.working_dir.clone();
            spawn.env = self
                .switcheroo
                .read(|gpus| gpus.environment(preference(entry)).to_vec());
            Activation::spawn(spawn)
        })
    }
}

fn preferred(entry: &DesktopEntry) -> GpuPreference {
    GpuPreference::of(entry.prefers_non_default_gpu)
}

type Fields = Box<[(Haystack, f32)]>;

struct Keyed {
    catalogue: Arc<Catalog>,
    entries: Vec<Fields>,
    alphabetical: Box<[usize]>,
    narrowing: Narrowing,
}

#[derive(Default)]
struct Narrowing {
    text: String,
    candidates: Vec<usize>,
    found: Vec<usize>,
}

impl Narrowing {
    fn narrows(&self, text: &str) -> bool {
        !self.text.is_empty() && text.starts_with(self.text.as_str())
    }

    fn settle(&mut self, text: &str) {
        self.text.clear();
        self.text.push_str(text);
        std::mem::swap(&mut self.candidates, &mut self.found);
        self.found.clear();
    }
}

impl Keyed {
    fn from_catalogue(catalogue: Arc<Catalog>) -> Keyed {
        let entries = catalogue
            .listable()
            .map(|entry| {
                searchable(entry)
                    .map(|(field, weight)| (Haystack::new(field), weight))
                    .collect()
            })
            .collect();
        let mut named: Vec<(String, &DesktopEntry, usize)> = catalogue
            .listable()
            .enumerate()
            .map(|(at, entry)| (entry.name.to_lowercase(), entry, at))
            .collect();
        named.sort_by(|a, b| {
            a.0.cmp(&b.0)
                .then_with(|| a.1.name.cmp(&b.1.name))
                .then_with(|| a.1.id.cmp(&b.1.id))
        });
        let alphabetical = named.into_iter().map(|(_, _, at)| at).collect();
        Keyed {
            catalogue,
            entries,
            alphabetical,
            narrowing: Narrowing::default(),
        }
    }

    fn cached<'a>(
        cached: &'a mut Option<Keyed>,
        catalogue: &Arc<Catalog>,
        arrivals: &Arrivals,
    ) -> &'a mut Keyed {
        if cached
            .as_ref()
            .is_some_and(|keyed| !Arc::ptr_eq(&keyed.catalogue, catalogue))
        {
            *cached = None;
        }
        cached.get_or_insert_with(|| {
            arrivals.observe(catalogue);
            Keyed::from_catalogue(Arc::clone(catalogue))
        })
    }
}

impl std::fmt::Debug for Keyed {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Keyed")
            .field("entries", &self.entries.len())
            .finish_non_exhaustive()
    }
}

fn row(icons: &AppIcons, gpus: &Gpus, entry: &DesktopEntry) -> Hit {
    let hit = Hit::new(entry.id.as_str(), entry.name.as_str()).icon(icons.icon_for(Some(entry)));
    let hit = match entry.description() {
        Some(description) => hit.subtitle(description),
        None => hit,
    };
    match gpus.offers_choice() {
        true => match gpus.gpu(preferred(entry).other()) {
            Some(gpu) => hit.alternative(Alternative::new(
                tr!("shell.launcher.apps.launch-on", gpu = gpu.name.as_str()),
                MaterialSymbol::MEMORY,
            )),
            None => hit,
        },
        false => hit,
    }
}

impl Provider for AppsProvider {
    fn info(&self) -> ProviderInfo {
        ProviderInfo::new(ID, tr!("shell.launcher.provider.applications"))
            .icon(MaterialSymbol::APPS)
    }

    fn reload(&mut self) {
        self.apps.installed().rescan_if_stale();
    }

    fn search(&mut self, query: &Query) -> Vec<Hit> {
        if query.is_empty() {
            return Vec::new();
        }
        let catalogue = self.apps.installed().current();
        let keyed = Keyed::cached(&mut self.keyed, &catalogue, &self.arrivals);
        let narrowing = &mut keyed.narrowing;
        let narrowed = narrowing.narrows(query.text());
        let mut candidates = narrowing.candidates.iter().copied().peekable();
        let found = &mut narrowing.found;
        let matches = catalogue
            .listable()
            .zip(&keyed.entries)
            .enumerate()
            .filter(|&(at, _)| !narrowed || candidates.next_if_eq(&at).is_some())
            .filter_map(|(at, (entry, fields))| {
                let score = query.best_found(fields.iter())?;
                found.push(at);
                (score > Score::NEUTRAL).then_some((score, entry))
            });
        let ranked = ranked(matches);
        narrowing.settle(query.text());
        let gpus = self.switcheroo.state();
        ranked
            .into_iter()
            .map(|(score, entry)| row(self.apps.icons(), &gpus, entry).score(score))
            .collect()
    }

    fn listing(&mut self) -> Vec<Hit> {
        let catalogue = self.apps.installed().current();
        let keyed = Keyed::cached(&mut self.keyed, &catalogue, &self.arrivals);
        let listable: Vec<&DesktopEntry> = catalogue.listable().collect();
        let icons = self.apps.icons();
        let gpus = self.switcheroo.state();
        self.arrivals.read(|arrivals| {
            keyed
                .alphabetical
                .iter()
                .map(|&at| {
                    let entry = listable[at];
                    let hit = row(icons, &gpus, entry);
                    match arrivals.arrived(&entry.id) {
                        Some(arrival) => hit.arrived(arrival),
                        None => hit,
                    }
                })
                .collect()
        })
    }

    fn recall(&mut self, id: &str) -> Option<Hit> {
        let apps = &self.apps;
        let gpus = self.switcheroo.state();
        apps.installed().with(|catalogue| {
            let entry = catalogue.listable().find(|entry| entry.id == id)?;
            Some(row(apps.icons(), &gpus, entry))
        })
    }

    fn activate(&mut self, hit: &Hit) -> Activation {
        self.launch(hit.id(), preferred)
    }

    fn activate_alternative(&mut self, hit: &Hit, _alternative: usize) -> Activation {
        self.launch(hit.id(), |entry| preferred(entry).other())
    }

    fn changes(&self) -> Option<ChangeStream> {
        Some(self.switcheroo.changes().map(drop).boxed())
    }
}
