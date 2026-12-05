use std::sync::Arc;

use rikka_app::prelude::*;
use rikka_widgets::{column, row};
use windows_library::{App, AppId, Preferences};
use windows_prefix::{Entry, PrefixId};
use windows_runner::Runner;
use windows_runtime::RuntimeId;

use crate::adding::{self, Adding};
use crate::details::logs::Logs;
use crate::details::{self, Details};
use crate::first_run::FirstRun;
use crate::launching::{LAUNCH_FLAG, Opening, requested_app};
use crate::library::{self, LibraryView};
use crate::load::Load;
use crate::preferences::{self, PreferencesPage};
use crate::prefixes::{self, PrefixesPage};
use crate::protonfixes::Umu;
use crate::readiness::{self, ReadinessState};
use crate::runners::{self, RunnersPage};
use crate::services::{Services, failed};
use crate::sessions::Sessions;
use crate::sidebar;

pub(crate) const STAGE: &str = "windows-stage";
const DIALOG: f32 = 460.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Page {
    Library,
    Details,
    Adding,
    Runners,
    Prefixes,
    Preferences,
}

impl Page {
    fn spot(self) -> (usize, usize) {
        match self {
            Page::Library => (0, 0),
            Page::Details => (0, 1),
            Page::Adding => (0, 2),
            Page::Runners => (1, 0),
            Page::Prefixes => (2, 0),
            Page::Preferences => (3, 0),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Confirm {
    RemoveApp {
        app: AppId,
        name: String,
        prefix: PrefixId,
        with_prefix: bool,
        prefix_shared: bool,
    },
    RemoveRunner {
        name: String,
    },
    RemoveRuntime(RuntimeId),
    DeletePrefix {
        prefix: PrefixId,
        name: String,
        apps: Vec<(AppId, String)>,
    },
    InstallUnverified(Box<windows_runner::Release>),
}

#[derive(State)]
pub(crate) struct Manager {
    #[untracked]
    pub(crate) sender: Sender<Manager>,
    pub(crate) services: Option<Arc<Services>>,
    pub(crate) fatal: Option<String>,
    pub(crate) notice: Option<String>,
    pub(crate) page: Page,
    pub(crate) preferences: Preferences,
    pub(crate) apps: Load<Vec<App>>,
    pub(crate) runners: Load<Vec<Runner>>,
    pub(crate) prefixes: Load<Vec<Entry>>,
    pub(crate) library: LibraryView,
    pub(crate) sessions: Sessions,
    pub(crate) readiness: ReadinessState,
    pub(crate) first_run: FirstRun,
    pub(crate) runners_page: RunnersPage,
    pub(crate) prefixes_page: PrefixesPage,
    pub(crate) preferences_page: PreferencesPage,
    pub(crate) adding: Option<Adding>,
    pub(crate) details: Option<Details>,
    pub(crate) umu: Umu,
    #[state]
    pub(crate) logs: Logs,
    pub(crate) confirm: Option<Confirm>,
    pub(crate) failed_launch: Option<(String, String)>,
}

impl std::fmt::Debug for Manager {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Manager")
            .field("page", &self.page)
            .finish_non_exhaustive()
    }
}

impl Manager {
    pub(crate) fn new(sender: Sender<Manager>, opening: Opening) -> Manager {
        let (services, fatal) = match Services::open() {
            Ok(services) => (Some(Arc::new(services)), None),
            Err(error) => (None, Some(error)),
        };
        let mut notice = None;
        let preferences = match services
            .as_ref()
            .map(|services| services.preferences.load())
        {
            Some(Ok(preferences)) => preferences,
            Some(Err(error)) => {
                notice = Some(error.to_string());
                Preferences::default()
            }
            None => Preferences::default(),
        };
        let failed_launch = match opening {
            Opening::Plain => None,
            Opening::Failed { app, failure } => Some((app, failure)),
        };
        Manager {
            sender,
            services,
            fatal,
            notice,
            page: Page::Library,
            preferences_page: PreferencesPage::new(&preferences),
            preferences,
            apps: Load::Loading,
            runners: Load::Loading,
            prefixes: Load::Loading,
            library: LibraryView::default(),
            sessions: Sessions::default(),
            readiness: ReadinessState::default(),
            first_run: FirstRun::default(),
            runners_page: RunnersPage::default(),
            prefixes_page: PrefixesPage::default(),
            adding: None,
            details: None,
            umu: Umu::default(),
            logs: Logs::default(),
            confirm: None,
            failed_launch,
        }
    }

    pub(crate) fn start(&mut self) {
        if self.services.is_none() {
            return;
        }
        self.reload_apps();
        self.reload_runners();
        self.reload_prefixes();
        self.attach_sessions();
        self.probe_readiness();
        self.load_template_capabilities();
        if self.failed_launch.is_none() {
            let request = LaunchRequest::from_arguments(std::env::args_os());
            if let Some(path) = request.paths().into_iter().next() {
                self.begin_adding(path);
            }
        }
    }

    pub(crate) fn opened(&mut self, request: LaunchRequest) {
        if request.has_flag(LAUNCH_FLAG) {
            let arguments = std::iter::once(std::ffi::OsString::new())
                .chain(request.arguments().iter().cloned());
            match requested_app(arguments).map(AppId::new) {
                Some(Ok(id)) => self.play(id),
                Some(Err(error)) => self.notice = Some(error.to_string()),
                None => {}
            }
            return;
        }
        if let Some(path) = request.paths().into_iter().next() {
            self.begin_adding(path);
        }
    }

    pub(crate) fn services(&self) -> Option<Arc<Services>> {
        self.services.clone()
    }

    pub(crate) fn go(&mut self, page: Page) {
        if self.page == page {
            return;
        }
        if self.page == Page::Details && page != Page::Details {
            self.close_details();
        }
        self.page = page;
        match page {
            Page::Runners => self.open_runners(),
            Page::Prefixes => self.reload_prefixes(),
            Page::Library | Page::Details | Page::Adding | Page::Preferences => {}
        }
    }

    pub(crate) fn dismiss_notice(&mut self) {
        self.notice = None;
    }

    pub(crate) fn ask(&mut self, confirm: Confirm) {
        self.confirm = Some(confirm);
    }

    fn cancel_confirm(&mut self) {
        self.confirm = None;
    }

    fn set_remove_with_prefix(&mut self, on: bool) {
        if let Some(Confirm::RemoveApp { with_prefix, .. }) = &mut self.confirm {
            *with_prefix = on;
        }
    }

    fn accept_confirm(&mut self) {
        let Some(confirm) = self.confirm.take() else {
            return;
        };
        match confirm {
            Confirm::RemoveApp {
                app, with_prefix, ..
            } => self.remove_app(app, with_prefix),
            Confirm::RemoveRunner { name } => self.remove_runner(name),
            Confirm::RemoveRuntime(id) => self.remove_runtime(id),
            Confirm::DeletePrefix { prefix, apps, .. } => self.delete_prefix(prefix, apps),
            Confirm::InstallUnverified(release) => self.install_runner(*release, true),
        }
    }

    pub(crate) fn app(&self, id: &AppId) -> Option<&App> {
        self.apps.ready()?.iter().find(|app| &app.id == id)
    }

    pub(crate) fn replace_app(&mut self, app: App) {
        if let Some(apps) = self.apps.ready_mut() {
            match apps.iter_mut().find(|known| known.id == app.id) {
                Some(known) => *known = app,
                None => apps.push(app),
            }
        }
    }

    pub(crate) fn installed_runners(&self) -> &[Runner] {
        self.runners.ready().map_or(&[], Vec::as_slice)
    }

    pub(crate) fn prefix_entries(&self) -> &[Entry] {
        self.prefixes.ready().map_or(&[], Vec::as_slice)
    }

    pub(crate) fn prefix_name(&self, id: &PrefixId) -> String {
        self.prefix_entries()
            .iter()
            .find(|entry| entry.prefix.id() == id)
            .map_or_else(|| id.to_string(), |entry| entry.metadata.name.clone())
    }

    pub(crate) fn reload_apps(&mut self) {
        let Some(services) = self.services() else {
            return;
        };
        spawn_blocking(
            move || services.library.list().map_err(failed),
            |manager: &mut Manager, listed: Result<Vec<App>, String>| {
                manager.apps = Load::from_result(listed);
                manager.apps_loaded();
            },
        );
    }

    fn apps_loaded(&mut self) {
        if let Some((app, failure)) = self.failed_launch.take() {
            match AppId::new(app.as_str()) {
                Ok(id) if self.app(&id).is_some() => {
                    self.sessions.failures.insert(id.clone(), failure);
                    self.open_details(id);
                }
                Ok(_) | Err(_) => self.notice = Some(failure),
            }
        }
        if let Some(details) = &self.details
            && self.app(&details.app).is_none()
        {
            self.close_details();
            self.page = Page::Library;
        }
    }

    pub(crate) fn reload_runners(&mut self) {
        let Some(services) = self.services() else {
            return;
        };
        spawn_blocking(
            move || services.runners.list().map_err(failed),
            |manager: &mut Manager, listed: Result<windows_runner::Listing, String>| {
                match listed {
                    Ok(listing) => {
                        manager.runners_page.rejected = listing
                            .rejected
                            .iter()
                            .map(|rejected| rejected.error.to_string())
                            .collect();
                        manager.runners = Load::Ready(listing.runners);
                    }
                    Err(error) => manager.runners = Load::Failed(error),
                }
                manager.runners_changed();
            },
        );
    }

    pub(crate) fn reload_prefixes(&mut self) {
        let Some(services) = self.services() else {
            return;
        };
        spawn_blocking(
            move || services.prefixes.list().map_err(failed),
            |manager: &mut Manager, listed: Result<windows_prefix::Listing, String>| match listed {
                Ok(listing) => {
                    manager.prefixes_page.unreadable = listing
                        .unreadable
                        .iter()
                        .map(|unreadable| unreadable.error.to_string())
                        .collect();
                    manager.prefixes = Load::Ready(listing.prefixes);
                }
                Err(error) => manager.prefixes = Load::Failed(error),
            },
        );
    }

    pub(crate) fn save_preferences(&mut self, change: impl FnOnce(&mut Preferences)) {
        let Some(services) = self.services() else {
            return;
        };
        let mut edited = self.preferences.clone();
        change(&mut edited);
        if let Err(error) = edited.launch.validate() {
            self.preferences_page.form.error = Some(error.to_string());
            return;
        }
        self.preferences = edited.clone();
        self.preferences_page.form.error = None;
        spawn_blocking(
            move || services.preferences.save(&edited).map_err(failed),
            |manager: &mut Manager, saved: Result<(), String>| {
                if let Err(error) = saved {
                    manager.preferences_page.form.error = Some(error);
                }
            },
        );
    }
}

pub(crate) fn view(manager: &Manager) -> impl View {
    if let Some(fatal) = &manager.fatal {
        return status_page(
            MaterialSymbol::ERROR,
            tr!("windows.fatal", reason = fatal.as_str()),
        )
        .tint(palette().danger)
        .fill()
        .any();
    }
    let body = column! {
        readiness::strip(manager);
        notice(manager);
        page(manager).grow(1.0).fill_width();
    }
    .fill();
    let mut layers = vec![
        row! {
            sidebar::view(manager);
            rule_upright();
            body.grow(1.0).fill_height();
        }
        .fill()
        .build()
        .keyed(STAGE),
    ];
    layers.extend(prefixes::sheets(manager));
    layers.extend(confirm_sheet(manager));
    column_of(layers).fill().any()
}

fn page(manager: &Manager) -> Element {
    let content = match manager.page {
        Page::Library => library::view(manager),
        Page::Details => details::view(manager),
        Page::Adding => adding::view(manager),
        Page::Runners => runners::view(manager),
        Page::Prefixes => prefixes::view(manager),
        Page::Preferences => preferences::view(manager),
    };
    page_stack(manager.page.spot(), content).fill().any()
}

fn notice(manager: &Manager) -> Collapsible {
    let shown = manager.notice.as_ref().map(|message| {
        container(motion::swap(
            message.clone(),
            banner(message.clone())
                .symbol(MaterialSymbol::ERROR)
                .tint(palette().danger)
                .on_dismiss(tr!("windows.action.dismiss"), Manager::dismiss_notice),
        ))
        .padding(Inset::xy(Space::LOOSE, Space::SNUG))
        .fill_width()
    });
    collapsible(shown).fill_width()
}

fn confirm_sheet(manager: &Manager) -> Vec<Element> {
    let Some(confirm) = &manager.confirm else {
        return Vec::new();
    };
    let mut extra = None;
    let (heading, body, action) = match confirm {
        Confirm::RemoveApp {
            name,
            prefix,
            with_prefix,
            prefix_shared,
            ..
        } => {
            let label = match prefix_shared {
                true => tr!("windows.confirm.prefix-shared"),
                false => tr!(
                    "windows.confirm.with-prefix",
                    prefix = manager.prefix_name(prefix).as_str()
                ),
            };
            extra = Some(
                checkbox(*with_prefix && !prefix_shared)
                    .label(label)
                    .enabled(!prefix_shared)
                    .on_toggle(Manager::set_remove_with_prefix)
                    .any(),
            );
            (
                tr!("windows.confirm.remove-app"),
                tr!("windows.confirm.remove-app-body", name = name.as_str()),
                tr!("windows.action.remove"),
            )
        }
        Confirm::RemoveRunner { name } => (
            tr!("windows.confirm.remove-runner"),
            tr!("windows.confirm.remove-runner-body", name = name.as_str()),
            tr!("windows.action.remove"),
        ),
        Confirm::RemoveRuntime(id) => (
            tr!("windows.confirm.remove-runtime"),
            tr!("windows.confirm.remove-runtime-body", name = id.title()),
            tr!("windows.action.remove"),
        ),
        Confirm::DeletePrefix { name, apps, .. } => (
            tr!("windows.confirm.delete-prefix"),
            match apps.is_empty() {
                true => tr!("windows.confirm.delete-prefix-body", name = name.as_str()),
                false => tr!(
                    "windows.confirm.delete-prefix-apps",
                    name = name.as_str(),
                    apps = apps
                        .iter()
                        .map(|(_, name)| name.as_str())
                        .collect::<Vec<_>>()
                        .join(", ")
                        .as_str()
                ),
            },
            tr!("windows.action.delete"),
        ),
        Confirm::InstallUnverified(release) => (
            tr!("windows.confirm.unverified"),
            tr!(
                "windows.confirm.unverified-body",
                tag = release.tag.as_str()
            ),
            tr!("windows.action.install-anyway"),
        ),
    };
    sheet(
        column! {
            text(heading).label().semibold();
            text(body).label().muted().fill_width();
            extra;
            row! {
                spacer().grow(1.0);
                button(text(tr!("windows.action.cancel")))
                    .ghost()
                    .on_press(Manager::cancel_confirm);
                button(text(action)).danger().on_press(Manager::accept_confirm);
            }
            .gap(Space::SNUG)
            .align_items(Align::Center)
            .fill_width();
        }
        .gap(Space::ROOMY)
        .padding(20.0)
        .fill_width(),
    )
    .width(DIALOG)
    .on_dismiss(Manager::cancel_confirm)
    .keyed("windows-confirm")
    .centered_on(STAGE)
    .with_scrim()
}
