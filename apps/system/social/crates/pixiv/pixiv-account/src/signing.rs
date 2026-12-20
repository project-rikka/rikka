use futures_channel::mpsc::UnboundedReceiver;
use pixiv_api::Result;
use pixiv_client::Link;
use rikka_ui::{Revision, State, Tracked};
use rikka_web::Event;

use crate::enrollment::{Enrollment, Observed, Stage, Step};

#[derive(State)]
pub struct Signing {
    pub open: Tracked<bool>,
    pub error: Tracked<Option<String>>,
    pub verifying: Tracked<bool>,
    pub shown: Revision,
    #[untracked]
    enrollment: Option<Enrollment>,
    #[untracked]
    attempt: u64,
    #[untracked]
    checking: bool,
}

impl Default for Signing {
    fn default() -> Self {
        Self::new()
    }
}

impl Signing {
    #[must_use]
    pub fn new() -> Self {
        Self {
            open: Tracked::new(false),
            error: Tracked::new(None),
            verifying: Tracked::new(false),
            shown: Revision::new(),
            enrollment: None,
            attempt: 0,
            checking: false,
        }
    }

    #[must_use]
    pub fn enrollment(&self) -> Option<&Enrollment> {
        self.enrollment.as_ref()
    }

    #[must_use]
    pub fn attempt(&self) -> u64 {
        self.attempt
    }

    pub fn begin(
        &mut self,
        enrollment: Result<Enrollment>,
    ) -> (u64, Option<UnboundedReceiver<Event>>) {
        self.attempt += 1;
        self.checking = false;
        self.verifying.set(false);
        self.open.set(true);
        let events = match enrollment {
            Ok(enrollment) => {
                let events = enrollment.session().events();
                self.enrollment = Some(enrollment);
                self.error.set(None);
                events
            }
            Err(error) => {
                self.enrollment = None;
                self.error.set(Some(error.to_string()));
                None
            }
        };
        self.shown.changed();
        (self.attempt, events)
    }

    pub fn leave(&mut self) {
        self.attempt += 1;
        self.enrollment = None;
        self.checking = false;
        self.open.set(false);
        self.verifying.set(false);
        self.error.set(None);
        self.shown.changed();
    }

    pub fn observe(&mut self, attempt: u64, event: Event) -> Observed {
        if self.attempt != attempt {
            return Observed::Quiet;
        }
        match self.enrollment.as_mut() {
            Some(enrollment) => enrollment.observe(event),
            None => Observed::Quiet,
        }
    }

    pub fn close(&mut self, message: String) {
        self.enrollment = None;
        self.shown.changed();
        self.error.set(Some(message));
    }

    pub fn advance(&mut self, language: &str) -> Option<Step> {
        let enrollment = self.enrollment.as_mut()?;
        if self.checking && enrollment.stage() == Stage::Fanbox {
            return None;
        }
        let step = enrollment.next(language)?;
        match &step {
            Step::Exchange(_) => {
                self.verifying.set(true);
                self.shown.changed();
            }
            Step::CheckFanbox(_) => self.checking = true,
        }
        Some(step)
    }

    pub fn checked(&mut self, attempt: u64, signed: bool) -> bool {
        self.checking = false;
        signed && self.attempt == attempt
    }

    pub fn exchanged(&mut self, attempt: u64, linked: Result<Link>) -> Option<(String, Link)> {
        if self.attempt != attempt {
            return None;
        }
        self.verifying.set(false);
        self.shown.changed();
        let enrollment = self.enrollment.as_mut()?;
        let committed = linked.and_then(|link| {
            let key = enrollment.exchanged(&link)?;
            Ok((key, link))
        });
        match committed {
            Ok(committed) => {
                self.error.set(None);
                Some(committed)
            }
            Err(error) => {
                enrollment.retry();
                self.error.set(Some(error.to_string()));
                None
            }
        }
    }
}

impl std::fmt::Debug for Signing {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Signing")
            .field("open", &*self.open)
            .finish_non_exhaustive()
    }
}
