use std::ffi::OsString;

use windows_library::AppId;

use crate::services::{Services, failed};

pub(crate) const LAUNCH_FLAG: &str = "--launch";

#[derive(Debug)]
pub(crate) enum Opening {
    Plain,
    Failed { app: String, failure: String },
}

pub(crate) fn requested_app(arguments: impl IntoIterator<Item = OsString>) -> Option<String> {
    let mut arguments = arguments.into_iter().skip(1);
    arguments.find(|argument| argument == LAUNCH_FLAG)?;
    Some(
        arguments
            .next()
            .map(|id| id.to_string_lossy().into_owned())
            .unwrap_or_default(),
    )
}

pub(crate) fn launch_headless(id: &str) -> Result<(), String> {
    let id = AppId::new(id).map_err(failed)?;
    let services = Services::open()?;
    let preferences = services.preferences.load().map_err(failed)?;
    let app = services.library.get(&id).map_err(failed)?;
    services.launch(&app, &preferences).map(|_| ())
}
