mod handlers;
mod view;

use rikka_app::prelude::*;
use windows_launch::{Capabilities, Feature, Support};
use windows_library::{App, AppId, join_command_line};
use windows_runner::Runner;
use windows_settings::{LaunchSettings, RunnerChoice};

use crate::protonfixes::Picker;

pub(crate) use view::editor;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) enum SettingsTarget {
    App(AppId),
    Preferences,
}

struct Variable {
    name: TextDocument,
    value: TextDocument,
}

pub(crate) struct SettingsForm {
    target: SettingsTarget,
    environment: Vec<Variable>,
    pub(crate) protonfixes: Picker,
    arguments: TextDocument,
    working_directory: TextDocument,
    pub(crate) error: Option<String>,
}

impl std::fmt::Debug for SettingsForm {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("SettingsForm")
            .field("target", &self.target)
            .field("variables", &self.environment.len())
            .finish_non_exhaustive()
    }
}

impl SettingsForm {
    pub(crate) fn new(
        target: SettingsTarget,
        settings: &LaunchSettings,
        app: Option<&App>,
    ) -> SettingsForm {
        SettingsForm {
            target,
            environment: settings
                .environment
                .iter()
                .map(|(name, value)| Variable {
                    name: TextDocument::new(name),
                    value: TextDocument::new(value),
                })
                .collect(),
            protonfixes: Picker::new(app.map_or("", |app| app.name.as_str())),
            arguments: TextDocument::new(
                app.map(|app| join_command_line(&app.arguments))
                    .unwrap_or_default(),
            ),
            working_directory: TextDocument::new(
                app.and_then(|app| app.working_directory.as_deref())
                    .unwrap_or_default(),
            ),
            error: None,
        }
    }
}

pub(crate) struct Context<'a> {
    pub(crate) settings: &'a LaunchSettings,
    pub(crate) runners: &'a [Runner],
    pub(crate) default_runner: &'a RunnerChoice,
    pub(crate) capabilities: Option<&'a Capabilities>,
    pub(crate) umu_failure: Option<&'a str>,
}

impl Context<'_> {
    fn support(&self, feature: Feature) -> Option<&Support> {
        self.capabilities
            .map(|capabilities| capabilities.support(feature))
    }

    fn allows(&self, feature: Feature) -> bool {
        self.support(feature)
            .is_none_or(|support| *support == Support::Available)
    }
}
