use std::collections::BTreeMap;

use rikka_app::prelude::*;
use windows_library::{App, AppId, split_command_line};
use windows_settings::{Gamescope, LaunchSettings, MangoHud, Resolution, Sharpness};

use super::{SettingsForm, SettingsTarget, Variable};
use crate::manager::Manager;
use crate::services::failed;

impl Manager {
    fn form_mut(&mut self, target: &SettingsTarget) -> Option<&mut SettingsForm> {
        match target {
            SettingsTarget::Preferences => Some(&mut self.preferences_page.form),
            SettingsTarget::App(id) => self
                .details
                .as_mut()
                .filter(|details| &details.app == id)
                .map(|details| &mut details.form),
        }
    }

    pub(crate) fn change_settings(
        &mut self,
        target: SettingsTarget,
        edit: impl FnOnce(&mut LaunchSettings),
    ) {
        self.try_change_settings(target, |settings| {
            edit(settings);
            Ok(())
        });
    }

    fn try_change_settings(
        &mut self,
        target: SettingsTarget,
        edit: impl FnOnce(&mut LaunchSettings) -> windows_settings::Result<()>,
    ) {
        motion::reshape();
        let current = match &target {
            SettingsTarget::Preferences => Some(self.preferences.launch.clone()),
            SettingsTarget::App(id) => self.app(id).map(|app| app.settings.clone()),
        };
        let Some(mut settings) = current else {
            return;
        };
        let checked = edit(&mut settings).and_then(|()| settings.validate());
        if let Err(error) = checked {
            if let Some(form) = self.form_mut(&target) {
                form.error = Some(error.to_string());
            }
            return;
        }
        if let Some(form) = self.form_mut(&target) {
            form.error = None;
        }
        match target {
            SettingsTarget::Preferences => {
                self.save_preferences(move |preferences| preferences.launch = settings);
            }
            SettingsTarget::App(id) => {
                let runner_changed = self
                    .app(&id)
                    .is_some_and(|app| app.settings.runner != settings.runner);
                self.update_app(id, move |app| app.settings = settings);
                if runner_changed {
                    self.load_capabilities();
                }
            }
        }
    }

    pub(crate) fn update_app(
        &mut self,
        id: AppId,
        change: impl FnOnce(&mut App) + Clone + Send + 'static,
    ) {
        let Some(services) = self.services() else {
            return;
        };
        if let Some(app) = self
            .apps
            .ready_mut()
            .and_then(|apps| apps.iter_mut().find(|app| app.id == id))
        {
            change.clone()(app);
        }
        let target = SettingsTarget::App(id.clone());
        spawn_blocking(
            move || services.library.update(&id, change).map_err(failed),
            move |manager: &mut Manager, saved: Result<App, String>| match saved {
                Ok(app) => manager.replace_app(app),
                Err(error) => {
                    if let Some(form) = manager.form_mut(&target) {
                        form.error = Some(error);
                    }
                    manager.reload_apps();
                }
            },
        );
    }

    pub(super) fn change_gamescope(
        &mut self,
        target: SettingsTarget,
        edit: impl FnOnce(&mut Gamescope),
    ) {
        self.change_settings(target, |settings| {
            if let Some(gamescope) = settings.gamescope.as_mut() {
                edit(gamescope);
            }
        });
    }

    pub(super) fn change_overlay(
        &mut self,
        target: SettingsTarget,
        edit: impl FnOnce(&mut MangoHud),
    ) {
        self.change_settings(target, |settings| {
            if let Some(overlay) = settings.mangohud.as_mut() {
                edit(overlay);
            }
        });
    }

    pub(super) fn set_resolution(
        &mut self,
        target: SettingsTarget,
        render: bool,
        width: u32,
        height: u32,
    ) {
        self.try_change_settings(target, |settings| {
            let resolution = Resolution::new(width, height)?;
            if let Some(gamescope) = settings.gamescope.as_mut() {
                match render {
                    true => gamescope.render = Some(resolution),
                    false => gamescope.output = Some(resolution),
                }
            }
            Ok(())
        });
    }

    pub(super) fn set_sharpness(&mut self, target: SettingsTarget, value: f32) {
        self.try_change_settings(target, |settings| {
            let sharpness = Sharpness::new(value.round() as u8)?;
            if let Some(gamescope) = settings.gamescope.as_mut() {
                gamescope.sharpness = sharpness;
            }
            Ok(())
        });
    }

    pub(super) fn add_variable(&mut self, target: SettingsTarget) {
        motion::reshape();
        if let Some(form) = self.form_mut(&target) {
            form.environment.push(Variable {
                name: TextDocument::new(""),
                value: TextDocument::new(""),
            });
        }
    }

    pub(super) fn remove_variable(&mut self, target: SettingsTarget, at: usize) {
        if let Some(form) = self.form_mut(&target)
            && at < form.environment.len()
        {
            form.environment.remove(at);
        }
        self.commit_environment(target);
    }

    pub(super) fn commit_environment(&mut self, target: SettingsTarget) {
        let Some(form) = self.form_mut(&target) else {
            return;
        };
        let environment: BTreeMap<String, String> = form
            .environment
            .iter()
            .map(|variable| {
                (
                    variable.name.text().trim().to_owned(),
                    variable.value.text().to_owned(),
                )
            })
            .filter(|(name, _)| !name.is_empty())
            .collect();
        let unchanged = match &target {
            SettingsTarget::Preferences => self.preferences.launch.environment == environment,
            SettingsTarget::App(id) => self
                .app(id)
                .is_some_and(|app| app.settings.environment == environment),
        };
        if !unchanged {
            self.change_settings(target, move |settings| settings.environment = environment);
        }
    }

    pub(super) fn commit_arguments(&mut self, id: AppId) {
        let target = SettingsTarget::App(id.clone());
        let Some(form) = self.form_mut(&target) else {
            return;
        };
        let arguments = split_command_line(&form.arguments.text());
        if self.app(&id).is_some_and(|app| app.arguments != arguments) {
            self.update_app(id, move |app| app.arguments = arguments.clone());
        }
    }

    pub(super) fn commit_working_directory(&mut self, id: AppId) {
        let target = SettingsTarget::App(id.clone());
        let Some(form) = self.form_mut(&target) else {
            return;
        };
        let text = form.working_directory.text().trim().to_owned();
        let directory = (!text.is_empty()).then_some(text);
        if self
            .app(&id)
            .is_some_and(|app| app.working_directory != directory)
        {
            self.update_app(id, move |app| app.working_directory = directory.clone());
        }
    }
}
