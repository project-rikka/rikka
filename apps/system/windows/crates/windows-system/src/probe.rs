use std::fs::{self, OpenOptions};
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use crate::kernel::KernelVersion;
use crate::readiness::{Reason, Status};
use crate::requirement::Requirement;

const OS_RELEASE: &str = "proc/sys/kernel/osrelease";
const NTSYNC_DEVICE: &str = "dev/ntsync";
const NTSYNC_SYSFS: &str = "sys/module/ntsync";
const NTSYNC_OBJECT: &str = "ntsync.ko";
const MODULE_TREES: [&str; 3] = [
    "run/booted-system/kernel-modules/lib/modules",
    "lib/modules",
    "usr/lib/modules",
];
const MODULES_BUILTIN: &str = "modules.builtin";
const MODULES_DEP: &str = "modules.dep";
const GRAPHICS_DRIVERS: &str = "run/opengl-driver";
const VULKAN_ICDS: &str = "run/opengl-driver/share/vulkan/icd.d";
const GRAPHICS_DRIVERS_32: &str = "run/opengl-driver-32";
const MAX_USER_NAMESPACES: &str = "proc/sys/user/max_user_namespaces";
const UNPRIVILEGED_USERNS_CLONE: &str = "proc/sys/kernel/unprivileged_userns_clone";
const APPARMOR_RESTRICT_USERNS: &str = "proc/sys/kernel/apparmor_restrict_unprivileged_userns";
const GAMESCOPE_WRAPPER: &str = "run/wrappers/bin/gamescope";
const GAMESCOPE_SYSTEM: &str = "run/current-system/sw/bin/gamescope";

enum Kernel {
    Known {
        release: String,
        version: KernelVersion,
    },
    Unknown,
}

enum Knob {
    Absent,
    Value(i64),
    Unreadable,
}

enum ModuleObject {
    Builtin,
    Loadable,
    Absent,
    Unreadable,
}

enum Installed {
    Wrapped,
    Plain,
    Absent,
    Unreadable,
}

pub(crate) struct Probe {
    root: PathBuf,
    kernel: Kernel,
}

impl Probe {
    pub(crate) fn new(root: &Path) -> Self {
        let kernel = fs::read_to_string(root.join(OS_RELEASE))
            .ok()
            .map(|release| release.trim().to_owned())
            .and_then(|release| {
                KernelVersion::from_release(&release)
                    .map(|version| Kernel::Known { release, version })
            })
            .unwrap_or(Kernel::Unknown);
        Self {
            root: root.to_owned(),
            kernel,
        }
    }

    pub(crate) fn status(&self, requirement: Requirement) -> Status {
        match requirement {
            Requirement::UserNamespaces => self.user_namespaces(),
            Requirement::VulkanDrivers => self.vulkan_drivers(),
            Requirement::Graphics32 => self.graphics_32(),
            Requirement::Kernel => self.kernel(),
            Requirement::Ntsync => self.ntsync(),
            Requirement::Gamescope => match self.gamescope() {
                Installed::Wrapped | Installed::Plain => Status::Ready,
                Installed::Absent => Status::Missing(Reason::GamescopeMissing),
                Installed::Unreadable => Status::Unknown,
            },
            Requirement::GamescopeNice => match self.gamescope() {
                Installed::Wrapped => Status::Ready,
                Installed::Plain => Status::Missing(Reason::NoCapSysNice),
                Installed::Absent => Status::Missing(Reason::GamescopeMissing),
                Installed::Unreadable => Status::Unknown,
            },
        }
    }

    fn path(&self, relative: &str) -> PathBuf {
        self.root.join(relative)
    }

    fn too_old(&self) -> Option<Reason> {
        match &self.kernel {
            Kernel::Known { release, version } if *version < KernelVersion::NTSYNC => {
                Some(Reason::KernelTooOld {
                    release: release.clone(),
                })
            }
            Kernel::Known { .. } | Kernel::Unknown => None,
        }
    }

    fn kernel(&self) -> Status {
        match (&self.kernel, self.too_old()) {
            (Kernel::Unknown, _) => Status::Unknown,
            (Kernel::Known { .. }, Some(reason)) => Status::Missing(reason),
            (Kernel::Known { .. }, None) => Status::Ready,
        }
    }

    fn ntsync(&self) -> Status {
        let opened = OpenOptions::new()
            .read(true)
            .write(true)
            .open(self.path(NTSYNC_DEVICE));
        match opened {
            Ok(_) => Status::Ready,
            Err(error) if error.kind() == ErrorKind::PermissionDenied => {
                Status::Missing(Reason::NtsyncDenied)
            }
            Err(error) if error.kind() == ErrorKind::NotFound => self.ntsync_absent(),
            Err(_) => Status::Unknown,
        }
    }

