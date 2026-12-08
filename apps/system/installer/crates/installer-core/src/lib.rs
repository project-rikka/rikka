mod answers;
mod catalog;
mod configuration;
mod disk;
mod distribution;
mod error;
mod flake;
mod generated;
mod gpu;
mod keyboard;
mod layout;
mod locale;
mod password;
mod release;
mod restore;
mod rikka;
mod secret;
mod step;
mod storage;
mod validate;

pub use answers::Answers;
pub use catalog::{Catalog, Component, Offer};
pub use disk::{ByteSize, Disk, DiskKind, Extent, Partition, PartitionType, Table};
pub use distribution::{BINARY_CACHE, BinaryCache, RIKKA_FLAKE};
pub use error::{Error, Result};
pub use flake::RIKKA_NIXPKGS;
pub use generated::{GeneratedFile, SECRETS_MODE, generate};
pub use gpu::{Gpu, GpuVendor, NvidiaDriver};
pub use keyboard::{KEYBOARDS, Keyboard};
pub use layout::{
    ALIGNMENT, AmountIssue, BOOT_MINIMUM, BOOT_MOUNT, Change, Content, DiskPlan, EFI_MOUNT,
    ESP_SIZE, Flaw, Format, Layout, LayoutError, Mount, Planned, ROOT_MAPPER, STORE_MINIMUM, Slot,
    Subvolume, is_mount_point, is_mountable, is_subvolume_name,
};
pub use locale::{LOCALES, Locale};
pub use password::{Strength, hash_password};
pub use release::{FALLBACK_RELEASE, stable_release};
pub use restore::{Restored, Start};
pub use rikka::{BASE_PACKAGES, KERNEL_PACKAGES, offered_input_methods, suggested_addons};
pub use rikka_nixos_layout::Location;
pub use rikka_nixos_layout::input::Addon;
pub use secret::{Secret, byte_index};
pub use step::Step;
pub use storage::{Amount, Filesystem, Method, Storage};
pub use validate::{
    HOSTNAME_LIMIT, Issue, NameIssue, Problem, SecretKind, Topic, USERNAME_LIMIT, suggest_username,
    validate, validate_step,
};

pub const SECRETS_DIR: &str = "/etc/nixos-secrets";

pub const TARGET_ROOT: &str = "/mnt";
