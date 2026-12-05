pub(crate) mod dependencies;
pub(crate) mod logs;
pub(crate) mod prefix;

use rikka_app::prelude::*;
use rikka_widgets::{column, row};
use windows_launch::Capabilities;
use windows_library::{AppId, Kind};
use windows_settings::RunnerChoice;

use crate::format;
use crate::load::Load;
use crate::manager::{Manager, Page};
use crate::services::{failed, pick_runner};
use crate::sessions::Activity;
use crate::settings_form::{self, Context, SettingsForm, SettingsTarget};
use crate::widgets::{
    failure, feature_label, icon_button, labelled, note, picture, reason_text, rolling_stat, stat,
};

use self::dependencies::DepsPanel;
use self::prefix::PrefixForm;

const ICON: f32 = 72.0;
const NAME: f32 = 360.0;
const CONTENT: f32 = 860.0;
const KINDS: [Kind; 2] = [Kind::Game, Kind::Application];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Tab {
    Log,
    Settings,
    Prefix,
    Dependencies,
}

impl Tab {
    const ALL: [Tab; 4] = [Tab::Log, Tab::Settings, Tab::Prefix, Tab::Dependencies];

    fn label(self) -> Label {
        match self {
            Tab::Log => tr!("windows.details.log"),
            Tab::Settings => tr!("windows.details.settings"),
            Tab::Prefix => tr!("windows.details.prefix"),
            Tab::Dependencies => tr!("windows.details.dependencies"),
        }
    }
}

#[derive(Debug)]
pub(crate) struct Details {
    pub(crate) app: AppId,
    tab: Tab,
    name: TextDocument,
    pub(crate) form: SettingsForm,
    capabilities: Load<Capabilities>,
    entry: Load<bool>,
    pub(crate) prefix: PrefixForm,
    pub(crate) deps: DepsPanel,
    error: Option<String>,
}

impl Manager {
    pub(crate) fn open_details(&mut self, id: AppId) {
        let Some(app) = self.app(&id).cloned() else {
            return;
        };
        self.details = Some(Details {
            tab: Tab::Log,
            name: TextDocument::new(&app.name),
            form: SettingsForm::new(SettingsTarget::App(id.clone()), &app.settings, Some(&app)),
            capabilities: Load::Loading,
            entry: Load::Loading,
            prefix: PrefixForm::new(app.prefix.clone()),
            deps: DepsPanel::new(app.prefix.clone()),
            error: None,
            app: id,
        });
        self.go(Page::Details);
        self.load_capabilities();
        self.load_entry();
        self.load_prefix_form();
        self.load_installed_dependencies();
        self.follow_log();
        self.search_protonfixes(crate::protonfixes::Site::Details);
    }

    pub(crate) fn close_details(&mut self) {
        self.details = None;
        self.logs.stop();
    }

    fn back_to_library(&mut self) {
        self.go(Page::Library);
    }

    fn set_tab(&mut self, at: usize) {
        if let (Some(details), Some(tab)) = (&mut self.details, Tab::ALL.get(at)) {
            details.tab = *tab;
        }
    }

    pub(crate) fn runners_changed(&mut self) {
        self.load_capabilities();
        self.load_template_capabilities();
    }

    pub(crate) fn load_capabilities(&mut self) {
        let (Some(services), Some(details)) = (self.services(), &self.details) else {
            return;
        };
        let Some(app) = self.app(&details.app) else {
            return;
        };
        let choice = app.settings.runner.clone();
        let default = self.preferences.launch.runner.clone();
        let id = details.app.clone();
        spawn_blocking_keyed(
            "windows-app-capabilities",
            move || capabilities(&services, &choice, &default),
            move |manager: &mut Manager, found: Result<Capabilities, String>| {
                if let Some(details) = manager.details.as_mut().filter(|details| details.app == id)
                {
                    details.capabilities = Load::from_result(found);
                }
            },
        );
    }

    fn load_entry(&mut self) {
        let (Some(services), Some(id)) = (
            self.services(),
            self.details.as_ref().map(|details| details.app.clone()),
        ) else {
            return;
        };
        let path = services.entries.entry_path(&id);
        spawn_blocking(
            move || path.exists(),
            move |manager: &mut Manager, exists: bool| {
                if let Some(details) = manager.details.as_mut().filter(|details| details.app == id)
                {
                    details.entry = Load::Ready(exists);
                }
            },
        );
    }

    fn set_entry(&mut self, on: bool) {
        let (Some(services), Some(details)) = (self.services(), &self.details) else {
            return;
        };
        let Some(app) = self.app(&details.app).cloned() else {
            return;
        };
        spawn_blocking(
            move || match on {
                true => services
                    .entries
                    .install(&app, app.icon.as_deref())
                    .map(|_| true)
                    .map_err(failed),
                false => services
                    .entries
                    .remove(&app.id)
                    .map(|()| false)
                    .map_err(failed),
            },
            |manager: &mut Manager, set: Result<bool, String>| {
                let Some(details) = manager.details.as_mut() else {
                    return;
                };
                match set {
                    Ok(exists) => details.entry = Load::Ready(exists),
                    Err(error) => details.error = Some(error),
                }
            },
        );
    }

