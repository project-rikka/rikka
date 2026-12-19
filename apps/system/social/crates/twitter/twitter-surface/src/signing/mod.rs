mod view;

use rikka_app::prelude::*;
use rikka_web::{Session, SignInPortal, UserContent};

pub(crate) use view::view;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Step {
    Welcome,
    Page,
    Verifying,
}

#[derive(State)]
pub(crate) struct Signing {
    open: Tracked<bool>,
    step: Tracked<Step>,
    error_message: Tracked<Option<String>>,
    #[untracked]
    portal: Option<SignInPortal>,
    #[untracked]
    attempt: u64,
    #[untracked]
    checking: bool,
}

impl Signing {
    pub(crate) fn new() -> Signing {
        Signing {
            open: Tracked::new(false),
            step: Tracked::new(Step::Welcome),
            error_message: Tracked::new(None),
            portal: None,
            attempt: 0,
            checking: false,
        }
    }

    pub(crate) fn is_open(&self) -> bool {
        *self.open
    }

    pub(crate) fn step(&self) -> Step {
        *self.step
    }

    pub(crate) fn error_message(&self) -> Option<&str> {
        self.error_message.as_deref()
    }

    pub(crate) fn session(&self) -> Option<&Session> {
        self.portal.as_ref().map(SignInPortal::session)
    }

    pub(crate) fn portal(&self) -> Option<&SignInPortal> {
        self.portal.as_ref()
    }

    pub(crate) fn is_attempt(&self, attempt: u64) -> bool {
        self.attempt == attempt && *self.open
    }

    pub(crate) fn begin(&mut self, url: &str) -> Result<u64, String> {
        self.portal = None;
        self.attempt += 1;
        self.checking = false;
        self.open.set(true);
        self.error_message.set(None);
        let portal =
            SignInPortal::open(url, UserContent::new()).map_err(|error| error.to_string())?;
        self.portal = Some(portal);
        self.step.set(Step::Page);
        Ok(self.attempt)
    }

    pub(crate) fn try_check(&mut self) -> bool {
        if self.checking || self.portal.is_none() {
            return false;
        }
        self.checking = true;
        true
    }

    pub(crate) fn checked(&mut self) {
        self.checking = false;
    }

    pub(crate) fn verifying(&mut self) {
        self.portal = None;
        self.step.set(Step::Verifying);
    }

    pub(crate) fn fail(&mut self, message: String) {
        self.portal = None;
        self.checking = false;
        self.step.set(Step::Welcome);
        self.error_message.set(Some(message));
    }

    pub(crate) fn close(&mut self) {
        self.portal = None;
        self.checking = false;
        self.attempt += 1;
        self.open.set(false);
        self.step.set(Step::Welcome);
        self.error_message.set(None);
    }
}

impl std::fmt::Debug for Signing {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Signing")
            .field("open", &*self.open)
            .field("step", &*self.step)
            .finish_non_exhaustive()
    }
}
