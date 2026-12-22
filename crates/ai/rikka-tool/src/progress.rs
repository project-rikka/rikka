use std::sync::Arc;

type Report = dyn Fn(Advance) + Send + Sync;

/// How far a running call has come, out of `total` when that is known.
#[derive(Clone, Debug, PartialEq)]
pub struct Advance {
    pub done: f64,
    pub total: Option<f64>,
    pub message: Option<String>,
}

/// Where a running call tells how far it has come; a caller that does not
/// follow the call hears nothing.
#[derive(Clone, Default)]
pub struct Progress {
    report: Option<Arc<Report>>,
}

impl Advance {
    #[must_use]
    pub fn new(done: f64, total: f64) -> Advance {
        Advance {
            done,
            total: Some(total),
            message: None,
        }
    }

    #[must_use]
    pub fn with_message(mut self, message: impl Into<String>) -> Advance {
        self.message = Some(message.into());
        self
    }
}

impl Progress {
    #[must_use]
    pub fn new(report: impl Fn(Advance) + Send + Sync + 'static) -> Progress {
        Progress {
            report: Some(Arc::new(report)),
        }
    }

    #[must_use]
    pub fn unfollowed() -> Progress {
        Progress::default()
    }

    #[must_use]
    pub fn is_followed(&self) -> bool {
        self.report.is_some()
    }

    pub fn report(&self, advance: Advance) {
        if let Some(report) = &self.report {
            report(advance);
        }
    }
}

impl std::fmt::Debug for Progress {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Progress")
            .field("followed", &self.is_followed())
            .finish()
    }
}