    fn commit_name(&mut self) {
        let Some(details) = &mut self.details else {
            return;
        };
        let name = details.name.text().trim().to_owned();
        let id = details.app.clone();
        if name.is_empty() {
            details.error = Some(tr!("windows.details.name-required").to_string());
            return;
        }
        details.error = None;
        if self.app(&id).is_some_and(|app| app.name != name) {
            self.update_app(id.clone(), move |app| app.name = name.clone());
            self.refresh_entry(id);
        }
    }

    fn set_kind(&mut self, at: usize) {
        let Some(id) = self.details.as_ref().map(|details| details.app.clone()) else {
            return;
        };
        let kind = KINDS.get(at).copied().unwrap_or_default();
        self.update_app(id.clone(), move |app| app.kind = kind);
        self.refresh_entry(id);
    }

    fn refresh_entry(&mut self, id: AppId) {
        let entry = self
            .details
            .as_ref()
            .filter(|details| details.app == id)
            .and_then(|details| details.entry.ready().copied());
        if entry == Some(true) {
            self.set_entry(true);
        }
    }

    fn dismiss_failure(&mut self) {
        if let Some(id) = self.details.as_ref().map(|details| details.app.clone()) {
            self.sessions.failures.remove(&id);
            self.sessions.skipped.remove(&id);
        }
    }
}

pub(crate) fn capabilities(
    services: &crate::services::Services,
    choice: &RunnerChoice,
    default: &RunnerChoice,
) -> Result<Capabilities, String> {
    let launcher = services.launcher()?;
    let listing = services.runners.list().map_err(failed)?;
    let runner = pick_runner(choice, default, &listing.runners)?;
    Ok(launcher.capabilities(runner))
}

fn play_area(manager: &Manager, id: &AppId) -> Element {
    let played = id.clone();
    let stopped = id.clone();
    match manager.sessions.activity(id) {
        Activity::Idle => motion::swap(
            "idle",
            button(labelled(
                MaterialSymbol::PLAY_ARROW,
                tr!("windows.action.play"),
            ))
            .primary()
            .on_press(move |manager: &mut Manager| manager.play(played.clone())),
        ),
        Activity::Starting => motion::swap(
            "starting",
            button(labelled(
                MaterialSymbol::PLAY_ARROW,
                tr!("windows.run.starting"),
            ))
            .primary()
            .loading(true),
        ),
        Activity::Running => motion::swap(
            "running",
            button(labelled(MaterialSymbol::STOP, tr!("windows.action.stop")))
                .danger()
                .on_press(move |manager: &mut Manager| manager.stop(&stopped)),
        ),
        Activity::Stopping => motion::swap(
            "stopping",
            button(labelled(MaterialSymbol::STOP, tr!("windows.run.stopping")))
                .danger()
                .loading(true),
        ),
    }
}

fn header(manager: &Manager, details: &Details) -> Option<Element> {
    let app = manager.app(&details.app)?;
    let folder = app.id.clone();
    let removed = app.id.clone();
    let running = manager.sessions.activity(&app.id) == Activity::Running;
    let failure_text = manager.sessions.failures.get(&app.id).cloned();
    let skipped = manager.sessions.skipped.get(&app.id).map(|skipped| {
        skipped
            .iter()
            .map(|skipped| {
                format!(
                    "{} ({})",
                    feature_label(skipped.feature),
                    reason_text(&skipped.reason)
                )
            })
            .collect::<Vec<_>>()
            .join(" · ")
    });
    let notices = failure_text.is_some() || skipped.is_some();
    Some(
        column! {
            row! {
                icon_button(MaterialSymbol::ARROW_BACK, tr!("windows.action.back"), Manager::back_to_library);
                picture(app.icon.as_deref(), app.kind, ICON, 18.0);
                column! {
                    text_field(&details.name)
                        .font_size(20.0)
                        .plain(true)
                        .on_change(|| {})
                        .on_blur(Manager::commit_name)
                        .on_submit(Manager::commit_name)
                        .width(Length::px(NAME));
                    row! {
                        segmented(KINDS.iter().position(|kind| *kind == app.kind).unwrap_or_default())
                            .segments([tr!("windows.kind.game"), tr!("windows.kind.application")])
                            .on_select(Manager::set_kind)
                            .width(Length::px(240.0));
                        if running {
                            motion::mark("running", badge(tr!("windows.run.running")).tint(palette().success));
                        }
                    }
                    .gap(Space::SNUG)
                    .align_items(Align::Center);
                    row! {
                        rolling_stat(MaterialSymbol::SCHEDULE, format::play_time(app.play_time));
                        rolling_stat(MaterialSymbol::HISTORY, format::last_played(app.last_played));
                        stat(MaterialSymbol::FOLDER_MANAGED, manager.prefix_name(&app.prefix));
                    }
                    .gap(Space::NORMAL)
                    .align_items(Align::Center);
                }
                .gap(Space::SNUG)
                .grow(1.0)
                .min_width(0.0);
                icon_button(MaterialSymbol::FOLDER_OPEN, tr!("windows.library.open-folder"), move |manager: &mut Manager| {
                    manager.open_app_folder(folder.clone());
                });
                icon_button(MaterialSymbol::DELETE, tr!("windows.action.remove"), move |manager: &mut Manager| {
                    manager.ask_remove_app(removed.clone());
                });
                play_area(manager, &app.id);
            }
            .gap(Space::ROOMY)
            .align_items(Align::Center)
            .fill_width();
            collapsible(notices.then(|| {
                row! {
                    column! {
                        failure("app-failure", failure_text.as_deref());
                        skipped.as_ref().map(|skipped| {
                            note(MaterialSymbol::INFO, palette().warning, tr!("windows.details.skipped", features = skipped.as_str()))
                        });
                    }
                    .grow(1.0)
                    .min_width(0.0);
                    button(text(tr!("windows.action.dismiss"))).ghost().small().on_press(Manager::dismiss_failure);
                }
                .gap(Space::SNUG)
                .align_items(Align::Center)
                .fill_width()
            }))
            .lead(Space::SNUG)
            .fill_width();
            failure("details-error", details.error.as_deref());
        }
        .padding(Inset::edges(Space::LOOSE, Space::WIDE, Space::NORMAL, Space::WIDE))
        .fill_width()
        .any(),
    )
}

