use rikka_nix::{Action, AttrPath, Draft, Module, Modules, Request};

use crate::declare;
use crate::error::Result;
use crate::readiness::{Readiness, Reason, Status};
use crate::requirement::Requirement;

const KERNEL_MODULES: &[&str] = &["boot", "kernelModules"];
const NTSYNC_MODULE: &str = "ntsync";
const UDEV_RULES: &[&str] = &["services", "udev", "extraRules"];
const NTSYNC_RULE: &str = r#"KERNEL=="ntsync", MODE="0666""#;
const ENABLE_32BIT: &[&str] = &["hardware", "graphics", "enable32Bit"];
const USERNS_CLONE: &[&str] = &[
    "boot",
    "kernel",
    "sysctl",
    "kernel.unprivileged_userns_clone",
];
const APPARMOR_USERNS: &[&str] = &[
    "boot",
    "kernel",
    "sysctl",
    "kernel.apparmor_restrict_unprivileged_userns",
];
const GAMESCOPE_ENABLE: &[&str] = &["programs", "gamescope", "enable"];
const GAMESCOPE_NICE: &[&str] = &["programs", "gamescope", "capSysNice"];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Gamescope {
    #[default]
    Leave,
    Enable,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Choices {
    pub gamescope: Gamescope,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Aftermath {
    Immediate,
    Reboot,
}

#[derive(Clone, Debug)]
pub struct Fixes {
    draft: Draft,
    resolved: Vec<Requirement>,
    aftermath: Aftermath,
}

impl Fixes {
    pub fn plan(
        readiness: &Readiness,
        modules: &Modules,
        choices: Choices,
    ) -> Result<Option<Self>> {
        let mut planner = Planner {
            draft: Draft::new(modules.clone()),
            aftermath: Aftermath::Immediate,
            gamescope: false,
        };
        let mut resolved = Vec::new();
        for check in readiness.checks() {
            let Status::Missing(reason) = &check.status else {
                continue;
            };
            if planner.fix(reason, choices)? {
                resolved.push(check.requirement);
            }
        }
        Ok((!resolved.is_empty()).then(|| Self {
            draft: planner.draft,
            resolved,
            aftermath: planner.aftermath,
        }))
    }

    #[must_use]
    pub fn draft(&self) -> &Draft {
        &self.draft
    }

    #[must_use]
    pub fn into_draft(self) -> Draft {
        self.draft
    }

    #[must_use]
    pub fn request(&self) -> Request {
        self.draft.request(Action::Switch)
    }

    #[must_use]
    pub fn resolved(&self) -> &[Requirement] {
        &self.resolved
    }

    #[must_use]
    pub fn aftermath(&self) -> Aftermath {
        self.aftermath
    }
}

struct Planner {
    draft: Draft,
    aftermath: Aftermath,
    gamescope: bool,
}

impl Planner {
    fn fix(&mut self, reason: &Reason, choices: Choices) -> Result<bool> {
        let draft = &mut self.draft;
        match reason {
            Reason::NtsyncNotLoaded => {
                declare::list_item(draft, Module::Boot, &path(KERNEL_MODULES), NTSYNC_MODULE)
            }
            Reason::NtsyncDenied => {
                let changed = declare::line(draft, Module::System, &path(UDEV_RULES), NTSYNC_RULE)?;
                if changed {
                    self.aftermath = self.aftermath.max(Aftermath::Reboot);
                }
                Ok(changed)
            }
            Reason::Graphics32Missing => {
                declare::value(draft, Module::Desktop, &path(ENABLE_32BIT), true)
            }
            Reason::UnprivilegedClonesDisabled => {
                declare::value(draft, Module::Boot, &path(USERNS_CLONE), 1)
            }
            Reason::AppArmorRestricted => {
                declare::value(draft, Module::Boot, &path(APPARMOR_USERNS), 0)
            }
            Reason::GamescopeMissing | Reason::NoCapSysNice
                if choices.gamescope == Gamescope::Enable =>
            {
                if !self.gamescope {
                    let enabled =
                        declare::value(draft, Module::Integration, &path(GAMESCOPE_ENABLE), true)?;
                    let niced =
                        declare::value(draft, Module::Integration, &path(GAMESCOPE_NICE), true)?;
                    self.gamescope = enabled || niced;
                }
                Ok(self.gamescope)
            }
            Reason::GamescopeMissing
            | Reason::NoCapSysNice
            | Reason::KernelTooOld { .. }
            | Reason::NtsyncUnsupported
            | Reason::GraphicsDriversMissing
            | Reason::VulkanDriversMissing
            | Reason::UserNamespacesUnsupported
            | Reason::UserNamespacesDisabled => Ok(false),
        }
    }
}

fn path(segments: &[&str]) -> AttrPath {
    AttrPath::new(segments).expect("option paths are valid")
}