    fn ntsync_absent(&self) -> Status {
        if let Some(reason) = self.too_old() {
            return Status::Missing(reason);
        }
        if self.path(NTSYNC_SYSFS).try_exists().unwrap_or(true) {
            return Status::Unknown;
        }
        match self.ntsync_object() {
            ModuleObject::Loadable | ModuleObject::Unreadable => {
                Status::Missing(Reason::NtsyncNotLoaded)
            }
            ModuleObject::Absent => Status::Missing(Reason::NtsyncUnsupported),
            ModuleObject::Builtin => Status::Unknown,
        }
    }

    fn ntsync_object(&self) -> ModuleObject {
        let Kernel::Known { release, .. } = &self.kernel else {
            return ModuleObject::Unreadable;
        };
        for tree in MODULE_TREES {
            let directory = self.path(tree).join(release);
            let builtin = fs::read_to_string(directory.join(MODULES_BUILTIN));
            let dependencies = fs::read_to_string(directory.join(MODULES_DEP));
            match (builtin, dependencies) {
                (Ok(builtin), _) if builtin.lines().any(names_ntsync) => {
                    return ModuleObject::Builtin;
                }
                (_, Ok(dependencies))
                    if dependencies
                        .lines()
                        .filter_map(|line| line.split(':').next())
                        .any(names_ntsync) =>
                {
                    return ModuleObject::Loadable;
                }
                (Ok(_), _) | (_, Ok(_)) => return ModuleObject::Absent,
                (Err(_), Err(_)) => {}
            }
        }
        ModuleObject::Unreadable
    }

    fn vulkan_drivers(&self) -> Status {
        match self.path(GRAPHICS_DRIVERS).try_exists() {
            Ok(true) => {}
            Ok(false) => return Status::Missing(Reason::GraphicsDriversMissing),
            Err(_) => return Status::Unknown,
        }
        let entries = match fs::read_dir(self.path(VULKAN_ICDS)) {
            Ok(entries) => entries,
            Err(error) if error.kind() == ErrorKind::NotFound => {
                return Status::Missing(Reason::VulkanDriversMissing);
            }
            Err(_) => return Status::Unknown,
        };
        let manifest = entries.flatten().any(|entry| {
            entry
                .path()
                .extension()
                .is_some_and(|extension| extension == "json")
        });
        match manifest {
            true => Status::Ready,
            false => Status::Missing(Reason::VulkanDriversMissing),
        }
    }

    fn graphics_32(&self) -> Status {
        match self.path(GRAPHICS_DRIVERS_32).try_exists() {
            Ok(true) => Status::Ready,
            Ok(false) => Status::Missing(Reason::Graphics32Missing),
            Err(_) => Status::Unknown,
        }
    }

    fn user_namespaces(&self) -> Status {
        match self.knob(MAX_USER_NAMESPACES) {
            Knob::Absent => return Status::Missing(Reason::UserNamespacesUnsupported),
            Knob::Value(0) => return Status::Missing(Reason::UserNamespacesDisabled),
            Knob::Value(_) => {}
            Knob::Unreadable => return Status::Unknown,
        }
        match self.knob(UNPRIVILEGED_USERNS_CLONE) {
            Knob::Value(0) => return Status::Missing(Reason::UnprivilegedClonesDisabled),
            Knob::Absent | Knob::Value(_) => {}
            Knob::Unreadable => return Status::Unknown,
        }
        match self.knob(APPARMOR_RESTRICT_USERNS) {
            Knob::Value(0) | Knob::Absent => Status::Ready,
            Knob::Value(_) => Status::Missing(Reason::AppArmorRestricted),
            Knob::Unreadable => Status::Unknown,
        }
    }

    fn knob(&self, relative: &str) -> Knob {
        match fs::read_to_string(self.path(relative)) {
            Ok(text) => text.trim().parse().map_or(Knob::Unreadable, Knob::Value),
            Err(error) if error.kind() == ErrorKind::NotFound => Knob::Absent,
            Err(_) => Knob::Unreadable,
        }
    }

    fn gamescope(&self) -> Installed {
        match (
            self.path(GAMESCOPE_WRAPPER).try_exists(),
            self.path(GAMESCOPE_SYSTEM).try_exists(),
        ) {
            (Ok(true), _) => Installed::Wrapped,
            (Ok(false), Ok(true)) => Installed::Plain,
            (Ok(false), Ok(false)) => Installed::Absent,
            (Err(_), _) | (_, Err(_)) => Installed::Unreadable,
        }
    }
}

fn names_ntsync(path: &str) -> bool {
    Path::new(path.trim())
        .file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| name.starts_with(NTSYNC_OBJECT))
}
