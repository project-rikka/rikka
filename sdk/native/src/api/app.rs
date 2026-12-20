use std::path::PathBuf;
use std::sync::Arc;

use crate::application::Services;
pub(crate) use crate::application::{Activation, App, RunningApp};
use crate::credentials::Credentials;
use crate::error;
use crate::ffi;
use crate::handlers::Callback;
use crate::localization;
use crate::settings::Settings;
use crate::values;
use crate::window::{Window, WindowBuilder};

pub(crate) fn app_new(id: &str) -> App {
    App::new(Services::bare(id))
}

pub(crate) fn app_new_manifest(manifest: &str) -> App {
    App::new(Services::from_manifest(manifest))
}

pub(crate) fn app_on_activate(app: &mut App, callback: Callback<ffi::ActivationFn>) {
    app.on_activate(callback);
}

pub(crate) fn app_set_keep_running(app: &mut App, keep: bool) {
    app.set_keep_running(keep);
}

pub(crate) fn app_add_window(app: &mut App, window: WindowBuilder) {
    app.add_window(window);
}

pub(crate) fn app_add_catalog(_: &mut App, name: &str, text: &str) {
    localization::add_catalog(name, text);
}

pub(crate) fn app_add_catalog_folder(_: &mut App, path: &str) {
    localization::add_catalog_folder(path);
}

pub(crate) fn app_settings(app: &mut App) -> Arc<Settings> {
    Arc::clone(app.services().settings())
}

pub(crate) fn app_credentials(app: &mut App) -> Arc<Credentials> {
    Arc::clone(app.services().credentials())
}

pub(crate) fn app_data_folder(app: &mut App) -> String {
    folder(rikka_dirs::data_home(), app.services().id())
}

pub(crate) fn app_cache_folder(app: &mut App) -> String {
    folder(rikka_dirs::cache_home(), app.services().id())
}

pub(crate) fn app_state_folder(app: &mut App) -> String {
    folder(rikka_dirs::state_home(), app.services().id())
}

pub(crate) fn app_run(app: App) -> ffi::Status {
    match app.run() {
        Ok(()) => ffi::Status::Ok,
        Err(failure) => error::fail(error::app_status(&failure), failure),
    }
}

pub(crate) fn quit() {
    rikka_app::quit();
}

pub(crate) fn activation_kind(activation: &mut Activation) -> ffi::ActivationTrigger {
    activation.kind()
}

pub(crate) fn activation_is_first(activation: &mut Activation) -> bool {
    activation.is_first()
}

pub(crate) fn activation_argument_count(activation: &mut Activation) -> usize {
    activation.arguments().len()
}

pub(crate) fn activation_argument(activation: &mut Activation, index: usize) -> String {
    values::indexed(activation.arguments(), index, "argument").clone()
}

pub(crate) fn activation_file_count(activation: &mut Activation) -> usize {
    activation.files().len()
}

pub(crate) fn activation_file(activation: &mut Activation, index: usize) -> String {
    values::indexed(activation.files(), index, "file").clone()
}

pub(crate) fn activation_uri(activation: &mut Activation) -> String {
    activation.uri().to_owned()
}

pub(crate) fn activation_action(activation: &mut Activation) -> String {
    activation.action().to_owned()
}

pub(crate) fn activation_working_directory(activation: &mut Activation) -> String {
    activation.working_directory().to_owned()
}

pub(crate) fn running_app_open_window(app: &mut RunningApp, window: WindowBuilder) {
    app.open_window(window);
}

pub(crate) fn running_app_window_count(app: &mut RunningApp) -> usize {
    app.windows().len()
}

pub(crate) fn running_app_window(app: &mut RunningApp, index: usize) -> Arc<Window> {
    Arc::clone(values::indexed(app.windows(), index, "window"))
}

fn folder(base: Option<PathBuf>, id: &str) -> String {
    let Some(base) = base else {
        tracing::warn!("there is no home folder to keep {id}'s files in");
        return String::new();
    };
    let folder = base.join(id);
    if let Err(error) = rikka_dirs::ensure(&folder) {
        tracing::warn!("{error}");
    }
    folder.to_string_lossy().into_owned()
}
