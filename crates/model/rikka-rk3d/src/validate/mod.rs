mod definitions;
mod index;
mod report;
mod structure;

pub use report::{Place, Problem, Problems, Report};

pub(crate) use index::Index;

use crate::document::Document;
use crate::error::{Error, Result};

impl Document {
    /// Everything that keeps the document from being saved. Shapes that are merely bad, such
    /// as holes, are not listed.
    #[must_use]
    pub fn validate(&self) -> Report {
        let mut report = Report::default();
        let index = Index::new(self);
        structure::check(self, &index, &mut report);
        definitions::check(self, &mut report);
        report
    }

    pub(crate) fn require_valid(&self) -> Result<()> {
        let report = self.validate();
        match report.is_empty() {
            true => Ok(()),
            false => Err(Error::Invalid(report)),
        }
    }
}
