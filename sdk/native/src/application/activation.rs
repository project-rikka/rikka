use std::cell::Cell;
use std::sync::Arc;

use rikka_app::LaunchRequest;
use rikka_app_manifest::LaunchFlag;

use crate::abi;
use crate::ffi;
use crate::handlers::Callback;
use crate::window::{self, Window, WindowBuilder};

use super::app_thread;

#[derive(Debug)]
pub(crate) struct Activation {
    kind: ffi::ActivationTrigger,
    is_first: bool,
    arguments: Vec<String>,
    files: Vec<String>,
    uri: String,
    action: String,
    working_directory: String,
}

impl Activation {
    fn new(request: &LaunchRequest, is_first: bool) -> Activation {
        let mut action = request.action().map(str::to_owned);
        let mut startup = false;
        let mut arguments = Vec::new();
        for argument in request.arguments() {
            let text = argument.to_string_lossy();
            match LaunchFlag::parse(&text) {
                Some(LaunchFlag::Action(id)) => action = Some(id.to_owned()),
                Some(LaunchFlag::Startup) => startup = true,
                Some(LaunchFlag::Service) => {}
                None => arguments.push(text.into_owned()),
            }
        }
        let files: Vec<String> = request
            .paths()
            .iter()
            .map(|path| path.to_string_lossy().into_owned())
            .collect();
        let uri = request
            .uris()
            .iter()
            .find(|uri| rikka_open::uri_to_path(uri).is_none())
            .cloned();
        let kind = match (&action, &uri) {
            (Some(_), _) => ffi::ActivationTrigger::Action,
            (None, Some(_)) => ffi::ActivationTrigger::Uri,
            (None, None) if !files.is_empty() => ffi::ActivationTrigger::Files,
            (None, None) if startup => ffi::ActivationTrigger::Startup,
            (None, None) => ffi::ActivationTrigger::Launch,
        };
        Activation {
            kind,
            is_first,
            arguments,
            files,
            uri: uri.unwrap_or_default(),
            action: action.unwrap_or_default(),
            working_directory: request
                .cwd()
                .map(|cwd| cwd.to_string_lossy().into_owned())
                .unwrap_or_default(),
        }
    }

    pub(crate) fn kind(&self) -> ffi::ActivationTrigger {
        self.kind
    }

    pub(crate) fn is_first(&self) -> bool {
        self.is_first
    }

    pub(crate) fn arguments(&self) -> &[String] {
        &self.arguments
    }

    pub(crate) fn files(&self) -> &[String] {
        &self.files
    }

    pub(crate) fn uri(&self) -> &str {
        &self.uri
    }

    pub(crate) fn action(&self) -> &str {
        &self.action
    }

    pub(crate) fn working_directory(&self) -> &str {
        &self.working_directory
    }
}

#[derive(Debug)]
pub(crate) struct RunningApp {
    windows: Vec<Arc<Window>>,
}

impl RunningApp {
    fn new() -> RunningApp {
        RunningApp {
            windows: window::open_windows(),
        }
    }

    pub(crate) fn open_window(&mut self, window: WindowBuilder) {
        rikka_app::open_window(window.into_window());
    }

    pub(crate) fn windows(&self) -> &[Arc<Window>] {
        &self.windows
    }
}

pub(super) struct Activator {
    callback: Option<Callback<ffi::ActivationFn>>,
    declared: Vec<WindowBuilder>,
    first: Cell<bool>,
}

impl Activator {
    pub(super) fn new(
        callback: Option<Callback<ffi::ActivationFn>>,
        declared: Vec<WindowBuilder>,
    ) -> Activator {
        Activator {
            callback,
            declared,
            first: Cell::new(true),
        }
    }

    pub(super) fn activate(&self, request: &LaunchRequest) {
        let first = self.first.replace(false);
        if first {
            app_thread::attach();
            self.open_declared();
        }
        let mut activation = Activation::new(request, first);
        match &self.callback {
            Some(callback) => {
                let _entry = abi::enter("rk_activation_fn");
                callback.call(&mut RunningApp::new(), &mut activation);
            }
            None if first => {}
            None => match window::open_windows().first() {
                Some(window) => window.present(),
                None => self.open_declared(),
            },
        }
    }

    fn open_declared(&self) {
        for window in &self.declared {
            rikka_app::open_window(window.clone().into_window());
        }
    }
}

impl std::fmt::Debug for Activator {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Activator")
            .field("declared", &self.declared.len())
            .finish_non_exhaustive()
    }
}
