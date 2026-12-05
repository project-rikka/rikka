mod bytes;
mod dib;
mod error;
mod icons;
mod installer;
mod pe;
mod resources;
mod version;

pub use error::{Error, Result};
pub use icons::{IconGroup, IconImage, Rgba};
pub use installer::{InstallerKind, Launcher, SilentInstall};
pub use pe::{Characteristics, Format, Machine, Overlay, Pe, Section, Subsystem};
pub use resources::{
    RT_GROUP_ICON, RT_ICON, RT_RCDATA, RT_VERSION, Resource, ResourceName, Resources,
};
pub use version::{FileVersion, StringTable, VersionInfo};
