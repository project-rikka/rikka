mod error;
mod id;
mod isolation;
mod lock;
mod metadata;
mod paths;
mod prefix;
mod settings;
mod store;

pub use error::{Error, Result};
pub use id::PrefixId;
pub use lock::{ExclusiveLock, SharedLock};
pub use metadata::{
    Access, DllMode, DriveLetter, Grant, GrantTarget, Metadata, UserFolder, WindowsSettings,
    WindowsVersion,
};
pub use prefix::{Prefix, WINDOWS_USER};
pub use store::{Entry, Listing, Prefixes, Unreadable};
