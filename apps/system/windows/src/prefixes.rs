use std::collections::HashMap;
use std::ffi::OsString;
use std::rc::Rc;

use rikka_app::prelude::*;
use rikka_ui::hash_of;
use rikka_widgets::{column, row};
use windows_launch::Target;
use windows_library::AppId;
use windows_prefix::{Entry, Prefix, PrefixId};
use windows_settings::{LaunchSettings, RunnerChoice};

use crate::load::loading_with;
use crate::manager::{Confirm, Manager, STAGE};
use crate::services::{Outcome, Services, failed, open_path, tool_label};
use crate::widgets::{disk_size, failure, labelled};

const SHEET: f32 = 420.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Tool {
    Registry,
    TaskManager,
    CommandPrompt,
}

const TOOLS: [Tool; 3] = [Tool::Registry, Tool::TaskManager, Tool::CommandPrompt];

impl Tool {
    fn program(self) -> &'static str {
        match self {
            Tool::Registry => "regedit.exe",
            Tool::TaskManager => "taskmgr.exe",
            Tool::CommandPrompt => "cmd.exe",
        }
    }

    fn arguments(self) -> Vec<OsString> {
        match self {
            Tool::CommandPrompt => ["/c", "start", "cmd.exe"].map(OsString::from).to_vec(),
            Tool::Registry | Tool::TaskManager => Vec::new(),
        }
    }

    fn label(self) -> Label {
        match self {
            Tool::Registry => tr!("windows.prefixes.tool-regedit"),
            Tool::TaskManager => tr!("windows.prefixes.tool-taskmgr"),
            Tool::CommandPrompt => tr!("windows.prefixes.tool-cmd"),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Work {
    Stopping,
    Running(Tool),
    Deleting,
}

#[derive(Default)]
pub(crate) struct PrefixesPage {
    renaming: Option<(PrefixId, TextDocument)>,
    creating: Option<TextDocument>,
    preparing_new: bool,
    work: HashMap<PrefixId, Work>,
    errors: HashMap<PrefixId, String>,
    pub(crate) unreadable: Vec<String>,
    error: Option<String>,
}

impl std::fmt::Debug for PrefixesPage {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("PrefixesPage")
            .field("work", &self.work)
            .finish_non_exhaustive()
    }
}

#[derive(Clone, Debug, PartialEq)]
struct Line {
    id: PrefixId,
    name: String,
    root: std::path::PathBuf,
    apps: Vec<String>,
    running: bool,
    work: Option<Work>,
    error: Option<String>,
}

fn prefix_toolchain(
    services: &Services,
    prefix: &Prefix,
    preferences: &windows_library::Preferences,
) -> Outcome<crate::services::Toolchain> {
    let choice = prefix
        .metadata()
        .map_err(failed)?
        .runner
        .map_or(RunnerChoice::Default, RunnerChoice::Named);
    services
        .toolchain(&choice, preferences)
        .or_else(|_| services.toolchain(&RunnerChoice::Default, preferences))
}

impl Manager {
    fn begin_work(&mut self, id: &PrefixId, work: Work) -> bool {
        if self.prefixes_page.work.contains_key(id) {
            return false;
        }
        self.prefixes_page.errors.remove(id);
        self.prefixes_page.work.insert(id.clone(), work);
        true
    }

    fn end_work(&mut self, id: &PrefixId, result: Outcome<()>) {
        self.prefixes_page.work.remove(id);
        if let Err(error) = result {
            self.prefixes_page.errors.insert(id.clone(), error);
        }
    }

    fn open_drive_c(&mut self, id: PrefixId) {
        let Some(services) = self.services() else {
            return;
        };
        spawn_blocking(
            move || {
                let prefix = services.prefixes.get(&id).map_err(failed)?;
                open_path(&prefix.drive_c())
                    .map(|()| id)
                    .map_err(|error| error.to_string())
            },
            |manager: &mut Manager, opened: Outcome<PrefixId>| {
                if let Err(error) = opened {
                    manager.prefixes_page.error = Some(error);
                }
            },
        );
    }

    fn stop_prefix(&mut self, id: PrefixId) {
        let Some(services) = self.services() else {
            return;
        };
        if !self.begin_work(&id, Work::Stopping) {
            return;
        }
        let preferences = self.preferences.clone();
        let stopped = id.clone();
        spawn_blocking(
            move || {
                let launcher = services.launcher()?;
                let prefix = services.prefixes.get(&stopped).map_err(failed)?;
                let toolchain = prefix_toolchain(&services, &prefix, &preferences)?;
                launcher.stop(&toolchain.setup(&prefix)).map_err(failed)
            },
            move |manager: &mut Manager, result: Outcome<()>| manager.end_work(&id, result),
        );
    }

    fn run_tool(&mut self, id: PrefixId, tool: Tool) {
        let Some(services) = self.services() else {
            return;
        };
        if !self.begin_work(&id, Work::Running(tool)) {
            return;
        }
        let preferences = self.preferences.clone();
        let used = id.clone();
        spawn_blocking(
            move || {
                let launcher = services.launcher()?;
                let prefix = services.prefixes.get(&used).map_err(failed)?;
                let toolchain = prefix_toolchain(&services, &prefix, &preferences)?;
                launcher
                    .run_tool(
                        &toolchain.setup(&prefix),
                        Target::Prefix {
                            windows_path: tool.program().to_owned(),
                        },
                        tool.arguments(),
                        LaunchSettings::default(),
                        &tool_label("tool", &prefix)?,
                    )
                    .map(|_| ())
                    .map_err(failed)
            },
            move |manager: &mut Manager, result: Outcome<()>| manager.end_work(&id, result),
        );
    }

    fn begin_rename(&mut self, id: PrefixId) {
        let name = self.prefix_name(&id);
        self.prefixes_page.renaming = Some((id, TextDocument::new(&name)));
    }

    fn cancel_rename(&mut self) {
        self.prefixes_page.renaming = None;
    }

    fn commit_rename(&mut self) {
        let Some((id, name)) = self.prefixes_page.renaming.take() else {
            return;
        };
        let name = name.text().trim().to_owned();
        let Some(services) = self.services() else {
            return;
        };
        spawn_blocking(
            move || {
                let prefix = services.prefixes.get(&id).map_err(failed)?;
                prefix
                    .rename(&name)
                    .map(|()| id)
                    .map_err(|error| error.to_string())
            },
            |manager: &mut Manager, renamed: Outcome<PrefixId>| match renamed {
                Ok(_) => manager.reload_prefixes(),
                Err(error) => manager.prefixes_page.error = Some(error),
            },
        );
    }

    fn begin_create(&mut self) {
        self.prefixes_page.creating = Some(TextDocument::new(""));
    }

    fn cancel_create(&mut self) {
        self.prefixes_page.creating = None;
    }

    fn commit_create(&mut self) {
        let Some(name) = self.prefixes_page.creating.take() else {
            return;
        };
        let name = name.text().trim().to_owned();
        let Some(services) = self.services() else {
            return;
        };
        let preferences = self.preferences.clone();
        self.prefixes_page.preparing_new = true;
        self.prefixes_page.error = None;
        spawn_blocking(
            move || services.create_prefix(&name, &preferences).map(|_| ()),
            |manager: &mut Manager, created: Outcome<()>| {
                motion::reshape();
                manager.prefixes_page.preparing_new = false;
                if let Err(error) = created {
                    manager.prefixes_page.error = Some(error);
                }
                manager.reload_prefixes();
            },
        );
    }

    fn ask_delete_prefix(&mut self, id: PrefixId) {
        if self.sessions.is_prefix_running(&id) {
            self.prefixes_page
                .errors
                .insert(id, tr!("windows.prefixes.running").to_string());
            return;
        }
        let apps = self
            .apps
            .ready()
            .map(|apps| {
                apps.iter()
                    .filter(|app| app.prefix == id)
                    .map(|app| (app.id.clone(), app.name.clone()))
                    .collect()
            })
            .unwrap_or_default();
        let name = self.prefix_name(&id);
        self.ask(Confirm::DeletePrefix {
            prefix: id,
            name,
            apps,
        });
    }

    pub(crate) fn delete_prefix(&mut self, id: PrefixId, apps: Vec<(AppId, String)>) {
        let Some(services) = self.services() else {
            return;
        };
        if !self.begin_work(&id, Work::Deleting) {
            return;
        }
        let deleted = id.clone();
        spawn_blocking(
            move || {
                for (app, _) in &apps {
                    services.library.remove(app).map_err(failed)?;
                    services.icons.remove(app).map_err(failed)?;
                    services.entries.remove(app).map_err(failed)?;
                }
                services.prefixes.delete(&deleted).map_err(failed)
            },
            move |manager: &mut Manager, result: Outcome<()>| {
                motion::reshape();
                manager.end_work(&id, result);
                manager.reload_prefixes();
                manager.reload_apps();
            },
        );
    }

    fn lines(&self, entries: &[Entry]) -> Vec<Line> {
        entries
            .iter()
            .map(|entry| {
                let id = entry.prefix.id().clone();
                Line {
                    name: entry.metadata.name.clone(),
                    root: entry.prefix.root().to_path_buf(),
                    apps: self
                        .apps
                        .ready()
                        .map(|apps| {
                            apps.iter()
                                .filter(|app| app.prefix == id)
                                .map(|app| app.name.clone())
                                .collect()
                        })
                        .unwrap_or_default(),
                    running: self.sessions.is_prefix_running(&id),
                    work: self.prefixes_page.work.get(&id).cloned(),
                    error: self.prefixes_page.errors.get(&id).cloned(),
                    id,
                }
            })
            .collect()
    }
}

fn line_menu(id: &PrefixId, running: bool) -> Vec<MenuItem> {
    let renamed = id.clone();
    let opened = id.clone();
    let stopped = id.clone();
    let deleted = id.clone();
    let tools = TOOLS.map(|tool| {
        let used = id.clone();
        menu_item(tool.label())
            .on_press(move |manager: &mut Manager| manager.run_tool(used.clone(), tool))
    });
    vec![
        menu_item(tr!("windows.prefixes.rename"))
            .icon(MaterialSymbol::EDIT)
            .on_press(move |manager: &mut Manager| manager.begin_rename(renamed.clone())),
        menu_item(tr!("windows.prefixes.open-drive"))
            .icon(MaterialSymbol::FOLDER_OPEN)
            .on_press(move |manager: &mut Manager| manager.open_drive_c(opened.clone())),
        menu_item(tr!("windows.prefixes.tools"))
            .icon(MaterialSymbol::BUILD)
            .submenu(true)
            .items(tools),
        menu_item(tr!("windows.prefixes.stop"))
            .icon(MaterialSymbol::STOP)
            .on_press(move |manager: &mut Manager| manager.stop_prefix(stopped.clone())),
        menu_separator(),
        menu_item(tr!("windows.action.delete"))
            .icon(MaterialSymbol::DELETE)
            .enabled(!running)
            .on_press(move |manager: &mut Manager| manager.ask_delete_prefix(deleted.clone())),
    ]
}

fn work_label(work: &Work) -> Label {
    match work {
        Work::Stopping => tr!("windows.prefixes.stopping"),
        Work::Running(tool) => tr!(
            "windows.prefixes.running-tool",
            tool = tool.label().to_string().as_str()
        ),
        Work::Deleting => tr!("windows.prefixes.deleting"),
    }
}

fn line(line: &Line) -> Element {
    let menued = line.id.clone();
    let running = line.running;
    let apps = match line.apps.len() {
        0 => tr!("windows.prefixes.no-apps"),
        _ => tr!(
            "windows.prefixes.apps",
            apps = line.apps.join(", ").as_str()
        ),
    };
    container(
        column! {
            row! {
                icon(MaterialSymbol::FOLDER_MANAGED).extent(Length::px(22.0)).color(palette().text_muted);
                column! {
                    row! {
                        text(line.name.clone()).label().semibold().no_wrap();
                        if running {
                            badge(tr!("windows.run.running")).tint(palette().success);
                        }
                    }
                    .gap(Space::SNUG)
                    .align_items(Align::Center);
                    row! {
                        text(apps).caption().muted().no_wrap().grow(1.0).min_width(0.0);
                        disk_size(&line.root);
                    }
                    .gap(Space::NORMAL)
                    .fill_width();
                }
                .gap(Space::HAIR)
                .grow(1.0)
                .min_width(0.0);
                line.work.as_ref().map(|work| {
                    row! {
                        spinner().extent(Length::px(14.0));
                        text(work_label(work)).caption().muted().no_wrap();
                    }
                    .gap(Space::TIGHT)
                    .align_items(Align::Center)
                });
                menu_button(
                    icon(MaterialSymbol::MORE_VERT).extent(Length::px(18.0)),
                    move |_: &mut Manager| line_menu(&menued, running),
                )
                .ghost()
                .icon_only()
                .align_end();
            }
            .gap(Space::NORMAL)
            .align_items(Align::Center)
            .fill_width();
            line.error.as_ref().map(|error| text(error.clone()).caption().color(palette().danger).fill_width());
        }
        .gap(Space::TIGHT)
        .fill_width(),
    )
    .padding(Inset::xy(Space::NORMAL, Space::SNUG))
    .surface()
    .radius(Corner::Panel)
    .fill_width()
    .any()
}

pub(crate) fn view(manager: &Manager) -> Element {
    let header = row! {
        column! {
            text(tr!("windows.prefixes.title")).title().bold();
            text(tr!("windows.prefixes.subtitle")).caption().muted();
        }
        .gap(Space::HAIR)
        .grow(1.0);
        button(labelled(MaterialSymbol::ADD, tr!("windows.prefixes.new")))
            .secondary()
            .loading(manager.prefixes_page.preparing_new)
            .on_press(Manager::begin_create);
    }
    .gap(Space::SNUG)
    .align_items(Align::Center)
    .padding(Inset::edges(
        Space::WIDE,
        Space::WIDE,
        Space::NORMAL,
        Space::WIDE,
    ))
    .fill_width();
    let body = loading_with(&manager.prefixes, |entries| {
        let lines: Rc<[Line]> = manager.lines(entries).into();
        match lines.is_empty() {
            true => (
                false,
                status_page(
                    MaterialSymbol::FOLDER_MANAGED,
                    tr!("windows.prefixes.empty"),
                )
                .fill_width()
                .any(),
            ),
            false => {
                let named = Rc::clone(&lines);
                (
                    true,
                    lazy_column(lines.len(), move |slot| line(&lines[slot.index]))
                        .gap(Space::SNUG)
                        .named(move |at| hash_of(&named[at].id))
                        .padding(Inset::edges(
                            Space::NONE,
                            Space::WIDE,
                            Space::WIDE,
                            Space::WIDE,
                        ))
                        .fill()
                        .any(),
                )
            }
        }
    });
    column! {
        header;
        container(
            column! {
                failure("prefixes-error", manager.prefixes_page.error.as_deref());
                column_of(manager.prefixes_page.unreadable.iter().map(|reason| {
                    text(tr!("windows.prefixes.unreadable", reason = reason.as_str())).caption().color(palette().warning).fill_width().any()
                }))
                .fill_width();
            }
            .fill_width(),
        )
        .padding(Inset::xy(Space::WIDE, Space::NONE))
        .fill_width();
        container(body).grow(1.0).fill_width();
    }
    .gap(Space::SNUG)
    .fill()
    .any()
}

fn name_sheet(
    title: Label,
    document: &TextDocument,
    action: Label,
    cancel: fn(&mut Manager),
    commit: fn(&mut Manager),
    key: &'static str,
) -> Vec<Element> {
    sheet(
        column! {
            text(title).label().semibold();
            text_field(document)
                .placeholder(tr!("windows.prefixes.name"))
                .autofocus(true)
                .on_change(|| {})
                .on_submit(commit)
                .fill_width();
            row! {
                spacer().grow(1.0);
                button(text(tr!("windows.action.cancel"))).ghost().on_press(cancel);
                button(text(action))
                    .primary()
                    .enabled(!document.text().trim().is_empty())
                    .on_press(commit);
            }
            .gap(Space::SNUG)
            .align_items(Align::Center)
            .fill_width();
        }
        .gap(Space::ROOMY)
        .padding(20.0)
        .fill_width(),
    )
    .width(SHEET)
    .on_dismiss(cancel)
    .keyed(key)
    .centered_on(STAGE)
    .with_scrim()
}

pub(crate) fn sheets(manager: &Manager) -> Vec<Element> {
    let mut sheets = Vec::new();
    if let Some((_, name)) = &manager.prefixes_page.renaming {
        sheets.extend(name_sheet(
            tr!("windows.prefixes.rename"),
            name,
            tr!("windows.action.save"),
            Manager::cancel_rename,
            Manager::commit_rename,
            "windows-rename-prefix",
        ));
    }
    if let Some(name) = &manager.prefixes_page.creating {
        sheets.extend(name_sheet(
            tr!("windows.prefixes.new"),
            name,
            tr!("windows.action.create"),
            Manager::cancel_create,
            Manager::commit_create,
            "windows-new-prefix",
        ));
    }
    sheets
}
