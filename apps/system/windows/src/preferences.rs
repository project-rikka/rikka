use rikka_app::prelude::*;
use rikka_widgets::{column, row};
use windows_launch::Capabilities;
use windows_library::{Preferences, PrefixPolicy};
use windows_settings::RunnerChoice;

use crate::details::capabilities;
use crate::load::Load;
use crate::manager::Manager;
use crate::settings_form::{self, Context, SettingsForm, SettingsTarget};
use crate::widgets::failure;

const CONTENT: f32 = 860.0;
const PICKER: f32 = 260.0;

#[derive(Debug)]
pub(crate) struct PreferencesPage {
    pub(crate) form: SettingsForm,
    capabilities: Load<Capabilities>,
}

impl PreferencesPage {
    pub(crate) fn new(preferences: &Preferences) -> PreferencesPage {
        PreferencesPage {
            form: SettingsForm::new(SettingsTarget::Preferences, &preferences.launch, None),
            capabilities: Load::Loading,
        }
    }
}

impl Manager {
    pub(crate) fn load_template_capabilities(&mut self) {
        let Some(services) = self.services() else {
            return;
        };
        let choice = self.preferences.launch.runner.clone();
        spawn_blocking_keyed(
            "windows-template-capabilities",
            move || capabilities(&services, &choice, &RunnerChoice::Default),
            |manager: &mut Manager, found: Result<Capabilities, String>| {
                manager.preferences_page.capabilities = Load::from_result(found);
            },
        );
    }

    fn set_prefix_policy(&mut self, at: usize) {
        motion::reshape();
        let first = self
            .prefix_entries()
            .first()
            .map(|entry| entry.prefix.id().clone());
        let policy = match (at, first) {
            (1, Some(prefix)) => PrefixPolicy::Shared { prefix },
            _ => PrefixPolicy::Own,
        };
        self.save_preferences(move |preferences| preferences.prefix = policy);
    }

    fn set_shared_prefix(&mut self, at: usize) {
        let Some(prefix) = self
            .prefix_entries()
            .get(at)
            .map(|entry| entry.prefix.id().clone())
        else {
            return;
        };
        self.save_preferences(move |preferences| {
            preferences.prefix = PrefixPolicy::Shared { prefix }
        });
    }

    fn set_desktop_entries(&mut self, on: bool) {
        self.save_preferences(move |preferences| preferences.desktop_entries = on);
    }
}

pub(crate) fn view(manager: &Manager) -> Element {
    let preferences = &manager.preferences;
    let entries = manager.prefix_entries();
    let shared = match &preferences.prefix {
        PrefixPolicy::Own => None,
        PrefixPolicy::Shared { prefix } => Some(prefix.clone()),
    };
    let picker = shared.as_ref().map(|prefix| {
        container(
            combo(entries.iter().position(|entry| entry.prefix.id() == prefix))
                .options(
                    entries
                        .iter()
                        .map(|entry| Label::from(entry.metadata.name.clone())),
                )
                .on_select(Manager::set_shared_prefix)
                .width(Length::px(PICKER)),
        )
        .align_x(Align::End)
        .fill_width()
    });
    let capabilities_failure = match &manager.preferences_page.capabilities {
        Load::Failed(error) => {
            Some(tr!("windows.details.capabilities", reason = error.as_str()).to_string())
        }
        Load::Loading | Load::Ready(_) => None,
    };
    let context = Context {
        settings: &preferences.launch,
        runners: manager.installed_runners(),
        default_runner: &RunnerChoice::Default,
        capabilities: manager.preferences_page.capabilities.ready(),
        umu_failure: None,
    };
    let header = column! {
        text(tr!("windows.preferences.title")).title().bold();
        text(tr!("windows.preferences.subtitle")).caption().muted();
    }
    .gap(Space::HAIR)
    .padding(Inset::edges(
        Space::WIDE,
        Space::WIDE,
        Space::NORMAL,
        Space::WIDE,
    ))
    .fill_width();
    column! {
        header;
        scrollable(
            column! {
                section(
                    tr!("windows.preferences.new-apps"),
                    column! {
                        field(
                            tr!("windows.preferences.prefix-policy"),
                            segmented(usize::from(shared.is_some()))
                                .segments([tr!("windows.preferences.prefix-own"), tr!("windows.preferences.prefix-shared")])
                                .enabled(!entries.is_empty() || shared.is_some())
                                .on_select(Manager::set_prefix_policy)
                                .width(Length::px(PICKER)),
                        );
                        collapsible(picker).lead(Space::SNUG).fill_width();
                        field(
                            tr!("windows.preferences.desktop-entries"),
                            switch(preferences.desktop_entries).on_toggle(Manager::set_desktop_entries),
                        );
                    }
                    .gap(Space::NORMAL)
                    .fill_width(),
                );
                row! {
                    text(tr!("windows.preferences.template")).heading().semibold();
                }
                .padding(Inset::edges(Space::SNUG, Space::NONE, Space::NONE, Space::NONE));
                text(tr!("windows.preferences.template-about")).caption().muted().fill_width();
                failure("template-capabilities", capabilities_failure.as_deref());
                settings_form::editor(&context, &manager.preferences_page.form);
            }
            .gap(Space::NORMAL)
            .padding(Inset::edges(Space::NONE, Space::WIDE, Space::WIDE, Space::WIDE))
            .max_width(CONTENT)
            .fill_width(),
        )
        .grow(1.0)
        .fill_width();
    }
    .fill()
    .any()
}