fn app_section(details: &Details) -> Element {
    let entry = match details.entry {
        Load::Ready(exists) => switch(exists).on_toggle(Manager::set_entry).any(),
        Load::Loading => spinner().extent(Length::px(16.0)).any(),
        Load::Failed(_) => switch(false).enabled(false).any(),
    };
    section(
        tr!("windows.details.app"),
        field(tr!("windows.details.desktop-entry"), entry),
    )
    .any()
}

fn settings_tab(manager: &Manager, details: &Details) -> Element {
    let Some(app) = manager.app(&details.app) else {
        return Element::empty();
    };
    let capabilities_failure = match &details.capabilities {
        Load::Failed(error) => {
            Some(tr!("windows.details.capabilities", reason = error.as_str()).to_string())
        }
        Load::Loading | Load::Ready(_) => None,
    };
    let context = Context {
        settings: &app.settings,
        runners: manager.installed_runners(),
        default_runner: &manager.preferences.launch.runner,
        capabilities: details.capabilities.ready(),
        umu_failure: manager.umu_failure(),
    };
    scrollable(
        column! {
            app_section(details);
            failure("capabilities", capabilities_failure.as_deref());
            settings_form::editor(&context, &details.form);
        }
        .gap(Space::NORMAL)
        .padding(Inset::edges(
            Space::NONE,
            Space::WIDE,
            Space::WIDE,
            Space::WIDE,
        ))
        .max_width(CONTENT)
        .fill_width(),
    )
    .fill()
    .any()
}

fn log_tab() -> Element {
    container(
        container(component(|manager: &Manager| &manager.logs, logs::view))
            .surface()
            .radius(Corner::Panel)
            .border(1.0, palette().outline)
            .clip_content()
            .fill(),
    )
    .padding(Inset::edges(
        Space::NONE,
        Space::WIDE,
        Space::WIDE,
        Space::WIDE,
    ))
    .fill()
    .any()
}

pub(crate) fn view(manager: &Manager) -> Element {
    let Some(details) = &manager.details else {
        return status_page(MaterialSymbol::SPORTS_ESPORTS, tr!("windows.details.none"))
            .fill()
            .any();
    };
    let Some(header) = header(manager, details) else {
        return status_page(MaterialSymbol::SPORTS_ESPORTS, tr!("windows.details.none"))
            .fill()
            .any();
    };
    let prefix_name = manager.prefix_name(&details.prefix.id);
    let body = match details.tab {
        Tab::Log => log_tab(),
        Tab::Settings => settings_tab(manager, details),
        Tab::Prefix => scrollable(
            container(prefix::view(&details.prefix, &prefix_name))
                .padding(Inset::edges(
                    Space::NONE,
                    Space::WIDE,
                    Space::WIDE,
                    Space::WIDE,
                ))
                .max_width(CONTENT)
                .fill_width(),
        )
        .fill()
        .any(),
        Tab::Dependencies => container(dependencies::view(&details.deps))
            .padding(Inset::edges(
                Space::NONE,
                Space::WIDE,
                Space::WIDE,
                Space::WIDE,
            ))
            .max_width(CONTENT)
            .fill()
            .any(),
    };
    column! {
        header;
        container(
            segmented(Tab::ALL.iter().position(|tab| *tab == details.tab).unwrap_or_default())
                .segments(Tab::ALL.map(Tab::label))
                .on_select(Manager::set_tab)
                .width(Length::px(520.0)),
        )
        .padding(Inset::xy(Space::WIDE, Space::NONE));
        page_stack(details.tab as usize, body).grow(1.0).fill_width();
    }
    .gap(Space::NORMAL)
    .fill()
    .any()
}
