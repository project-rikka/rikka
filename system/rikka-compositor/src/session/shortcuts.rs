use std::collections::HashSet;

use rikka_seam::{
    Call, EventInfo, Manifest, Method, MethodInfo, SeamError, Service, ServiceContext,
};
use rikka_session::shortcuts::{
    ACTIVATE, ACTIVATED, Activation, CAPABILITY, CLAIM, Shortcut, VERSION,
};

use crate::state::Compositor;

#[derive(Debug, Default)]
pub(crate) struct Claims(HashSet<Shortcut>);

impl Claims {
    pub(crate) fn holds(&self, shortcut: Shortcut) -> bool {
        self.0.contains(&shortcut)
    }

    pub(crate) fn clear(&mut self) {
        if !self.0.is_empty() {
            tracing::debug!("hardware keys released to applications");
        }
        self.0.clear();
    }

    fn set(&mut self, shortcuts: Vec<Shortcut>) {
        self.0 = shortcuts.into_iter().collect();
    }
}

#[derive(Debug, Default)]
pub(crate) struct ShortcutsService {
    seam: Option<ServiceContext>,
}

impl ShortcutsService {
    pub(crate) fn new() -> Self {
        ShortcutsService::default()
    }

    fn activate(&mut self, call: Call) {
        let activation = match call.decode::<Activation>() {
            Ok(activation) => activation,
            Err(error) => return call.fail(error),
        };
        if !activation.shortcut.is_published() {
            return call.fail(SeamError::InvalidParams(format!(
                "`{}` is handled by the compositor, not the shell",
                activation.shortcut
            )));
        }
        let Some(seam) = &self.seam else {
            return call.fail(SeamError::Unavailable("no shortcut subscribers".to_owned()));
        };
        match seam.publisher().emit(ACTIVATED, &activation) {
            Ok(()) => call.done(),
            Err(error) => call.fail(error),
        }
    }

    fn claim(compositor: &mut Compositor, call: Call) {
        let shortcuts = match call.decode::<Vec<Shortcut>>() {
            Ok(shortcuts) => shortcuts,
            Err(error) => return call.fail(error),
        };
        if let Some(shortcut) = shortcuts.iter().find(|shortcut| !shortcut.is_hardware()) {
            return call.fail(SeamError::InvalidParams(format!(
                "`{shortcut}` is not a hardware key"
            )));
        }
        compositor.session.claims.set(shortcuts);
        call.done();
    }
}

impl Service<Compositor> for ShortcutsService {
    fn manifest(&self) -> Manifest {
        Manifest::new(CAPABILITY, VERSION)
            .summary("Shortcuts the compositor forwards to the shell")
            .method(MethodInfo::new(ACTIVATE).summary("Trigger a shortcut on an output"))
            .method(
                MethodInfo::new(CLAIM)
                    .summary("Hardware keys the caller handles; the rest reach applications"),
            )
            .event(EventInfo::new(ACTIVATED).summary("Shortcut triggered"))
    }

    fn attach(&mut self, seam: ServiceContext) {
        self.seam = Some(seam);
    }

    fn call(&mut self, compositor: &mut Compositor, method: Method, call: Call) {
        match &*method {
            ACTIVATE => self.activate(call),
            CLAIM => Self::claim(compositor, call),
            _ => call.unknown_method(),
        }
    }
}
