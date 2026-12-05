use std::sync::Arc;

use rikka_app::prelude::*;
use rikka_widgets::{column, row};
use windows_umu_database::{Database, Query, Source, Suggestion};

use crate::load::Load;
use crate::manager::Manager;
use crate::services::failed;
use crate::settings_form::SettingsTarget;

const SUGGESTIONS: usize = 6;

#[derive(Debug, Default)]
pub(crate) struct Umu {
    database: Option<Load<Arc<Database>>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Site {
    Details,
    Adding,
}

pub(crate) struct Picker {
    pub(crate) query: TextDocument,
    suggestions: Vec<Suggestion>,
}

impl Picker {
    pub(crate) fn new(query: &str) -> Picker {
        Picker {
            query: TextDocument::new(query),
            suggestions: Vec::new(),
        }
    }
}

impl std::fmt::Debug for Picker {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Picker")
            .field("suggestions", &self.suggestions.len())
            .finish_non_exhaustive()
    }
}

impl Manager {
    pub(crate) fn umu_database(&mut self) -> Option<Arc<Database>> {
        match &self.umu.database {
            Some(Load::Ready(database)) => return Some(Arc::clone(database)),
            Some(Load::Loading) => return None,
            Some(Load::Failed(_)) | None => {}
        }
        self.umu.database = Some(Load::Loading);
        spawn_blocking(
            || {
                let source = Source::new().map_err(failed)?;
                source
                    .refresh()
                    .map(|synced| Arc::new(synced.database))
                    .map_err(failed)
            },
            |manager: &mut Manager, loaded: Result<Arc<Database>, String>| {
                manager.umu.database = Some(Load::from_result(loaded));
                if manager
                    .umu
                    .database
                    .as_ref()
                    .and_then(Load::ready)
                    .is_some()
                {
                    manager.search_protonfixes(Site::Details);
                    manager.search_protonfixes(Site::Adding);
                    manager.suggest_for_adding();
                }
            },
        );
        None
    }

    pub(crate) fn umu_failure(&self) -> Option<&str> {
        match &self.umu.database {
            Some(Load::Failed(error)) => Some(error),
            _ => None,
        }
    }

    fn picker_mut(&mut self, site: Site) -> Option<&mut Picker> {
        match site {
            Site::Details => self
                .details
                .as_mut()
                .map(|details| &mut details.form.protonfixes),
            Site::Adding => self.adding.as_mut().map(|adding| &mut adding.protonfixes),
        }
    }

    pub(crate) fn search_protonfixes(&mut self, site: Site) {
        let Some(query) = self
            .picker_mut(site)
            .map(|picker| picker.query.text().trim().to_owned())
        else {
            return;
        };
        if query.is_empty() {
            if let Some(picker) = self.picker_mut(site) {
                picker.suggestions.clear();
            }
            return;
        }
        let Some(database) = self.umu_database() else {
            return;
        };
        spawn_blocking_keyed(
            ("windows-umu-search", site),
            move || database.suggest(&Query::new(query).with_limit(SUGGESTIONS)),
            move |manager: &mut Manager, suggestions: Vec<Suggestion>| {
                if let Some(picker) = manager.picker_mut(site) {
                    picker.suggestions = suggestions;
                }
            },
        );
    }

    fn choose_protonfixes(&mut self, site: Site, id: Option<String>) {
        match site {
            Site::Details => {
                if let Some(app) = self.details.as_ref().map(|details| details.app.clone()) {
                    self.change_settings(SettingsTarget::App(app), move |settings| {
                        settings.protonfixes = id;
                    });
                }
            }
            Site::Adding => {
                if let Some(adding) = &mut self.adding {
                    adding.protonfixes_id = id;
                }
            }
        }
    }
}

pub(crate) fn picker(
    site: Site,
    picker: &Picker,
    chosen: Option<&str>,
    failure: Option<&str>,
    enabled: bool,
) -> Element {
    let typed = picker.query.text().trim().to_owned();
    let current = match chosen {
        Some(id) => motion::swap(
            ("chosen", id.to_owned()),
            row! {
                badge(id.to_owned()).symbol(MaterialSymbol::VERIFIED).tint(palette().accent);
                button(text(tr!("windows.protonfixes.clear")))
                    .ghost()
                    .small()
                    .enabled(enabled)
                    .on_press(move |manager: &mut Manager| manager.choose_protonfixes(site, None));
            }
            .gap(Space::SNUG)
            .align_items(Align::Center),
        ),
        None => motion::swap(
            "none",
            text(tr!("windows.protonfixes.none")).caption().muted(),
        ),
    };
    let rows: Vec<Element> = picker
        .suggestions
        .iter()
        .map(|suggestion| {
            let id = suggestion.record.umu_id.as_str().to_owned();
            let chosen_id = id.clone();
            button(
                row! {
                    column! {
                        text(suggestion.record.title.clone()).label().no_wrap();
                        text(tr!(
                            "windows.protonfixes.record",
                            store = suggestion.record.store.as_str(),
                            id = id.as_str()
                        ))
                        .caption()
                        .muted()
                        .no_wrap();
                    }
                    .gap(Space::HAIR)
                    .grow(1.0)
                    .min_width(0.0);
                    if suggestion.score.is_confident() {
                        badge(tr!("windows.protonfixes.likely")).tint(palette().success);
                    }
                }
                .gap(Space::SNUG)
                .align_items(Align::Center)
                .fill_width(),
            )
            .ghost()
            .enabled(enabled)
            .on_press(move |manager: &mut Manager| {
                manager.choose_protonfixes(site, Some(chosen_id.clone()));
            })
            .fill_width()
            .build()
            .keyed(id)
        })
        .collect();
    let manual = (!typed.is_empty() && is_umu_id(&typed)).then(|| {
        let id = typed.clone();
        button(text(tr!("windows.protonfixes.use", id = typed.as_str())))
            .secondary()
            .small()
            .enabled(enabled)
            .on_press(move |manager: &mut Manager| {
                manager.choose_protonfixes(site, Some(id.clone()))
            })
    });
    column! {
        current;
        search_field(&picker.query)
            .placeholder(tr!("windows.protonfixes.search"))
            .enabled(enabled)
            .on_change(move |manager: &mut Manager| manager.search_protonfixes(site))
            .fill_width();
        manual;
        column_of(rows).gap(Space::HAIR).fill_width();
        failure.map(|failure| {
            text(tr!("windows.protonfixes.unavailable", reason = failure)).caption().color(palette().danger).fill_width()
        });
    }
    .gap(Space::SNUG)
    .fill_width()
    .any()
}

fn is_umu_id(text: &str) -> bool {
    text.starts_with("umu-")
        && text.len() > 4
        && text[4..].chars().all(|character| {
            character.is_ascii_alphanumeric() || character == '-' || character == '_'
        })
}
