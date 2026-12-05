use std::path::Path;

use crate::probe::Probe;
use crate::requirement::{Requirement, Severity};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Reason {
    KernelTooOld { release: String },
    NtsyncUnsupported,
    NtsyncNotLoaded,
    NtsyncDenied,
    GraphicsDriversMissing,
    VulkanDriversMissing,
    Graphics32Missing,
    UserNamespacesUnsupported,
    UserNamespacesDisabled,
    UnprivilegedClonesDisabled,
    AppArmorRestricted,
    GamescopeMissing,
    NoCapSysNice,
}

impl Reason {
    #[must_use]
    pub fn is_fixable(&self) -> bool {
        match self {
            Self::NtsyncNotLoaded
            | Self::NtsyncDenied
            | Self::Graphics32Missing
            | Self::UnprivilegedClonesDisabled
            | Self::AppArmorRestricted
            | Self::GamescopeMissing
            | Self::NoCapSysNice => true,
            Self::KernelTooOld { .. }
            | Self::NtsyncUnsupported
            | Self::GraphicsDriversMissing
            | Self::VulkanDriversMissing
            | Self::UserNamespacesUnsupported
            | Self::UserNamespacesDisabled => false,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Status {
    Ready,
    Missing(Reason),
    Unknown,
}

impl Status {
    #[must_use]
    pub fn is_ready(&self) -> bool {
        matches!(self, Self::Ready)
    }

    #[must_use]
    pub fn reason(&self) -> Option<&Reason> {
        match self {
            Self::Missing(reason) => Some(reason),
            Self::Ready | Self::Unknown => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Check {
    pub requirement: Requirement,
    pub status: Status,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Readiness {
    checks: Vec<Check>,
}

impl Readiness {
    #[must_use]
    pub fn system() -> Self {
        Self::probe("/")
    }

    #[must_use]
    pub fn probe(root: impl AsRef<Path>) -> Self {
        let probe = Probe::new(root.as_ref());
        Self {
            checks: Requirement::ALL
                .into_iter()
                .map(|requirement| Check {
                    requirement,
                    status: probe.status(requirement),
                })
                .collect(),
        }
    }

    #[must_use]
    pub fn checks(&self) -> &[Check] {
        &self.checks
    }

    #[must_use]
    pub fn status(&self, requirement: Requirement) -> &Status {
        &self
            .checks
            .iter()
            .find(|check| check.requirement == requirement)
            .expect("every requirement is probed")
            .status
    }

    #[must_use]
    pub fn reason(&self, requirement: Requirement) -> Option<&Reason> {
        self.status(requirement).reason()
    }

    pub fn blockers(&self) -> impl Iterator<Item = &Check> {
        self.checks.iter().filter(|check| {
            check.requirement.severity() == Severity::Required
                && matches!(check.status, Status::Missing(_))
        })
    }
}
