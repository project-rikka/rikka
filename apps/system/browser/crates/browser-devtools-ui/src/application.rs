use std::sync::Arc;

use browser_devtools::{RegistrationForm, ServiceWorkerRegistration};
use rikka_app::prelude::*;
use serde_json::Value;

use crate::live::Live;
use crate::toolbox::Toolbox;
use crate::widgets::{code, empty, glyph, heading, sidebar_tabs};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub(crate) enum Section {
    #[default]
    Manifest,
    ServiceWorkers,
}

#[derive(State)]
pub(crate) struct ApplicationPanel {
    section: Tracked<Section>,
    manifest: Tracked<Option<Arc<Value>>>,
    workers: Tracked<Arc<Vec<RegistrationForm>>>,
    loading: Tracked<bool>,
}

impl ApplicationPanel {
    pub(crate) fn new() -> ApplicationPanel {
        ApplicationPanel {
            section: Tracked::new(Section::Manifest),
            manifest: Tracked::new(None),
            workers: Tracked::new(Arc::new(Vec::new())),
            loading: Tracked::new(false),
        }
    }

    pub(crate) fn attach(&mut self) {
        self.manifest.set(None);
    }

    pub(crate) fn shown(&mut self, live: &Live) {
        self.refresh(live);
    }

    fn refresh(&mut self, live: &Live) {
        self.loading.set(true);
        if let Some(manifest) = live.manifest() {
            live.run(
                manifest.fetch(),
                |toolbox: &mut Toolbox, manifest: Value| {
                    toolbox.application.manifest.set(Some(Arc::new(manifest)));
                    toolbox.application.loading.set(false);
                },
            );
        }
        live.run(
            live.base.root.service_worker_registrations(),
            |toolbox: &mut Toolbox, workers: Vec<RegistrationForm>| {
                toolbox.application.workers.set(Arc::new(workers));
            },
        );
    }

    fn worker_action(
        &mut self,
        live: &Live,
        actor: &browser_devtools::ActorId,
        action: WorkerAction,
    ) {
        let registration = ServiceWorkerRegistration::new(live.client(), actor.clone());
        let request = match action {
            WorkerAction::Start => crate::live::boxed(registration.start()),
            WorkerAction::Unregister => crate::live::boxed(registration.unregister()),
            WorkerAction::Push => crate::live::boxed(registration.push()),
        };
        live.run(request, |toolbox: &mut Toolbox, ()| {
            if let Some(live) = toolbox.live().cloned() {
                toolbox.application.refresh(&live);
            }
        });
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum WorkerAction {
    Start,
    Unregister,
    Push,
}

pub(crate) fn view(panel: &ApplicationPanel) -> Element {
    let tabs = [
        (Section::Manifest, tr!("devtools.application.manifest")),
        (
            Section::ServiceWorkers,
            tr!("devtools.application.service-workers"),
        ),
    ];
    let content = match *panel.section {
        Section::Manifest => manifest_view(panel),
        Section::ServiceWorkers => workers_view(panel),
    };
    column_of([
        row_of([
            sidebar_tabs(
                &tabs,
                *panel.section,
                |toolbox: &mut Toolbox, section: Section| toolbox.application.section.set(section),
            )
            .grow(1.0),
            glyph(MaterialSymbol::REFRESH)
                .on_press(|toolbox: &mut Toolbox| {
                    if let Some(live) = toolbox.live().cloned() {
                        toolbox.application.refresh(&live);
                    }
                })
                .tooltip(tr!("devtools.application.refresh")),
        ])
        .align_items(Align::Center)
        .fill_width()
        .any(),
        rule().any(),
        motion::swap(("application", *panel.section as u8), content.fill()),
    ])
    .fill()
    .any()
}

fn value_text(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        Value::Null => String::new(),
        other => other.to_string(),
    }
}

fn manifest_view(panel: &ApplicationPanel) -> Element {
    let Some(manifest) = (*panel.manifest).clone() else {
        return container(spinner().extent(Length::px(18.0)))
            .center()
            .fill()
            .any();
    };
    let data = manifest.get("manifest").filter(|data| !data.is_null());
    let errors: Vec<String> = manifest
        .get("errorMessage")
        .map(value_text)
        .into_iter()
        .filter(|error| !error.is_empty())
        .chain(
            data.and_then(|data| data.get("moz_validation"))
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(|issue| {
                    issue
                        .get("warn")
                        .or_else(|| issue.get("error"))
                        .map(value_text)
                }),
        )
        .collect();
    let Some(data) = data else {
        return empty(
            MaterialSymbol::APPS,
            tr!("devtools.application.no-manifest"),
        );
    };
    let mut lines = Vec::new();
    if !errors.is_empty() {
        lines.push(heading(tr!("devtools.application.errors")));
        for error in errors {
            lines.push(
                row_of([
                    icon(MaterialSymbol::WARNING)
                        .extent(Length::px(14.0))
                        .color(palette().warning)
                        .any(),
                    text(error).caption().any(),
                ])
                .gap(Space::TIGHT)
                .align_items(Align::Center)
                .any(),
            );
        }
    }
    lines.push(heading(tr!("devtools.application.identity")));
    for name in [
        "name",
        "short_name",
        "description",
        "start_url",
        "scope",
        "display",
        "orientation",
        "theme_color",
        "background_color",
        "lang",
        "dir",
    ] {
        if let Some(value) = data.get(name).filter(|value| !value.is_null()) {
            let shown = value_text(value);
            let swatch = name
                .ends_with("color")
                .then(|| Color::parse_hex(&shown))
                .flatten()
                .map(|color| {
                    container(spacer())
                        .size(12.0, 12.0)
                        .background(color)
                        .border(1.0, palette().outline)
                        .any()
                });
            lines.push(
                row_of(
                    [
                        Some(
                            code(format!("{name}:"))
                                .color(theme().syntax().color(rikka_theme::Token::Property))
                                .width(Length::portion(0.3))
                                .any(),
                        ),
                        swatch,
                        Some(code(shown).grow(1.0).min_width(0.0).any()),
                    ]
                    .into_iter()
                    .flatten(),
                )
                .gap(Space::TIGHT)
                .align_items(Align::Center)
                .fill_width()
                .any(),
            );
        }
    }
    if let Some(icons) = data.get("icons").and_then(Value::as_array) {
        lines.push(heading(tr!("devtools.application.icons")));
        for icon_entry in icons {
            let source = icon_entry.get("src").map(value_text).unwrap_or_default();
            let sizes = icon_entry.get("sizes").map(value_text).unwrap_or_default();
            let purpose = icon_entry
                .get("purpose")
                .map(value_text)
                .unwrap_or_default();
            lines.push(code(format!("{sizes} {purpose} {source}")).any());
        }
    }
    let url = manifest
        .get("manifestURL")
        .or_else(|| data.get("moz_manifest_url"))
        .map(value_text)
        .unwrap_or_default();
    if !url.is_empty() {
        lines.push(heading(tr!("devtools.application.source")));
        let opened = url.clone();
        lines.push(
            button(text(url).caption())
                .ghost()
                .small()
                .on_press(move |toolbox: &mut Toolbox| toolbox.open_url(&opened))
                .any(),
        );
    }
    scrollable(
        column_of(lines)
            .gap(Space::TIGHT)
            .padding(Space::NORMAL)
            .fill_width(),
    )
    .fill()
    .any()
}

fn workers_view(panel: &ApplicationPanel) -> Element {
    let workers = Arc::clone(&panel.workers);
    if workers.is_empty() {
        return empty(
            MaterialSymbol::ENGINEERING,
            tr!("devtools.application.no-workers"),
        );
    }
    let cards = workers.iter().map(|worker| {
        let state = [
            &worker.active_worker,
            &worker.waiting_worker,
            &worker.installing_worker,
            &worker.evaluating_worker,
        ]
        .into_iter()
        .flatten()
        .find_map(|form| {
            form.get("stateText")
                .or_else(|| form.get("state"))
                .map(value_text)
        })
        .unwrap_or_default();
        let script = worker
            .active_worker
            .as_ref()
            .and_then(|form| form.get("url"))
            .map(value_text)
            .unwrap_or_else(|| worker.url.clone());
        let running = worker.active_worker.is_some();
        let (start, unregister, push) = (
            worker.actor.clone(),
            worker.actor.clone(),
            worker.actor.clone(),
        );
        container(
            column_of([
                text(worker.scope.clone()).label().semibold().any(),
                code(script).muted().any(),
                text(tr!("devtools.application.state", state = state.as_str()))
                    .caption()
                    .any(),
                row_of(
                    [
                        (!running).then(|| {
                            button(text(tr!("devtools.application.start")))
                                .secondary()
                                .small()
                                .on_press(move |toolbox: &mut Toolbox| {
                                    if let Some(live) = toolbox.live().cloned() {
                                        toolbox.application.worker_action(
                                            &live,
                                            &start,
                                            WorkerAction::Start,
                                        );
                                    }
                                })
                                .any()
                        }),
                        Some(
                            button(text(tr!("devtools.application.push")))
                                .ghost()
                                .small()
                                .on_press(move |toolbox: &mut Toolbox| {
                                    if let Some(live) = toolbox.live().cloned() {
                                        toolbox.application.worker_action(
                                            &live,
                                            &push,
                                            WorkerAction::Push,
                                        );
                                    }
                                })
                                .any(),
                        ),
                        Some(
                            button(text(tr!("devtools.application.unregister")))
                                .danger()
                                .small()
                                .on_press(move |toolbox: &mut Toolbox| {
                                    if let Some(live) = toolbox.live().cloned() {
                                        toolbox.application.worker_action(
                                            &live,
                                            &unregister,
                                            WorkerAction::Unregister,
                                        );
                                    }
                                })
                                .any(),
                        ),
                    ]
                    .into_iter()
                    .flatten(),
                )
                .gap(Space::SNUG)
                .any(),
            ])
            .gap(Space::TIGHT),
        )
        .padding(Space::NORMAL)
        .border(1.0, palette().outline)
        .radius(Corner::Item)
        .fill_width()
        .any()
    });
    scrollable(
        column_of(cards)
            .gap(Space::SNUG)
            .padding(Space::NORMAL)
            .fill_width(),
    )
    .fill()
    .any()
}
